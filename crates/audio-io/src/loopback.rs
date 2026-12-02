//! WASAPI loopback capture from a Windows render endpoint.

use std::collections::VecDeque;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT,
    AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient, IMMDevice,
    IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eMultimedia,
    eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::core::{GUID, PCWSTR};

use crate::PcmFormat;

const PCM_SUBTYPE: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const FLOAT_SUBTYPE: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

pub struct Loopback {
    capture: IAudioCaptureClient,
    volume: Option<EndpointVolume>,
    endpoint: Endpoint,
    format: PcmFormat,
    sample_rate: u32,
    source_format: (u32, u16, u16),
    captured_frames: u64,
    discontinuities: u64,
    timeline: crate::capture_timeline::CaptureTimeline,
}

impl Loopback {
    pub fn capture_counts(&self) -> (u64, u64) {
        (self.captured_frames, self.discontinuities)
    }
    pub fn inserted_frames(&self) -> u64 {
        self.timeline.inserted_frames()
    }
    pub fn pcm_format(&self) -> PcmFormat {
        self.format
    }

    pub fn start() -> Result<Self, String> {
        Self::start_for_rates(&[48_000])
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }
    /// Windows endpoint mix format before any loopback conversion.
    pub fn source_format(&self) -> (u32, u16, u16) {
        self.source_format
    }

    pub fn start_for_rates(rates: &[u32]) -> Result<Self, String> {
        Self::open(rates, None, None)
    }

    pub fn start_from_endpoint(id: &str, rates: &[u32]) -> Result<Self, String> {
        if id.is_empty() || id.contains('\0') {
            return Err("Invalid Windows render endpoint ID".into());
        }
        Self::open(rates, Some(id), None)
    }

    pub fn start_converted(id: Option<&str>, rate: u32) -> Result<Self, String> {
        if ![44_100, 48_000, 88_200, 96_000].contains(&rate)
            || id.is_some_and(|id| id.is_empty() || id.contains('\0'))
        {
            return Err("Invalid capture format".into());
        }
        Self::open(&[rate], id, Some(rate))
    }

    fn open(rates: &[u32], endpoint_id: Option<&str>, target: Option<u32>) -> Result<Self, String> {
        let endpoint = audio_client(endpoint_id)?;
        let format = mix_format(&endpoint.audio)?;
        let sample_rate = target.unwrap_or(format.base().nSamplesPerSec);
        let pcm = if target.is_some() {
            PcmFormat::Float32
        } else {
            format.stereo(rates)?
        };
        let converted = WAVEFORMATEX {
            wFormatTag: 3,
            nChannels: 2,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: sample_rate * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let flags = if target.is_some() {
            AUDCLNT_STREAMFLAGS_LOOPBACK
                | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
        } else {
            AUDCLNT_STREAMFLAGS_LOOPBACK
        };
        let volume = EndpointVolume::new(&endpoint.device);
        // The format remains allocated through shared-mode initialization.
        unsafe {
            endpoint
                .audio
                .Initialize(
                    AUDCLNT_SHAREMODE_SHARED,
                    flags,
                    // Keep captured samples available through short scheduling
                    // stalls. Normal producer polling still drains every few ms.
                    2_000_000,
                    0,
                    if target.is_some() {
                        &converted
                    } else {
                        format.0
                    },
                    None,
                )
                .map_err(operation("Initialize WASAPI loopback"))?;
            let capture = endpoint
                .audio
                .GetService()
                .map_err(operation("Get WASAPI capture client"))?;
            endpoint
                .audio
                .Start()
                .map_err(operation("Start WASAPI loopback"))?;
            Ok(Self {
                capture,
                volume,
                endpoint,
                format: pcm,
                sample_rate,
                source_format: (
                    format.base().nSamplesPerSec,
                    format.base().wBitsPerSample,
                    format.base().nChannels,
                ),
                captured_frames: 0,
                discontinuities: 0,
                timeline: crate::capture_timeline::CaptureTimeline::new(sample_rate),
            })
        }
    }

    /// Drain packets that are currently available without blocking for new audio.
    pub fn drain(&mut self, output: &mut VecDeque<[f64; 2]>) -> Result<(), String> {
        if let Some(volume) = &mut self.volume {
            volume.refresh();
        }
        // The capture client and its apartment are owned by this thread.
        unsafe {
            let pending = operation("Check for captured audio");
            while self.capture.GetNextPacketSize().map_err(&pending)? != 0 {
                let mut data = null_mut();
                let mut frames = 0;
                let mut flags = 0;
                let mut position = 0;
                self.capture
                    .GetBuffer(
                        &mut data,
                        &mut frames,
                        &mut flags,
                        Some(&mut position),
                        None,
                    )
                    .map_err(operation("Read WASAPI packet"))?;
                let position =
                    (flags & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0).then_some(position);
                self.timeline.before_packet(
                    output,
                    position,
                    frames as usize,
                    flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0,
                );
                let copied = self.copy_packet(output, data, frames as usize, flags);
                let released = self
                    .capture
                    .ReleaseBuffer(frames)
                    .map_err(operation("Release WASAPI packet"));
                copied.and(released)?;
            }
        }
        Ok(())
    }

    /// Call after GetBuffer and before ReleaseBuffer, while the device owns the packet.
    unsafe fn copy_packet(
        &mut self,
        output: &mut VecDeque<[f64; 2]>,
        data: *const u8,
        frames: usize,
        flags: u32,
    ) -> Result<(), String> {
        if frames == 0 {
            return Ok(());
        }
        self.captured_frames += frames as u64;
        if flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0 {
            self.discontinuities += 1;
        }
        if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
            output.extend(std::iter::repeat_n([0.0; 2], frames));
        } else {
            if data.is_null() {
                return Err("WASAPI supplied a null audio buffer.".into());
            }
            let bytes = frames
                .checked_mul(self.format.frame_bytes())
                .ok_or("WASAPI packet is too large.")?;
            // GetBuffer supplies frame-aligned data valid until ReleaseBuffer.
            let pcm = unsafe { std::slice::from_raw_parts(data, bytes) };
            let frames = self
                .format
                .frames(pcm)
                .map_err(|_| "WASAPI supplied a partial frame.")?;
            if let Some(volume) = &mut self.volume {
                output.extend(frames.map(|frame| volume.apply(frame)));
            } else {
                output.extend(frames);
            }
        }
        Ok(())
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        // Stop before releasing either COM interface or its apartment.
        let _ = unsafe { self.endpoint.audio.Stop() };
    }
}

