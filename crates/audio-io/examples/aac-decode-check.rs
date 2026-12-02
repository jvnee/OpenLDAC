//! Independent Windows decoder acceptance for the generated ADTS fixtures.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::ptr;
    use windows::Win32::{Media::MediaFoundation::*, System::Com::*};
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let root = std::env::args().nth(1).ok_or("provide fixture directory")?;
        for bitrate in [96_000, 128_000, 160_000, 192_000, 256_000, 320_000] {
            use std::os::windows::ffi::OsStrExt;
            let path = std::env::current_dir()?
                .join(&root)
                .join(format!("{bitrate}.aac"));
            let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
            let reader = MFCreateSourceReaderFromURL(windows::core::PCWSTR(wide.as_ptr()), None)?;
            let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
            let output = MFCreateMediaType()?;
            output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            output.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            output.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            output.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            output.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
            reader.SetCurrentMediaType(stream, None, &output)?;
            let mut pcm = Vec::new();
            let mut ended = false;
            for _ in 0..4096 {
                let mut flags = 0;
                let mut sample = None;
                reader.ReadSample(stream, 0, None, Some(&mut flags), None, Some(&mut sample))?;
                if let Some(sample) = sample {
                    let buffer = sample.ConvertToContiguousBuffer()?;
                    let size = buffer.GetCurrentLength()? as usize;
                    let mut memory = ptr::null_mut();
                    buffer.Lock(&mut memory, None, None)?;
                    pcm.extend_from_slice(std::slice::from_raw_parts(memory, size));
                    buffer.Unlock()?;
                }
                if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                    ended = true;
                    break;
                }
            }
            if !ended {
                return Err("decoder fixture exceeded the bounded sample limit".into());
            }
            if pcm.len() < 300000 {
                return Err("too few decoded PCM frames".into());
            }
            let mut energy = [0.0; 2];
            let mut crossings = [0_u32; 2];
            let mut previous = [0_i16; 2];
            let samples = pcm.len() / 4;
            for frame in pcm.chunks_exact(4) {
                for channel in 0..2 {
                    let offset = channel * 2;
                    let v = i16::from_le_bytes([frame[offset], frame[offset + 1]]);
                    energy[channel] += f64::from(v).powi(2);
                    if previous[channel] <= 0 && v > 0 {
                        crossings[channel] += 1;
                    }
                    previous[channel] = v;
                }
            }
            for channel in 0..2 {
                let hz = f64::from(crossings[channel]) * 48_000.0 / samples as f64;
                let expected = if channel == 0 { 440.0 } else { 880.0 };
                let rms = (energy[channel] / samples as f64).sqrt() / 32768.0;
                if (hz - expected).abs() > 20.0 || !(0.05..0.09).contains(&rms) {
                    return Err(format!("invalid decoded tone: {hz} Hz, RMS {rms}").into());
                }
            }
            println!(
                "AAC {bitrate}: decoded {samples} stereo samples; both tone frequencies and levels passed"
            );
        }
        MFShutdown()?;
        CoUninitialize();
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
