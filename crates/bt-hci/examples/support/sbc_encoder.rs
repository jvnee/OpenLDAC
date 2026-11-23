use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::ptr::{NonNull, null_mut};

use bt_avdtp::a2dp::SbcConfig;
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
        let path = std::env::current_exe()
            .map_err(|error| format!("Find SBC encoder bundle: {error}"))?
            .with_file_name("openldac-sbc.dll");
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // Use the sibling DLL by absolute path and restrict dependency resolution.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err("The SBC encoder DLL is missing or could not be loaded.".into());
        }
        let library = Library(module);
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

impl Drop for SbcEncoder {
    fn drop(&mut self) {
        // The context is owned by this encoder and the DLL stays loaded until after this call.
        unsafe { (self.destroy)(self.context.as_ptr()) };
    }
}