/// Query the mix format without opening a capture stream or changing the endpoint.
pub fn default_format() -> Result<String, String> {
    let endpoint = audio_client(None)?;
    let format = mix_format(&endpoint.audio)?;
    let wave = format.base();
    let (rate, channels, bits) = (wave.nSamplesPerSec, wave.nChannels, wave.wBitsPerSample);
    let support = match format.stereo(&[48_000]) {
        Ok(pcm) => format!("supported ({pcm:?})"),
        Err(_) => "requires conversion for this build".into(),
    };
    Ok(format!(
        "Windows loopback: {rate} Hz, {channels} channels, {bits}-bit mix, {support}."
    ))
}

struct Endpoint {
    audio: IAudioClient,
    device: IMMDevice,
    _apartment: ComApartment,
}

fn audio_client(id: Option<&str>) -> Result<Endpoint, String> {
    // Initialize COM for this thread before activating either audio interface.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .map_err(operation("Initialize COM for WASAPI"))?;
        let apartment = ComApartment;
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER)
                .map_err(operation("Create WASAPI endpoint enumerator"))?;
        let endpoint = if let Some(id) = id {
            let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
            enumerator
                .GetDevice(PCWSTR(wide.as_ptr()))
                .map_err(operation("Find the configured Windows render endpoint"))?
        } else {
            enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .map_err(operation("Find Windows multimedia output"))?
        };
        let audio = endpoint
            .Activate(CLSCTX_INPROC_SERVER, None)
            .map_err(operation("Activate Windows audio output"))?;
        Ok(Endpoint {
            audio,
            device: endpoint,
            _apartment: apartment,
        })
    }
}

struct EndpointVolume {
    control: IAudioEndpointVolume,
    next_check: Instant,
    current_gain: f64,
    target_gain: f64,
}

impl EndpointVolume {
    fn new(device: &IMMDevice) -> Option<Self> {
        // WASAPI's default loopback tap is pre-volume and mute. Read the same endpoint
        // that supplies the PCM, so both the slider and mute affect the headphones.
        let control = unsafe { device.Activate(CLSCTX_INPROC_SERVER, None) }.ok()?;
        let mut volume = Self {
            control,
            next_check: Instant::now(),
            current_gain: 1.0,
            target_gain: 1.0,
        };
        volume.refresh();
        volume.current_gain = volume.target_gain;
        Some(volume)
    }

