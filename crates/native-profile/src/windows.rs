use std::{
    ffi::{OsString, c_void},
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::OsStringExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::PathBuf,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
};

use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
            CM_Get_Device_Interface_ListW, CM_NOTIFY_ACTION,
            CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL, CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL,
            CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
            CM_Register_Notification, CM_Unregister_Notification, CR_BUFFER_SMALL, CR_SUCCESS,
            HCMNOTIFICATION,
        },
        Foundation::{ERROR_IO_PENDING, ERROR_SUCCESS, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Storage::FileSystem::FILE_FLAG_OVERLAPPED,
        System::{
            IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED},
            Threading::{CreateEventW, SetEvent, WaitForSingleObject},
        },
    },
    core::GUID,
};

use crate::{Channel, ChannelMtu, L2capLink, MAX_L2CAP_MTU, validate_mtu};

pub mod control;

const INTERFACE: GUID = GUID::from_u128(0x20ed7d8d_b7fe_443b_9ccd_8e7572febb87);
const ABI: u32 = 1;
const OPEN: u32 = 0x22e004;
const SEND: u32 = 0x22e008;
const RECEIVE: u32 = 0x22e00c;
const CLOSE: u32 = 0x22e010;
const POLL: u32 = 0x22e014;

pub struct ProfileChanges {
    registration: HCMNOTIFICATION,
    event: Option<OwnedHandle>,
}

impl ProfileChanges {
    pub fn subscribe() -> io::Result<Self> {
        // The unnamed auto-reset event coalesces arrivals when several updates are pending.
        let handle = unsafe { CreateEventW(null(), 0, 0, null()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // CreateEventW returns a handle owned by the caller.
        let event = unsafe { OwnedHandle::from_raw_handle(handle) };
        // The remaining fields and unused part of the union are reserved and must be zero.
        let mut filter: CM_NOTIFY_FILTER = unsafe { std::mem::zeroed() };
        filter.cbSize = size_of::<CM_NOTIFY_FILTER>() as u32;
        filter.FilterType = CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE;
        filter.u.DeviceInterface.ClassGuid = INTERFACE;
        let mut registration = null_mut();
        // The event outlives every callback, including one delivered during registration.
        let result = unsafe {
            CM_Register_Notification(
                &filter,
                handle.cast_const(),
                Some(profile_changed),
                &mut registration,
            )
        };
        if result != CR_SUCCESS {
            return Err(io::Error::other(format!(
                "Bluetooth notification registration failed ({result:#x})"
            )));
        }
        Ok(Self {
            registration,
            event: Some(event),
        })
    }

    pub fn wait(&self, milliseconds: u32) -> io::Result<bool> {
        let event = self.event.as_ref().expect("registration owns its event");
        // The event remains open until the registration is dropped.
        match unsafe { WaitForSingleObject(event.as_raw_handle(), milliseconds) } {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

impl Drop for ProfileChanges {
    fn drop(&mut self) {
        // Unregister on the service thread so Windows can drain outstanding callbacks.
        if unsafe { CM_Unregister_Notification(self.registration) } != CR_SUCCESS {
            // A callback may still use this handle. Let process exit close it.
            std::mem::forget(self.event.take());
        }
    }
}

unsafe extern "system" fn profile_changed(
    _: HCMNOTIFICATION,
    context: *const c_void,
    action: CM_NOTIFY_ACTION,
    _: *const CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    if matches!(
        action,
        CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL | CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL
    ) {
        // The context is the event handle passed to CM_Register_Notification.
        unsafe { SetEvent(context.cast_mut()) };
    }
    ERROR_SUCCESS
}

pub struct WindowsLink {
    file: File,
    shutdown: Option<&'static AtomicBool>,
    key: u64,
}

impl WindowsLink {
    pub fn connect() -> io::Result<Self> {
        Self::connect_inner(None)
    }

    pub fn connect_with_shutdown(shutdown: &'static AtomicBool) -> io::Result<Self> {
        Self::connect_inner(Some(shutdown))
    }

    fn connect_inner(shutdown: Option<&'static AtomicBool>) -> io::Result<Self> {
        let paths = interfaces()?;
        let [path] = paths.as_slice() else {
            return Err(io::Error::new(
                if paths.is_empty() {
                    io::ErrorKind::NotFound
                } else {
                    io::ErrorKind::InvalidInput
                },
                "connect exactly one headset with the serein native test profile bound",
            ));
        };
        let key = crate::playback::device_key(&path.to_string_lossy()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "the native profile has no valid headset identity",
            )
        })?;
        OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OVERLAPPED)
            .open(path)
            .map(|file| Self {
                file,
                shutdown,
                key,
            })
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("Open native Bluetooth profile: {error}"),
                )
            })
    }

    pub fn device_key(&self) -> u64 {
        self.key
    }

    fn request(&self, code: u32, input: &[u8], output: &mut [u8]) -> io::Result<usize> {
        // Stop starting Bluetooth operations during shutdown. Close remains available
        // so the driver can release the two channels before the file is dropped.
        if code != CLOSE
            && self
                .shutdown
                .is_some_and(|flag| flag.load(Ordering::Acquire))
        {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Native playback is stopping",
            ));
        }
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return Err(io::Error::last_os_error());
        }
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
        overlapped.hEvent = event.as_raw_handle();
        let handle = self.file.as_raw_handle().cast();
        let mut written = 0;
        // Retain both buffers, OVERLAPPED and event until actual completion,
        // including a cancellation that raced successful channel creation.
        let ok = unsafe {
            DeviceIoControl(
                handle,
                code,
                input.as_ptr().cast(),
                input.len() as u32,
                output.as_mut_ptr().cast(),
                output.len() as u32,
                &mut written,
                &mut overlapped,
            )
        };
        let mut completed = ok != 0;
        let mut error = if completed {
            None
        } else {
            Some(io::Error::last_os_error())
        };
        if error.as_ref().and_then(io::Error::raw_os_error) == Some(ERROR_IO_PENDING as i32) {
            let mut cancelled = false;
            loop {
                let wait = unsafe { WaitForSingleObject(event.as_raw_handle(), 50) };
                if wait == WAIT_OBJECT_0 {
                    break;
                }
                if !cancelled
                    && (wait != WAIT_TIMEOUT
                        || (code != CLOSE
                            && self
                                .shutdown
                                .is_some_and(|flag| flag.load(Ordering::Acquire))))
                {
                    unsafe { CancelIoEx(handle, &overlapped) };
                    cancelled = true;
                }
            }
            completed = unsafe { GetOverlappedResult(handle, &overlapped, &mut written, 0) } != 0;
            error = if completed {
                None
            } else {
                Some(io::Error::last_os_error())
            };
        }
        if let Some(error) = error {
            if code != POLL || !matches!(error.raw_os_error(), Some(121 | 1460)) {
                eprintln!("Native Bluetooth request {code:#x} failed: {error}");
            }
            return Err(error);
        }
        if written as usize > output.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid driver response size",
            ));
        }
        Ok(written as usize)
    }
}

