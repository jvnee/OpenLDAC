//! Sony AOSP LDAC, loaded from the verified application bundle only.
use std::{
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    ptr::{NonNull, null_mut},
};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
        LoadLibraryExW,
    },
};

type Procedure = unsafe extern "system" fn() -> isize;
type Create = unsafe extern "C" fn(i32) -> *mut c_void;
type Destroy = unsafe extern "C" fn(*mut c_void);
type Encode =
    unsafe extern "C" fn(*mut c_void, i32, *const f64, *const f64, u32, *mut u8, u32) -> i32;
type Abi = unsafe extern "C" fn() -> u32;
struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

pub struct SonyLdacEncoder {
    context: NonNull<c_void>,
    encode: Encode,
    destroy: Destroy,
    samples: usize,
    _library: Library,
}
impl SonyLdacEncoder {
    pub fn new(rate: u32) -> Result<Self, String> {
        let samples = match rate {
            44100 | 48000 => 128,
            88200 | 96000 => 256,
            _ => return Err("Unsupported Sony LDAC sample rate.".into()),
        };
        let path = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("serein-sony-ldac.dll");
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err("Could not load the bundled serein-sony-ldac.dll encoder.".into());
        }
        let library = Library(module);
        // The adapter owns a fixed C ABI, and this object keeps its module alive.
        unsafe {
            let abi = GetProcAddress(module, c"serein_ldac_abi".as_ptr().cast())
                .ok_or("Invalid Sony LDAC encoder ABI.")?;
            if std::mem::transmute::<Procedure, Abi>(abi)() != 1 {
                return Err("Unsupported Sony LDAC encoder ABI.".into());
            }
            let create = GetProcAddress(module, c"serein_ldac_create".as_ptr().cast())
                .ok_or("Missing Sony LDAC create procedure.")?;
            let destroy = GetProcAddress(module, c"serein_ldac_destroy".as_ptr().cast())
                .ok_or("Missing Sony LDAC destroy procedure.")?;
            let encode = GetProcAddress(module, c"serein_ldac_encode".as_ptr().cast())
                .ok_or("Missing Sony LDAC encode procedure.")?;
            let context = NonNull::new(std::mem::transmute::<Procedure, Create>(create)(
                rate as i32,
            ))
            .ok_or("Could not initialize Sony LDAC.")?;
            Ok(Self {
                context,
                encode: std::mem::transmute::<Procedure, Encode>(encode),
                destroy: std::mem::transmute::<Procedure, Destroy>(destroy),
                samples,
                _library: library,
            })
        }
    }
    pub fn encode(
        &mut self,
        left: &[f64],
        right: &[f64],
        frame_bytes: usize,
    ) -> Result<Vec<u8>, String> {
        if left.len() != self.samples
            || right.len() != self.samples
            || ![110, 220, 330].contains(&frame_bytes)
        {
            return Err("Invalid Sony LDAC frame parameters.".into());
        }
        let mut output = vec![0; 330];
        let wrote = unsafe {
            (self.encode)(
                self.context.as_ptr(),
                frame_bytes as i32,
                left.as_ptr(),
                right.as_ptr(),
                self.samples as u32,
                output.as_mut_ptr(),
                output.len() as u32,
            )
        };
        if wrote != frame_bytes as i32 {
            return Err("Sony LDAC encoding failed.".into());
        }
        output.truncate(frame_bytes);
        Ok(output)
    }
}
impl Drop for SonyLdacEncoder {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.context.as_ptr());
        }
    }
}