    fn refresh(&mut self) {
        let now = Instant::now();
        if now < self.next_check {
            return;
        }
        self.next_check = now + Duration::from_millis(50);
        // The COM interface belongs to the loopback thread. Keep the last gain if a query fails.
        match unsafe { self.control.GetMute() } {
            Ok(muted) if muted.as_bool() => {
                self.target_gain = 0.0;
                self.current_gain = 0.0;
            }
            Ok(_) => {
                if matches!(
                    unsafe { self.control.GetMasterVolumeLevelScalar() },
                    Ok(0.0)
                ) {
                    self.target_gain = 0.0;
                    return;
                }
                if let Ok(db) = unsafe { self.control.GetMasterVolumeLevel() } {
                    if let Some(gain) = endpoint_attenuation(db) {
                        self.target_gain = gain;
                    }
                }
            }
            Err(_) => (),
        }
    }

    fn apply(&mut self, frame: [f64; 2]) -> [f64; 2] {
        // A short per-sample ramp avoids clicks when the slider moves.
        self.current_gain += (self.target_gain - self.current_gain) * 0.004;
        frame.map(|sample| sample * self.current_gain)
    }
}

fn endpoint_attenuation(db: f32) -> Option<f64> {
    db.is_finite()
        .then(|| 10_f64.powf(f64::from(db.min(0.0)) / 20.0))
}

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        // Balance the matching CoInitializeEx on this thread.
        unsafe { CoUninitialize() }
    }
}

struct MixFormat(*mut WAVEFORMATEX);

fn mix_format(audio: &IAudioClient) -> Result<MixFormat, String> {
    // GetMixFormat allocates a caller-owned format descriptor.
    let format =
        unsafe { audio.GetMixFormat() }.map_err(operation("Read Windows audio mix format"))?;
    if format.is_null() {
        return Err("Windows returned an empty audio mix format.".into());
    }
    Ok(MixFormat(format))
}

impl MixFormat {
    fn base(&self) -> WAVEFORMATEX {
        // GetMixFormat guarantees the base descriptor; it may be packed.
        unsafe { self.0.read_unaligned() }
    }

    fn stereo(&self, rates: &[u32]) -> Result<PcmFormat, String> {
        let format = self.base();
        let rate = format.nSamplesPerSec;
        if format.nChannels != 2 || !rates.contains(&rate) {
            return Err(format!(
                "The {rate} Hz Windows mix is not in a supported stereo format."
            ));
        }
        let subtype = match format.wFormatTag {
            1 => PCM_SUBTYPE,
            3 => FLOAT_SUBTYPE,
            0xfffe if format.cbSize >= 22 => {
                // The extensible tag and size guarantee the subtype field is present.
                unsafe {
                    self.0
                        .cast::<WAVEFORMATEXTENSIBLE>()
                        .read_unaligned()
                        .SubFormat
                }
            }
            _ => return Err("Unsupported Windows audio mix format.".into()),
        };
        let pcm = match format.wBitsPerSample {
            16 if subtype == PCM_SUBTYPE => PcmFormat::Signed16,
            24 if subtype == PCM_SUBTYPE => PcmFormat::Signed24,
            32 if subtype == PCM_SUBTYPE => PcmFormat::Signed32,
            32 if subtype == FLOAT_SUBTYPE => PcmFormat::Float32,
            _ => return Err(
                "Live LDAC supports 16-, 24-, and 32-bit integer or 32-bit float Windows mixes."
                    .into(),
            ),
        };
        if usize::from(format.nBlockAlign) != pcm.frame_bytes() {
            return Err("Invalid Windows stereo mix alignment.".into());
        }
        Ok(pcm)
    }
}

impl Drop for MixFormat {
    fn drop(&mut self) {
        // GetMixFormat transfers ownership of a COM task allocator allocation.
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}

fn operation(name: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |error| format!("{name}: {error}")
}

#[cfg(test)]
mod tests {
    use super::endpoint_attenuation;

    #[test]
    fn windows_volume_is_decibel_attenuation_with_unity_at_full_volume() {
        assert_eq!(endpoint_attenuation(0.0), Some(1.0));
        assert_eq!(endpoint_attenuation(6.0), Some(1.0));
        assert!((endpoint_attenuation(-6.0206).unwrap() - 0.5).abs() < 0.00001);
        assert_eq!(endpoint_attenuation(f32::NAN), None);
    }
}
