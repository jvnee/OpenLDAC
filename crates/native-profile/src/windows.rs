use std::{
    ffi::OsString,
    fs::{File, OpenOptions},
    io,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::PathBuf,
    ptr::{null, null_mut},
};

use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
            CM_Get_Device_Interface_ListW, CR_BUFFER_SMALL, CR_SUCCESS,
        },
        System::IO::DeviceIoControl,
    },
    core::GUID,
};

use crate::{Channel, ChannelMtu, L2capLink, MAX_L2CAP_MTU, validate_mtu};

const INTERFACE: GUID = GUID::from_u128(0x20ed7d8d_b7fe_443b_9ccd_8e7572febb87);
const ABI: u32 = 1;
const OPEN: u32 = 0x22e004;
const SEND: u32 = 0x22e008;
const RECEIVE: u32 = 0x22e00c;
const CLOSE: u32 = 0x22e010;
const POLL: u32 = 0x22e014;

pub struct WindowsLink(File);

impl WindowsLink {
    pub fn connect() -> io::Result<Self> {
        let paths = interfaces()?;
        let [path] = paths.as_slice() else {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "connect exactly one headset with the OpenLDAC native test profile bound",
            ));
        };
        OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .open(path)
            .map(Self)
    }

    fn request(&self, code: u32, input: &[u8], output: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;
        // The file is synchronous, and both buffers stay live until the request returns.
        let ok = unsafe {
            DeviceIoControl(
                self.0.as_raw_handle().cast(),
                code,
                input.as_ptr().cast(),
                input.len() as u32,
                output.as_mut_ptr().cast(),
                output.len() as u32,
                &mut written,
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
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
        if self.request(OPEN, &header(channel), &mut response)? != response.len()
            || response[..4] != ABI.to_le_bytes()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "incompatible OpenLDAC profile driver",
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
        self.request(RECEIVE, &header(channel), packet)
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
