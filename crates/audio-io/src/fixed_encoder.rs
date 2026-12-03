use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{NonNull, null_mut};

use bt_avdtp::a2dp::{FixedCodec, SbcConfig};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};

type Destroy = unsafe extern "C" fn(*mut c_void);
type Create = unsafe extern "C" fn() -> *mut c_void;
type Procedure = unsafe extern "system" fn() -> isize;
type Encode = unsafe extern "C" fn(
    *mut c_void,
    i32,
    i32,
    i32,
    i32,
    i32,
    *const i16,
    *const i16,
    u32,
    *mut u8,
    u32,
) -> i32;

pub(crate) struct Library(pub(crate) HMODULE);

impl Library {
    pub(crate) fn load(name: &str) -> Result<Self, String> {
        let path = std::env::current_exe()
            .map_err(|error| format!("Find encoder bundle: {error}"))?
            .with_file_name(name);
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // Resolve only the bundled library and system dependencies.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err(format!("Could not load the bundled {name} encoder."));
        }
        Ok(Self(module))
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // The module is owned by this object and the encoder context is already destroyed.
        unsafe { FreeLibrary(self.0) };
    }
}

pub struct SbcEncoder {
    config: SbcConfig,
    context: NonNull<c_void>,
    encode: Encode,
    destroy: Destroy,
    _library: Library,
}

impl SbcEncoder {
    pub fn new(config: SbcConfig) -> Result<Self, String> {
        let library = Library::load("openldac-sbc.dll")?;
        let module = library.0;
        // These symbols are defined by the bundled C wrapper. The module lives through their use.
        unsafe {
            let create = GetProcAddress(module, c"openldac_sbc_create".as_ptr().cast())
                .ok_or("Invalid SBC encoder bundle.")?;
            let destroy = GetProcAddress(module, c"openldac_sbc_destroy".as_ptr().cast())
                .ok_or("Invalid SBC encoder bundle.")?;
            let encode = GetProcAddress(module, c"openldac_sbc_encode_v2".as_ptr().cast())
                .ok_or("Invalid SBC encoder bundle.")?;
            let create = std::mem::transmute::<Procedure, Create>(create);
            Ok(Self {
                config,
                context: NonNull::new(create()).ok_or("Could not initialize the SBC encoder.")?,
                encode: std::mem::transmute::<Procedure, Encode>(encode),
                destroy: std::mem::transmute::<Procedure, Destroy>(destroy),
                _library: library,
            })
        }
    }

    pub fn append(
        &mut self,
        left: &[f64],
        right: &[f64],
        output: &mut Vec<u8>,
    ) -> Result<(), String> {
        let pcm = |sample: f64| (sample * 32768.0).round() as i16;
        let samples = self.config.samples_per_frame();
        if left.len() != samples || right.len() != samples {
            return Err("Invalid SBC PCM size".into());
        }
        let mut l = [0_i16; 128];
        let mut r = [0_i16; 128];
        for (target, source) in l.iter_mut().zip(left) {
            *target = pcm(*source);
        }
        for (target, source) in r.iter_mut().zip(right) {
            *target = pcm(*source);
        }
        let mut frame = [0_u8; 1024];
        // The validated configuration gives the input length; the ABI also bounds output.
        let encoded = unsafe {
            (self.encode)(
                self.context.as_ptr(),
                i32::from(self.config.encoder_mode()),
                i32::from(self.config.bitpool()),
                i32::from(self.config.blocks()),
                i32::from(self.config.subbands()),
                i32::from(self.config.allocation() == bt_avdtp::a2dp::Allocation::Snr),
                l.as_ptr(),
                r.as_ptr(),
                samples as u32,
                frame.as_mut_ptr(),
                frame.len() as u32,
            )
        };
        if encoded != self.config.frame_bytes() as i32 {
            return Err("The SBC encoder returned an invalid frame size.".into());
        }
        output.extend_from_slice(&frame[..encoded as usize]);
        Ok(())
    }
}

pub enum FixedEncoder {
    Sbc(SbcEncoder),
    Aptx(AptxEncoder),
    Opus(OpusEncoder),
    LhdcV5(crate::lhdc_v5_encoder::LhdcV5Encoder),
}

impl FixedEncoder {
    pub fn set_sbc_config(&mut self, config: SbcConfig) {
        if let Self::Sbc(encoder) = self {
            encoder.config = config;
        }
    }
    pub fn new(codec: FixedCodec) -> Result<Self, String> {
        match codec {
            FixedCodec::Sbc(config) => SbcEncoder::new(config).map(Self::Sbc),
            FixedCodec::Aptx { hd } => AptxEncoder::new(hd).map(Self::Aptx),
            FixedCodec::Opus(_) => OpusEncoder::new().map(Self::Opus),
            FixedCodec::LhdcV5(config) => {
                crate::lhdc_v5_encoder::LhdcV5Encoder::new(config).map(Self::LhdcV5)
            }
        }
    }

    pub fn append(
        &mut self,
        left: &[f64],
        right: &[f64],
        output: &mut Vec<u8>,
    ) -> Result<(), String> {
        match self {
            Self::Sbc(encoder) => encoder.append(left, right, output),
            Self::Aptx(encoder) => encoder.append(
                left.try_into().map_err(|_| "Invalid aptX PCM size")?,
                right.try_into().map_err(|_| "Invalid aptX PCM size")?,
                output,
            ),
            Self::Opus(encoder) => encoder.append(left, right, output),
            Self::LhdcV5(encoder) => encoder.append(left, right, output),
        }
    }
}

type EncodeOpus = unsafe extern "C" fn(*mut c_void, *const f32, u32, *mut u8, u32) -> i32;

