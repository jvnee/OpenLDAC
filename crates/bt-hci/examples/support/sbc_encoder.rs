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
type Encode =
    unsafe extern "C" fn(*mut c_void, i32, i32, *const i16, *const i16, *mut u8, u32) -> i32;

struct Library(HMODULE);

impl Library {
    fn load(name: &str) -> Result<Self, String> {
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

pub(super) struct SbcEncoder {
    config: SbcConfig,
    context: NonNull<c_void>,
    encode: Encode,
    destroy: Destroy,
    _library: Library,
}

impl SbcEncoder {
    pub(super) fn new(config: SbcConfig) -> Result<Self, String> {
        let library = Library::load("openldac-sbc.dll")?;
        let module = library.0;
        // These symbols are defined by the bundled C wrapper. The module lives through their use.
        unsafe {
            let create = GetProcAddress(module, c"openldac_sbc_create".as_ptr().cast())
                .ok_or("Invalid SBC encoder bundle.")?;
            let destroy = GetProcAddress(module, c"openldac_sbc_destroy".as_ptr().cast())
                .ok_or("Invalid SBC encoder bundle.")?;
            let encode = GetProcAddress(module, c"openldac_sbc_encode".as_ptr().cast())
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

    pub(super) fn append(
        &mut self,
        left: [f64; 128],
        right: [f64; 128],
        output: &mut Vec<u8>,
    ) -> Result<(), String> {
        let pcm = |sample: f64| (sample * 32768.0).round() as i16;
        let left = left.map(pcm);
        let right = right.map(pcm);
        let mut frame = [0_u8; 256];
        // The encoder reads exactly 128 samples per channel and respects the output buffer length.
        let encoded = unsafe {
            (self.encode)(
                self.context.as_ptr(),
                i32::from(self.config.encoder_mode()),
                i32::from(self.config.bitpool()),
                left.as_ptr(),
                right.as_ptr(),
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

pub(super) enum FixedEncoder {
    Sbc(SbcEncoder),
    Aptx(AptxEncoder),
}

impl FixedEncoder {
    pub(super) fn new(codec: FixedCodec) -> Result<Self, String> {
        match codec {
            FixedCodec::Sbc(config) => SbcEncoder::new(config).map(Self::Sbc),
            FixedCodec::Aptx { hd } => AptxEncoder::new(hd).map(Self::Aptx),
        }
    }

    pub(super) fn append(
        &mut self,
        left: [f64; 128],
        right: [f64; 128],
        output: &mut Vec<u8>,
    ) -> Result<(), String> {
        match self {
            Self::Sbc(encoder) => encoder.append(left, right, output),
            Self::Aptx(encoder) => encoder.append(left, right, output),
        }
    }
}

type CreateAptx = unsafe extern "C" fn(i32) -> *mut c_void;
type EncodeAptx =
    unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut u8, usize, *mut usize) -> usize;

pub(super) struct AptxEncoder {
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
