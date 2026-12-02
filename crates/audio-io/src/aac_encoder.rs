//! Windows AAC-LC encoder. The caller owns COM initialization on this thread.
use std::{mem::ManuallyDrop, ptr};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    },
    core::{GUID, Result},
};

struct Runtime;
impl Runtime {
    fn start() -> Result<Self> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        }
        Ok(Self)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

pub struct AacEncoder {
    transform: IMFTransform,
    samples: u64,
    _runtime: Runtime,
}
impl AacEncoder {
    /// Windows builds differ: probe media-type acceptance rather than assuming
    /// the documentation's older 192 kbps ceiling applies to every installation.
    pub fn maximum_bitrate() -> Result<u32> {
        let mut last = None;
        for bitrate in [320_000, 256_000, 192_000, 160_000, 128_000, 96_000] {
            match Self::new(bitrate) {
                Ok(_) => return Ok(bitrate),
                Err(error) => last = Some(error),
            }
        }
        Err(last.expect("at least one encoder media type was probed"))
    }
    pub fn new(bitrate: u32) -> Result<Self> {
        if ![96_000, 128_000, 160_000, 192_000, 256_000, 320_000].contains(&bitrate) {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057_u32 as i32,
            )));
        }
        let runtime = Runtime::start()?;
        // CLSID_AACMFTEncoder from the Windows SDK wmcodecdsp.h.
        let class = GUID::from_u128(0x93af0c51_2275_45d2_a35b_f2ba21caed00);
        unsafe {
            let transform: IMFTransform = CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER)?;
            let output = MFCreateMediaType()?;
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            output.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            output.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
            output.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            output.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bitrate / 8)?;
            output.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            transform.SetOutputType(0, &output, 0)?;
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
            input.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            input.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
            input.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 192_000)?;
            transform.SetInputType(0, &input, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                transform,
                samples: 0,
                _runtime: runtime,
            })
        }
    }
    /// Feed exactly 1024 stereo samples; initial encoder delay may produce no output.
    pub fn encode(&mut self, left: &[f64], right: &[f64]) -> Result<Vec<Vec<u8>>> {
        if left.len() != 1024 || right.len() != 1024 {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80070057_u32 as i32,
            )));
        }
        let mut pcm = [0_u8; 4096];
        for (index, (&l, &r)) in left.iter().zip(right).enumerate() {
            for (channel, value) in [l, r].into_iter().enumerate() {
                let value = if value.is_finite() {
                    (value * 32768.0).round().clamp(-32768.0, 32767.0) as i16
                } else {
                    0
                };
                let offset = index * 4 + channel * 2;
                pcm[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
            }
        }
        unsafe {
            let sample = MFCreateSample()?;
            let buffer = MFCreateMemoryBuffer(4096)?;
            let mut data = ptr::null_mut();
            buffer.Lock(&mut data, None, None)?;
            ptr::copy_nonoverlapping(pcm.as_ptr(), data, pcm.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(4096)?;
            sample.AddBuffer(&buffer)?;
            let start = self.samples * 10_000_000 / 48_000;
            let end = (self.samples + 1024) * 10_000_000 / 48_000;
            sample.SetSampleTime(start as i64)?;
            sample.SetSampleDuration((end - start) as i64)?;
            self.transform.ProcessInput(0, &sample, 0)?;
            self.samples += 1024;
        }
        self.output()
    }
    fn output(&mut self) -> Result<Vec<Vec<u8>>> {
        let mut frames = Vec::new();
        unsafe {
            let info = self.transform.GetOutputStreamInfo(0)?;
            for _ in 0..8 {
                let sample = if info.dwFlags & MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32 != 0 {
                    None
                } else {
                    let sample = MFCreateSample()?;
                    sample.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.clamp(8192, 65536))?)?;
                    Some(sample)
                };
                let mut output = MFT_OUTPUT_DATA_BUFFER {
                    pSample: ManuallyDrop::new(sample),
                    ..Default::default()
                };
                let result =
                    self.transform
                        .ProcessOutput(0, std::slice::from_mut(&mut output), &mut 0);
                // These fields own COM references even when ProcessOutput fails.
                let sample = ManuallyDrop::take(&mut output.pSample);
                drop(ManuallyDrop::take(&mut output.pEvents));
                if let Err(error) = result {
                    if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT {
                        return Ok(frames);
                    }
                    return Err(error);
                }
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer()?;
                    let size = buffer.GetCurrentLength()? as usize;
                    if size == 0 || size > 8192 {
                        return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                            0x8007000d_u32 as i32,
                        )));
                    }
                    let mut data = ptr::null_mut();
                    buffer.Lock(&mut data, None, None)?;
                    let bytes = std::slice::from_raw_parts(data, size).to_vec();
                    buffer.Unlock()?;
                    frames.push(bytes);
                }
            }
        }
        Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            0x8007000d_u32 as i32,
        )))
    }
}