pub struct OpusEncoder {
    context: NonNull<c_void>,
    encode: EncodeOpus,
    destroy: Destroy,
    _library: Library,
}

impl OpusEncoder {
    fn new() -> Result<Self, String> {
        let library = Library::load("openldac-opus.dll")?;
        // Function signatures are fixed by vendor/opus/openldac.c; keep the DLL alive.
        unsafe {
            let create = GetProcAddress(library.0, c"openldac_opus_create".as_ptr().cast())
                .ok_or("Invalid Opus encoder bundle")?;
            let destroy = GetProcAddress(library.0, c"openldac_opus_destroy".as_ptr().cast())
                .ok_or("Invalid Opus encoder bundle")?;
            let encode = GetProcAddress(library.0, c"openldac_opus_encode".as_ptr().cast())
                .ok_or("Invalid Opus encoder bundle")?;
            let create = std::mem::transmute::<Procedure, Create>(create);
            Ok(Self {
                context: NonNull::new(create()).ok_or("Could not initialize Opus")?,
                encode: std::mem::transmute::<Procedure, EncodeOpus>(encode),
                destroy: std::mem::transmute::<Procedure, Destroy>(destroy),
                _library: library,
            })
        }
    }

    fn append(&mut self, left: &[f64], right: &[f64], output: &mut Vec<u8>) -> Result<(), String> {
        if left.len() != 960 || right.len() != 960 {
            return Err("Invalid Opus PCM size".into());
        }
        let mut pcm = [0_f32; 1920];
        for (target, (&l, &r)) in pcm.chunks_exact_mut(2).zip(left.iter().zip(right)) {
            if !l.is_finite() || !r.is_finite() {
                return Err("Non-finite Opus PCM".into());
            }
            target.copy_from_slice(&[l.clamp(-1.0, 1.0) as f32, r.clamp(-1.0, 1.0) as f32]);
        }
        let mut packet = [0; 640];
        // Both fixed-size buffers stay valid for the duration of the call.
        let length = unsafe {
            (self.encode)(
                self.context.as_ptr(),
                pcm.as_ptr(),
                960,
                packet.as_mut_ptr(),
                640,
            )
        };
        if length != 640 {
            return Err("Opus encoder returned an invalid CBR packet".into());
        }
        output.extend_from_slice(&packet);
        Ok(())
    }
}

impl Drop for OpusEncoder {
    fn drop(&mut self) {
        // Release the context while its library is still loaded.
        unsafe { (self.destroy)(self.context.as_ptr()) };
    }
}

type CreateAptx = unsafe extern "C" fn(i32) -> *mut c_void;
type EncodeAptx =
    unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut u8, usize, *mut usize) -> usize;

pub struct AptxEncoder {
    context: NonNull<c_void>,
    encode: EncodeAptx,
    destroy: Destroy,
    frame_bytes: usize,
    _library: Library,
}

impl AptxEncoder {
    fn new(hd: bool) -> Result<Self, String> {
        let library = Library::load("openldac-aptx.dll")?;
        // Resolve the stable libfreeaptx C ABI from the module held by this encoder.
        unsafe {
            let create = GetProcAddress(library.0, c"aptx_init".as_ptr().cast())
                .ok_or("Invalid aptX encoder bundle.")?;
            let encode = GetProcAddress(library.0, c"aptx_encode".as_ptr().cast())
                .ok_or("Invalid aptX encoder bundle.")?;
            let destroy = GetProcAddress(library.0, c"aptx_finish".as_ptr().cast())
                .ok_or("Invalid aptX encoder bundle.")?;
            let create = std::mem::transmute::<Procedure, CreateAptx>(create);
            Ok(Self {
                context: NonNull::new(create(i32::from(hd))).ok_or("Could not initialize aptX.")?,
                encode: std::mem::transmute::<Procedure, EncodeAptx>(encode),
                destroy: std::mem::transmute::<Procedure, Destroy>(destroy),
                frame_bytes: FixedCodec::Aptx { hd }.frame_bytes(),
                _library: library,
            })
        }
    }

    fn append(
        &mut self,
        left: [f64; 128],
        right: [f64; 128],
        output: &mut Vec<u8>,
    ) -> Result<(), String> {
        let mut pcm = [0_u8; 768];
        for (target, (left, right)) in pcm.chunks_exact_mut(6).zip(left.into_iter().zip(right)) {
            for (bytes, sample) in target.chunks_exact_mut(3).zip([left, right]) {
                let value = (sample * 8_388_608.0)
                    .round()
                    .clamp(-8_388_608.0, 8_388_607.0) as i32;
                bytes.copy_from_slice(&value.to_le_bytes()[..3]);
            }
        }
        let mut data = [0_u8; 192];
        let mut written = 0;
        // The packed input and output remain live and their lengths accompany the pointers.
        let used = unsafe {
            (self.encode)(
                self.context.as_ptr(),
                pcm.as_ptr(),
                pcm.len(),
                data.as_mut_ptr(),
                data.len(),
                &mut written,
            )
        };
        if used != pcm.len() || written != self.frame_bytes {
            return Err("The aptX encoder returned an invalid frame size.".into());
        }
        output.extend_from_slice(&data[..written]);
        Ok(())
    }
}

impl Drop for AptxEncoder {
    fn drop(&mut self) {
        // Destroy the encoder before unloading its module.
        unsafe { (self.destroy)(self.context.as_ptr()) };
    }
}

impl Drop for SbcEncoder {
    fn drop(&mut self) {
        // The context is owned by this encoder and the DLL stays loaded until after this call.
        unsafe { (self.destroy)(self.context.as_ptr()) };
    }
}
