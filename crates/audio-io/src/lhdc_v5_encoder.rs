//! Optional, experimental LHDC V5 encoder; one complete 5 ms frame per call.
use crate::fixed_encoder::Library;
use bt_avdtp::lhdc::LhdcV5Config;
use std::{ffi::c_void, ptr::NonNull};
use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
type Procedure = unsafe extern "system" fn() -> isize;
type Abi = unsafe extern "C" fn() -> u32;
type Create = unsafe extern "C" fn(u32, u32) -> *mut c_void;
type Destroy = unsafe extern "C" fn(*mut c_void);
type Encode =
    unsafe extern "C" fn(*mut c_void, *const f64, *const f64, u32, *mut u8, u32, *mut u32) -> i32;
pub struct LhdcV5Encoder {
    context: NonNull<c_void>,
    encode: Encode,
    destroy: Destroy,
    config: LhdcV5Config,
    _library: Library,
}
impl LhdcV5Encoder {
    pub fn new(config: LhdcV5Config) -> Result<Self, String> {
        let library = Library::load("serein-lhdc-v5.dll")?;
        // The pinned adapter has a versioned C ABI and lives through all calls.
        unsafe {
            let symbol = |name: &std::ffi::CStr| {
                GetProcAddress(library.0, name.as_ptr().cast())
                    .ok_or("Invalid LHDC V5 encoder bundle.")
            };
            let abi = std::mem::transmute::<Procedure, Abi>(symbol(c"serein_lhdc_abi")?);
            if abi() != 1 {
                return Err("Unsupported LHDC V5 encoder ABI.".into());
            }
            let create = std::mem::transmute::<Procedure, Create>(symbol(c"serein_lhdc_create")?);
            let destroy =
                std::mem::transmute::<Procedure, Destroy>(symbol(c"serein_lhdc_destroy")?);
            let encode = std::mem::transmute::<Procedure, Encode>(symbol(c"serein_lhdc_encode")?);
            // The minimum upstream host budget emits a single 252-byte frame.
            // Transport code batches complete frames against the negotiated MTU.
            let context = NonNull::new(create(u32::from(config.bits()), 300))
                .ok_or("Could not initialize LHDC V5.")?;
            Ok(Self {
                context,
                encode,
                destroy,
                config,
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
        if left.len() != 240 || right.len() != 240 {
            return Err("Invalid LHDC V5 PCM frame size.".into());
        }
        let mut frame = [0_u8; 300];
        let mut count = 0;
        let wrote = unsafe {
            (self.encode)(
                self.context.as_ptr(),
                left.as_ptr(),
                right.as_ptr(),
                240,
                frame.as_mut_ptr(),
                300,
                &mut count,
            )
        };
        if wrote <= 0 || wrote as usize > frame.len() || count != 1 {
            return Err("LHDC V5 did not produce one complete frame.".into());
        }
        let frame = &frame[..wrote as usize];
        if self
            .config
            .frame_count(frame)
            .map_err(|_| "Invalid LHDC V5 output framing.")?
            != 1
        {
            return Err("Invalid LHDC V5 output frame count.".into());
        }
        output.extend_from_slice(frame);
        Ok(())
    }
}
impl Drop for LhdcV5Encoder {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.context.as_ptr());
        }
    }
}
