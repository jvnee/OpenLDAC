use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, IsTerminal, Write};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use bt_hci::inquiry::{Address, Inquiry, InquiryEvent, RemoteNameRequest, parse_inquiry_event};
use bt_hci::link::{CreateConnection, Disconnect};
use bt_hci::pairing::{Action, LinkKey, Pairing, setup_commands};
use bt_hci::{
    BufferSize, Command, EventError, UsbEvent, UsbEvents, UsbIdentity, parse_command_complete,
};
use windows_sys::Win32::Devices::Usb::{
    PIPE_TRANSFER_TIMEOUT, USB_DEVICE_DESCRIPTOR_TYPE, USB_INTERFACE_DESCRIPTOR,
    UsbdPipeTypeInterrupt, WINUSB_INTERFACE_HANDLE, WINUSB_PIPE_INFORMATION, WINUSB_SETUP_PACKET,
    WinUsb_ControlTransfer, WinUsb_Free, WinUsb_GetDescriptor, WinUsb_Initialize,
    WinUsb_QueryInterfaceSettings, WinUsb_QueryPipe, WinUsb_ReadPipe, WinUsb_SetPipePolicy,
};
use windows_sys::Win32::Foundation::ERROR_SEM_TIMEOUT;
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OVERLAPPED;

const TIMEOUT_MS: u32 = 2000;

#[path = "winusb_acl.rs"]
mod acl_transport;
#[path = "bond_store.rs"]
mod bond_store;

use bond_store::BondStore;

struct Interface {
    handle: WINUSB_INTERFACE_HANDLE,
    _device: File,
}

impl Drop for Interface {
    fn drop(&mut self) {
        // The owned device file remains live through WinUsb_Free.
        unsafe { WinUsb_Free(self.handle) };
    }
}

fn check(success: i32, operation: &str) -> Result<(), String> {
    if success == 0 {
        return Err(format!("{operation}: {}", io::Error::last_os_error()));
    }
    Ok(())
}

