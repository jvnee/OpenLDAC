use std::io;
use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Devices::Bluetooth::{
    BLUETOOTH_FIND_RADIO_PARAMS, BLUETOOTH_RADIO_INFO, BluetoothFindFirstRadio,
    BluetoothFindNextRadio, BluetoothFindRadioClose, BluetoothGetRadioInfo,
};
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_ITEMS};

pub fn print() -> Result<(), String> {
    println!("OpenLDAC controller diagnostic (read-only status)");
    let params = BLUETOOTH_FIND_RADIO_PARAMS {
        dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
    };
    let mut radio = null_mut();
    // Windows writes the first radio handle into `radio` and returns a search handle.
    let search = unsafe { BluetoothFindFirstRadio(&params, &mut radio) };
    if search.is_null() {
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ERROR_NO_MORE_ITEMS as i32) {
            println!("Windows Bluetooth found no radios. A radio on WinUSB is not listed here.");
            return Ok(());
        }
        return Err(format!("Enumerate Windows Bluetooth radios: {error}"));
    }

    let result = loop {
        // The ABI structure contains integer fields and an integer union.
        let mut radio_info: BLUETOOTH_RADIO_INFO = unsafe { std::mem::zeroed() };
        radio_info.dwSize = size_of::<BLUETOOTH_RADIO_INFO>() as u32;
        // The live handle is closed after the read, including on error.
        let status = unsafe { BluetoothGetRadioInfo(radio, &mut radio_info) };
        unsafe { CloseHandle(radio) };
        if status != 0 {
            break Err(format!(
                "Read Windows Bluetooth radio: {}",
                io::Error::from_raw_os_error(status as i32)
            ));
        }
        let manufacturer = if radio_info.manufacturer == 0x08e7 {
            "Barrot"
        } else {
            "Bluetooth radio"
        };
        println!(
            "{manufacturer} detected on the Windows Bluetooth stack (company 0x{:04X}, LMP subversion {}).",
            radio_info.manufacturer, radio_info.lmpSubversion
        );
        // Only a successful call provides another radio handle.
        if unsafe { BluetoothFindNextRadio(search, &mut radio) } == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_NO_MORE_ITEMS as i32) {
                break Ok(());
            }
            break Err(format!("Enumerate the next Bluetooth radio: {error}"));
        }
    };
    unsafe { BluetoothFindRadioClose(search) };
    result
}