impl L2capLink for WindowsLink {
    fn open(&mut self, channel: Channel) -> io::Result<ChannelMtu> {
        let mut response = [0; 8];
        if self
            .request(OPEN, &header(channel), &mut response)
            .map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("Open native {channel:?} channel: {error}"),
                )
            })?
            != response.len()
            || response[..4] != ABI.to_le_bytes()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "incompatible serein profile driver",
            ));
        }
        let mtu = ChannelMtu {
            send: u16::from_le_bytes([response[4], response[5]]),
            receive: u16::from_le_bytes([response[6], response[7]]),
        };
        validate_mtu(mtu)?;
        Ok(mtu)
    }

    fn send(&mut self, channel: Channel, packet: &[u8]) -> io::Result<()> {
        if packet.is_empty() || packet.len() > usize::from(MAX_L2CAP_MTU) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "packet does not fit the profile bridge",
            ));
        }
        let mut input = [0; 8 + MAX_L2CAP_MTU as usize];
        input[..8].copy_from_slice(&header(channel));
        input[8..8 + packet.len()].copy_from_slice(packet);
        trace_control("send", channel, packet);
        self.request(SEND, &input[..8 + packet.len()], &mut [])?;
        Ok(())
    }

    fn receive(&mut self, channel: Channel, packet: &mut [u8]) -> io::Result<usize> {
        if packet.len() > usize::from(MAX_L2CAP_MTU) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "receive buffer exceeds the bridge limit",
            ));
        }
        let length = self.request(RECEIVE, &header(channel), packet)?;
        trace_control("receive", channel, &packet[..length]);
        Ok(length)
    }

    fn poll_signalling(&mut self, packet: &mut [u8]) -> io::Result<Option<usize>> {
        match self.request(POLL, &header(Channel::Signalling), packet) {
            Ok(length) => Ok(Some(length)),
            Err(error) if matches!(error.raw_os_error(), Some(121 | 1460)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn close(&mut self, channel: Channel) -> io::Result<()> {
        self.request(CLOSE, &header(channel), &mut [])?;
        Ok(())
    }
}

fn trace_control(direction: &str, channel: Channel, packet: &[u8]) {
    if channel == Channel::Signalling && std::env::var_os("OPENLDAC_TRACE_CONTROL").is_some() {
        eprintln!("AVDTP {direction}: {:02x?}", packet);
        if std::env::var("OPENLDAC_TRACE_CONTROL").as_deref() == Ok("eventlog") {
            use windows_sys::Win32::System::EventLog::{
                DeregisterEventSource, EVENTLOG_INFORMATION_TYPE, RegisterEventSourceW,
                ReportEventW,
            };
            let message: Vec<u16> = format!("AVDTP {direction}: {packet:02x?}")
                .encode_utf16()
                .take(4096)
                .chain([0])
                .collect();
            let strings = [message.as_ptr()];
            // Event Log copies the bounded control message before the buffers expire.
            unsafe {
                let source = RegisterEventSourceW(null(), windows_sys::w!("OpenLDACNativeLab"));
                if !source.is_null() {
                    ReportEventW(
                        source,
                        EVENTLOG_INFORMATION_TYPE,
                        0,
                        2,
                        null_mut(),
                        1,
                        0,
                        strings.as_ptr(),
                        null(),
                    );
                    DeregisterEventSource(source);
                }
            }
        }
    }
}

fn header(channel: Channel) -> [u8; 8] {
    let index: u32 = match channel {
        Channel::Signalling => 0,
        Channel::Media => 1,
    };
    let mut header = [0; 8];
    header[..4].copy_from_slice(&ABI.to_le_bytes());
    header[4..].copy_from_slice(&index.to_le_bytes());
    header
}

fn interfaces() -> io::Result<Vec<PathBuf>> {
    for _ in 0..3 {
        let mut size = 0;
        // SetupAPI reports the number of UTF-16 units, including the final terminators.
        let result = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &mut size,
                &INTERFACE,
                null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if result != CR_SUCCESS || !(1..=32_768).contains(&size) {
            return Err(io::Error::other(format!(
                "could not enumerate native profile interfaces: {result:#x}"
            )));
        }
        let mut buffer = vec![0; size as usize];
        // Enumeration may race device installation or removal. Retry if the buffer grew.
        let result = unsafe {
            CM_Get_Device_Interface_ListW(
                &INTERFACE,
                null(),
                buffer.as_mut_ptr(),
                size,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if result == CR_BUFFER_SMALL {
            continue;
        }
        if result != CR_SUCCESS {
            return Err(io::Error::other(format!(
                "could not read native profile interfaces: {result:#x}"
            )));
        }
        return Ok(buffer
            .split(|unit| *unit == 0)
            .take_while(|entry| !entry.is_empty())
            .map(|entry| PathBuf::from(OsString::from_wide(entry)))
            .collect());
    }
    Err(io::Error::other("native profile interfaces kept changing"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::CM_NOTIFY_ACTION_DEVICEQUERYREMOVE;

    #[test]
    fn profile_notifications_wake_the_service_once_per_change() {
        let changes = ProfileChanges::subscribe().unwrap();
        let context = changes.event.as_ref().unwrap().as_raw_handle().cast_const();
        let notify = |action| {
            // The subscription keeps its callback context live during this simulated event.
            assert_eq!(
                unsafe { profile_changed(changes.registration, context, action, null(), 0) },
                ERROR_SUCCESS
            );
        };
        notify(CM_NOTIFY_ACTION_DEVICEQUERYREMOVE);
        assert!(!changes.wait(0).unwrap());
        for action in [
            CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL,
            CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL,
        ] {
            notify(action);
            assert!(changes.wait(0).unwrap());
            assert!(!changes.wait(0).unwrap());
        }
    }
}
#[test]
fn shutdown_prevents_new_driver_operations() {
    static STOPPING: AtomicBool = AtomicBool::new(true);
    let link = WindowsLink {
        file: File::open(std::env::current_exe().unwrap()).unwrap(),
        shutdown: Some(&STOPPING),
        key: 1,
    };
    for code in [OPEN, SEND, RECEIVE, POLL] {
        let error = link.request(code, &[], &mut []).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }
}