impl Interface {
    fn open(path: &OsStr) -> Result<Self, String> {
        let device = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OVERLAPPED)
            .open(path)
            .map_err(|error| format!("Open device interface: {error}"))?;
        let mut handle = null_mut();
        // The file was opened for WinUSB overlapped I/O. `handle` is writable.
        check(
            unsafe { WinUsb_Initialize(device.as_raw_handle(), &mut handle) },
            "WinUsb_Initialize",
        )?;
        Ok(Self {
            handle,
            _device: device,
        })
    }

    fn identity(&self) -> Result<(UsbIdentity, u16), String> {
        let mut descriptor = [0_u8; 18];
        let mut received = 0;
        // The buffer is sized for a USB device descriptor.
        check(
            unsafe {
                WinUsb_GetDescriptor(
                    self.handle,
                    USB_DEVICE_DESCRIPTOR_TYPE as u8,
                    0,
                    0,
                    descriptor.as_mut_ptr(),
                    18,
                    &mut received,
                )
            },
            "Read USB device descriptor",
        )?;
        if received != 18
            || descriptor[0] != 18
            || descriptor[1] != USB_DEVICE_DESCRIPTOR_TYPE as u8
        {
            return Err("Invalid USB device descriptor.".into());
        }
        let id = UsbIdentity {
            vendor: u16::from_le_bytes([descriptor[8], descriptor[9]]),
            product: u16::from_le_bytes([descriptor[10], descriptor[11]]),
        };
        Ok((id, u16::from_le_bytes([descriptor[12], descriptor[13]])))
    }

    fn pipes(&self) -> Result<Vec<WINUSB_PIPE_INFORMATION>, String> {
        // The descriptor and pipe structures contain only integer fields.
        let mut descriptor: USB_INTERFACE_DESCRIPTOR = unsafe { std::mem::zeroed() };
        check(
            unsafe { WinUsb_QueryInterfaceSettings(self.handle, 0, &mut descriptor) },
            "WinUsb_QueryInterfaceSettings",
        )?;
        if [
            descriptor.bInterfaceClass,
            descriptor.bInterfaceSubClass,
            descriptor.bInterfaceProtocol,
        ] != [0xe0, 0x01, 0x01]
        {
            return Err(
                "The first interface does not identify as Bluetooth HCI (E0/01/01).".into(),
            );
        }
        let mut pipes = Vec::new();
        for index in 0..descriptor.bNumEndpoints {
            let mut pipe: WINUSB_PIPE_INFORMATION = unsafe { std::mem::zeroed() };
            check(
                unsafe { WinUsb_QueryPipe(self.handle, 0, index, &mut pipe) },
                "WinUsb_QueryPipe",
            )?;
            pipes.push(pipe);
        }
        Ok(pipes)
    }

    fn event_pipe(&self) -> Result<EventPipe, String> {
        let pipe = self
            .pipes()?
            .into_iter()
            .find(|pipe| pipe.PipeType == UsbdPipeTypeInterrupt && pipe.PipeId & 0x80 != 0)
            .ok_or("Bluetooth HCI interrupt IN endpoint was not found.")?;
        if pipe.MaximumPacketSize < 2 {
            return Err("Bluetooth HCI event pipe packet size is too small.".into());
        }
        self.set_timeout(pipe.PipeId, TIMEOUT_MS)?;
        Ok(EventPipe {
            id: pipe.PipeId,
            packet_size: pipe.MaximumPacketSize,
        })
    }

    fn set_timeout(&self, id: u8, milliseconds: u32) -> Result<(), String> {
        let timeout = std::ptr::from_ref(&milliseconds).cast();
        // PIPE_TRANSFER_TIMEOUT takes a pointer to a four-byte number of milliseconds.
        check(
            unsafe { WinUsb_SetPipePolicy(self.handle, id, PIPE_TRANSFER_TIMEOUT, 4, timeout) },
            "Set WinUSB pipe timeout",
        )
    }

    fn send_command(&self, packet: &mut [u8]) -> Result<(), String> {
        let length = packet.len() as u16;
        let setup = WINUSB_SETUP_PACKET {
            RequestType: 0x20,
            Request: 0,
            Value: 0,
            Index: 0,
            Length: length,
        };
        let mut written = 0;
        // The transfer is synchronous and the packet is live for the call.
        check(
            unsafe {
                WinUsb_ControlTransfer(
                    self.handle,
                    setup,
                    packet.as_mut_ptr(),
                    u32::from(length),
                    &mut written,
                    null(),
                )
            },
            "Send HCI command",
        )?;
        if written != u32::from(length) {
            return Err(format!(
                "Short USB HCI command transfer: {written} of {length} bytes"
            ));
        }
        Ok(())
    }

    fn read_event(
        &self,
        pipe: &EventPipe,
        events: &mut UsbEvents,
        chunk: &mut [u8],
    ) -> Result<Option<Vec<u8>>, String> {
        let mut received = 0;
        // The event buffer has capacity for the advertised read length.
        let success = unsafe {
            WinUsb_ReadPipe(
                self.handle,
                pipe.id,
                chunk.as_mut_ptr(),
                chunk.len() as u32,
                &mut received,
                null(),
            )
        };
        if success == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_SEM_TIMEOUT as i32) {
                return Ok(None);
            }
            return Err(format!("Read HCI event: {error}"));
        }
        let bytes = chunk
            .get(..received as usize)
            .ok_or("WinUSB reported more event bytes than requested")?;
        match events.receive(bytes) {
            Ok(UsbEvent::Incomplete) => Ok(None),
            Ok(UsbEvent::Padding) => {
                println!("Ignored separate Barrot padding byte.");
                Ok(None)
            }
            Ok(UsbEvent::Complete { bytes, padded }) => {
                if padded {
                    println!("Ignored inline Barrot padding byte.");
                }
                Ok(Some(bytes))
            }
            Err(error) => Err(format!("Invalid HCI event: {error:?}")),
        }
    }

    fn command(
        &self,
        pipe: &EventPipe,
        command: Command,
        events: &mut UsbEvents,
    ) -> Result<Vec<u8>, String> {
        let mut packet = command.packet();
        self.send_command(&mut packet)?;
        println!("Sent {command:?}: {packet:02x?}");
        let deadline = Instant::now() + Duration::from_millis(u64::from(TIMEOUT_MS));
        let mut chunk = vec![0_u8; usize::from(pipe.packet_size)];
        while Instant::now() < deadline {
            let Some(event) = self.read_event(pipe, events, &mut chunk)? else {
                continue;
            };
            match parse_command_complete(&event) {
                Ok(reply) if reply.opcode() == command.opcode() => {
                    println!("Received: {event:02x?}");
                    return Ok(event);
                }
                Ok(_) | Err(EventError::EventCode(_)) => (),
                Err(error) => return Err(format!("Invalid HCI event for {command:?}: {error:?}")),
            }
        }
        Err(format!("No HCI Command Complete for {command:?}"))
    }

    fn inquire(&self, pipe: &EventPipe, events: &mut UsbEvents) -> Result<(), String> {
        let mode = self.command(pipe, Command::WriteExtendedInquiryMode, events)?;
        match parse_command_complete(&mode).and_then(|reply| reply.inquiry_mode_written()) {
            Ok(()) => (),
            Err(EventError::Status(1 | 0x11 | 0x12)) => {
                println!("Controller declined extended inquiry mode; scanning without names.")
            }
            Err(error) => return Err(format!("Set extended inquiry mode: {error:?}")),
        }
        let inquiry = Inquiry::new(8).map_err(|error| format!("Prepare inquiry: {error:?}"))?;
        self.send_command(&mut inquiry.packet())?;
        let deadline = Instant::now() + Duration::from_millis(inquiry.duration_ms() + 3000);
        let mut chunk = vec![0_u8; usize::from(pipe.packet_size)];
        let mut devices = HashSet::new();
        let mut started = false;
        let mut xm5_seen = false;
        while Instant::now() < deadline {
            let Some(event) = self.read_event(pipe, events, &mut chunk)? else {
                continue;
            };
            match parse_inquiry_event(&event).map_err(|error| format!("Inquiry: {error:?}"))? {
                InquiryEvent::Started => {
                    started = true;
                    println!("Classic Bluetooth inquiry accepted by controller.");
                }
                InquiryEvent::Results(addresses) => devices.extend(addresses),
                InquiryEvent::Extended { address, name } => {
                    devices.insert(address);
                    xm5_seen |= name
                        .as_deref()
                        .is_some_and(|name| name.eq_ignore_ascii_case("WH-1000XM5"));
                }
                InquiryEvent::Complete if started => {
                    println!(
                        "Classic Bluetooth inquiry completed. Distinct responses: {}.",
                        devices.len()
                    );
                    if xm5_seen {
                        println!("Sony WH-1000XM5 identified in Classic Bluetooth discovery.");
                    }
                    return Ok(());
                }
                InquiryEvent::Other | InquiryEvent::Complete => (),
            }
        }
        Err("Timed out waiting for HCI Inquiry Complete.".into())
    }

    fn read_remote_name(
        &self,
        pipe: &EventPipe,
        events: &mut UsbEvents,
        request: RemoteNameRequest,
    ) -> Result<(), String> {
        self.send_command(&mut request.packet())?;
        let name = self.wait_for_event(pipe, events, "Remote name request", |event| {
            request.response(event)
        })?;
        println!("Classic Bluetooth device: {name:?}");
        Ok(())
    }

    fn probe_acl(
        &self,
        pipe: &EventPipe,
        events: &mut UsbEvents,
        address: Address,
        operation: LinkOperation,
    ) -> Result<(), String> {
        if matches!(
            &operation,
            LinkOperation::Pair(_, _) | LinkOperation::Discover(_, Some(_))
        ) {
            for mut packet in setup_commands() {
                self.private_command(
                    pipe,
                    events,
                    &mut packet,
                    "Enable Classic Bluetooth pairing",
                )?;
            }
            println!("Controller accepted the Classic pairing event mask and SSP mode.");
        }
        let open = CreateConnection(address);
        self.send_command(&mut open.packet())?;
        let handle = match self.wait_for_event(pipe, events, "Create BR/EDR ACL link", |event| {
            open.response(event)
        }) {
            Ok(handle) => handle,
            Err(error) => {
                self.reset_after_link_failure(pipe, events);
                return Err(error);
            }
        };
        println!("Classic Bluetooth ACL link opened.");
        let protocol_result = (|| match operation {
            LinkOperation::Check => Ok(()),
            LinkOperation::Discover(limits, key) => {
                if let Some(key) = key {
                    self.authenticate(pipe, events, address, handle, Some(key))?;
                    println!(
                        "Authenticated and encrypted the Classic link using the OpenLDAC bond."
                    );
                }
                acl_transport::discover(self, pipe, events, handle, limits)
            }
            LinkOperation::Pair(store, limits) => {
                let key = self
                    .authenticate(pipe, events, address, handle, None)?
                    .ok_or("No new Bluetooth link key was reported")?;
                store.save(&key)?;
                println!("Paired and saved the OpenLDAC bond using Windows DPAPI.");
                acl_transport::discover(self, pipe, events, handle, limits)
            }
        })();
        let cleanup = (|| {
            let close = Disconnect(handle);
            self.send_command(&mut close.packet())?;
            self.wait_for_event(pipe, events, "Disconnect BR/EDR ACL link", |event| {
                close.response(event).map(|closed| closed.then_some(()))
            })?;
            println!("Classic Bluetooth ACL link closed.");
            Ok::<_, String>(())
        })();
        if let Err(error) = &cleanup {
            eprintln!("Could not close the Classic link: {error}");
            self.reset_after_link_failure(pipe, events);
        }
        protocol_result.and(cleanup)
    }

    fn reset_after_link_failure(&self, pipe: &EventPipe, events: &mut UsbEvents) {
        if let Err(error) = self.command(pipe, Command::Reset, events) {
            eprintln!("Could not reset the controller after the link probe: {error}");
        }
    }

    fn bond_store(
        &self,
        pipe: &EventPipe,
        events: &mut UsbEvents,
        peer: Address,
    ) -> Result<BondStore, String> {
        let response = self.private_command(
            pipe,
            events,
            &mut [9, 0x10, 0],
            "Read local Bluetooth address",
        )?;
        let [0x0e, 10, _, 9, 0x10, 0, addr @ ..] = response.as_slice() else {
            return Err("Invalid local Bluetooth address reply.".into());
        };
        let address = Address::from_hci_bytes(
            addr.try_into()
                .map_err(|_| "Invalid local Bluetooth address length")?,
        );
        BondStore::new(address, peer)
    }

    fn private_command(
        &self,
        pipe: &EventPipe,
        events: &mut UsbEvents,
        packet: &mut [u8],
        operation: &str,
    ) -> Result<Vec<u8>, String> {
        let opcode = u16::from_le_bytes([packet[0], packet[1]]);
        self.send_command(packet)?;
        self.wait_for_event(pipe, events, operation, |event| {
            if let [0x0e, _, _, low, high, status, ..] = event {
                if u16::from_le_bytes([*low, *high]) == opcode {
                    if *status != 0 {
                        return Err(EventError::Status(*status));
                    }
                    return Ok(Some(event.to_vec()));
                }
            }
            Ok(None)
        })
    }

    fn authenticate(
        &self,
        pipe: &EventPipe,
        events: &mut UsbEvents,
        address: Address,
        handle: u16,
        key: Option<LinkKey>,
    ) -> Result<Option<LinkKey>, String> {
        let failure = |error| format!("Classic Bluetooth pairing: {error:?}");
        let mut pairing = Pairing::new(address, handle, key).map_err(failure)?;
        self.send_command(&mut pairing.start().map_err(failure)?)?;
        println!("Sent HCI Authentication Requested.");
        let deadline = Instant::now() + Duration::from_secs(55);
        let mut chunk = vec![0_u8; usize::from(pipe.packet_size)];
        while Instant::now() < deadline {
            let Some(event) = self
                .read_event(pipe, events, &mut chunk)
                .map_err(|error| format!("Waiting for authentication events: {error}"))?
            else {
                continue;
            };
            println!(
                "Authentication HCI event 0x{:02x} ({} parameter bytes).",
                event[0],
                event.len() - 2
            );
            match pairing.receive(&event).map_err(failure)? {
                Action::Send(mut command) => {
                    let opcode = u16::from_le_bytes([command[0], command[1]]);
                    let sent = self.send_command(&mut command);
                    command.fill(0);
                    sent?;
                    println!("Sent authentication HCI command 0x{opcode:04x}.");
                }
                Action::Confirm => {
                    self.send_command(&mut pairing.confirm(true).map_err(failure)?)?
                }
                Action::Ready => return Ok(pairing.take_new_bond()),
                Action::Ignore => (),
            }
        }
        Err("Timed out waiting for Classic Bluetooth authentication and encryption.".into())
    }

    fn wait_for_event<T>(
        &self,
        pipe: &EventPipe,
        events: &mut UsbEvents,
        operation: &str,
        decode: impl Fn(&[u8]) -> Result<Option<T>, EventError>,
    ) -> Result<T, String> {
        let deadline = Instant::now() + Duration::from_secs(12);
        let mut chunk = vec![0_u8; usize::from(pipe.packet_size)];
        while Instant::now() < deadline {
            let Some(event) = self.read_event(pipe, events, &mut chunk)? else {
                continue;
            };
            if let Some(value) =
                decode(&event).map_err(|error| format!("{operation}: {error:?}"))?
            {
                return Ok(value);
            }
        }
        Err(format!(
            "{operation}: timed out waiting for controller response"
        ))
    }
}

