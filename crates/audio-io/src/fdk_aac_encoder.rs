//! Peak-limited AAC-LC. Raw access units are wrapped in LATM by the transport.
use std::{
    ffi::c_void,
    os::windows::ffi::OsStrExt,
    ptr::{NonNull, null_mut},
};

use bt_avdtp::aac::AacFrameBudget;
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
        LoadLibraryExW,
    },
};

type Procedure = unsafe extern "system" fn() -> isize;
type Create = unsafe extern "C" fn(u32, u32) -> *mut c_void;
type Destroy = unsafe extern "C" fn(*mut c_void);
type Encode = unsafe extern "C" fn(*mut c_void, *const i16, u32, *mut u8, u32) -> i32;
type Abi = unsafe extern "C" fn() -> u32;
type Bitrate = unsafe extern "C" fn(*mut c_void) -> u32;

struct Library(HMODULE);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

pub struct FdkAacEncoder {
    context: NonNull<c_void>,
    encode: Encode,
    destroy: Destroy,
    budget: AacFrameBudget,
    bitrate: u32,
    _library: Library,
}
impl FdkAacEncoder {
    pub fn new(receiver_ceiling: u32, media_mtu: u16) -> Result<Self, String> {
        let budget = AacFrameBudget::for_mtu(media_mtu, receiver_ceiling)
            .map_err(|_| "The media packet is too small for complete AAC frames.")?;
        // FDK's bit reservoir/byte alignment can exceed the nominal peak by a
        // few bytes. Leave a guard inside the transport's hard raw-byte limit.
        let peak = ((budget.maximum_raw_bytes().saturating_sub(8) as u64 * 375)
            .min(u64::from(budget.bitrate()))
            / 1000
            * 1000) as u32;
        if peak < 64_000 {
            return Err("The media packet is too small for peak-limited AAC.".into());
        }
        let path = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .with_file_name("serein-aac.dll");
        let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
        // Only the verified adjacent encoder and system dependencies may load.
        let module = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if module.is_null() {
            return Err("Could not load the bundled serein-aac.dll encoder.".into());
        }
        let library = Library(module);
        unsafe {
            let abi = GetProcAddress(module, c"serein_aac_abi".as_ptr().cast())
                .ok_or("Invalid AAC encoder ABI.")?;
            if std::mem::transmute::<Procedure, Abi>(abi)() != 1 {
                return Err("Unsupported AAC encoder ABI.".into());
            }
            let create = GetProcAddress(module, c"serein_aac_create".as_ptr().cast())
                .ok_or("Missing AAC create procedure.")?;
            let encode = GetProcAddress(module, c"serein_aac_encode".as_ptr().cast())
                .ok_or("Missing AAC encode procedure.")?;
            let destroy = GetProcAddress(module, c"serein_aac_destroy".as_ptr().cast())
                .ok_or("Missing AAC destroy procedure.")?;
            let bitrate = GetProcAddress(module, c"serein_aac_bitrate".as_ptr().cast())
                .ok_or("Missing AAC bitrate procedure.")?;
            let create = std::mem::transmute::<Procedure, Create>(create);
            let context = NonNull::new(create(peak, peak))
                .ok_or("Could not initialize the peak-limited AAC encoder.")?;
            let encoder = Self {
                context,
                encode: std::mem::transmute::<Procedure, Encode>(encode),
                destroy: std::mem::transmute::<Procedure, Destroy>(destroy),
                budget,
                bitrate: std::mem::transmute::<Procedure, Bitrate>(bitrate)(context.as_ptr()),
                _library: library,
            };
            if encoder.bitrate < 64_000 || encoder.bitrate > budget.bitrate() {
                return Err("The AAC encoder exceeded the negotiated packet budget.".into());
            }
            Ok(encoder)
        }
    }
    pub fn bitrate(&self) -> u32 {
        self.bitrate
    }
    pub fn encode(&mut self, left: &[f64], right: &[f64]) -> Result<Vec<Vec<u8>>, String> {
        if left.len() != 1024 || right.len() != 1024 {
            return Err("Invalid AAC PCM frame length.".into());
        }
        let mut pcm = [0_i16; 2048];
        for i in 0..1024 {
            for (channel, sample) in [left[i], right[i]].into_iter().enumerate() {
                pcm[2 * i + channel] = if sample.is_finite() {
                    (sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16
                } else {
                    0
                };
            }
        }
        let mut output = [0_u8; 8192];
        let count = unsafe {
            (self.encode)(
                self.context.as_ptr(),
                pcm.as_ptr(),
                2048,
                output.as_mut_ptr(),
                output.len() as u32,
            )
        };
        if count < 0 || count as usize > self.budget.maximum_raw_bytes() {
            return Err("AAC output exceeded its complete-frame packet budget.".into());
        }
        Ok(if count == 0 {
            Vec::new()
        } else {
            vec![output[..count as usize].to_vec()]
        })
    }
}
impl Drop for FdkAacEncoder {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.context.as_ptr());
        }
    }
}