struct EventPipe {
    id: u8,
    packet_size: u16,
}

pub enum HeadsetCheck {
    None,
    Inquiry,
    Name(RemoteNameRequest),
    Link(Address),
    Avdtp(Address),
    Pair(Address, bool),
}

enum LinkOperation {
    Check,
    Discover(BufferSize, Option<LinkKey>),
    Pair(BondStore, BufferSize),
}

fn confirm_new_pairing() -> Result<(), String> {
    let input = io::stdin();
    if !input.is_terminal() {
        return Err("Run --pair from an interactive terminal to confirm the new bond.".into());
    }
    println!(
        "Pairing can replace the headset's saved bond for this adapter. Windows may need to pair again afterward."
    );
    print!("Type yes to pair this headset with OpenLDAC: ");
    io::stdout().flush().map_err(|error| error.to_string())?;
    let mut answer = String::new();
    input
        .read_line(&mut answer)
        .map_err(|error| error.to_string())?;
    if answer.trim() != "yes" {
        return Err("Pairing canceled.".into());
    }
    Ok(())
}

pub fn probe(path: &OsStr, check: HeadsetCheck) -> Result<(), String> {
    let usb = Interface::open(path)?;
    let (identity, revision) = usb.identity()?;
    println!(
        "USB {:04X}:{:04X}, revision {revision:04X}",
        identity.vendor, identity.product
    );
    if identity.is_barrot() {
        println!("Barrot controller detected. Using ROM initialization and Barrot event framing.");
    }
    let pipe = usb.event_pipe()?;
    let mut events = UsbEvents::new(identity, pipe.packet_size);
    let mut extended_supported = false;
    let mut acl_limits = None;
    for command in [
        Command::Reset,
        Command::ReadLocalVersion,
        Command::ReadLocalSupportedFeatures,
        Command::ReadLocalExtendedFeatures(0),
        Command::ReadBufferSize,
    ] {
        if matches!(command, Command::ReadLocalExtendedFeatures(_)) && !extended_supported {
            continue;
        }
        let bytes = usb.command(&pipe, command, &mut events)?;
        let show_error = |error| format!("{command:?}: {error:?}");
        let reply = parse_command_complete(&bytes).map_err(show_error)?;
        match command {
            Command::Reset => reply.reset().map_err(show_error)?,
            Command::ReadLocalVersion => {
                println!("Version: {:x?}", reply.local_version().map_err(show_error)?)
            }
            Command::ReadLocalSupportedFeatures => {
                let features = reply.local_features().map_err(show_error)?;
                extended_supported = features[7] & 0x80 != 0;
                println!("Features: {features:02x?}");
            }
            Command::ReadLocalExtendedFeatures(_) => println!(
                "Extended features: {:02x?}",
                reply.local_extended_features().map_err(show_error)?
            ),
            Command::ReadBufferSize => {
                let limits = reply.buffer_size().map_err(show_error)?;
                println!("ACL buffer: {limits:?}");
                acl_limits = Some(limits);
            }
            Command::WriteExtendedInquiryMode => {
                unreachable!("Inquiry mode is set only for a scan")
            }
        }
    }
    match check {
        HeadsetCheck::Inquiry => usb.inquire(&pipe, &mut events),
        HeadsetCheck::Name(request) => usb.read_remote_name(&pipe, &mut events, request),
        HeadsetCheck::Link(address) => {
            usb.probe_acl(&pipe, &mut events, address, LinkOperation::Check)
        }
        HeadsetCheck::Avdtp(address) => {
            let limits = acl_limits.ok_or("Controller ACL buffer limits unavailable.")?;
            let key = usb.bond_store(&pipe, &mut events, address)?.load()?;
            usb.probe_acl(
                &pipe,
                &mut events,
                address,
                LinkOperation::Discover(limits, key),
            )
        }
        HeadsetCheck::Pair(address, approved) => {
            let limits = acl_limits.ok_or("Controller ACL buffer limits unavailable.")?;
            let store = usb.bond_store(&pipe, &mut events, address)?;
            if store.load()?.is_some() {
                return Err("Already paired with OpenLDAC. Use --avdtp to authenticate with the saved bond.".into());
            }
            if !approved {
                confirm_new_pairing()?;
            }
            store.prepare()?;
            usb.probe_acl(
                &pipe,
                &mut events,
                address,
                LinkOperation::Pair(store, limits),
            )
        }
        HeadsetCheck::None => Ok(()),
    }
}
