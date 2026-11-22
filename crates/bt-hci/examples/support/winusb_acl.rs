use std::io;
use std::ptr::null;
use std::time::{Duration, Instant};

use bt_avdtp::{Source, a2dp::ldac_stereo};
use bt_hci::acl::{AclCredits, AclLink, UsbAclPackets, fragment};
use bt_hci::{BufferSize, UsbEvents};
use bt_l2cap::{AVDTP_PSM, Channel, Frame};
use windows_sys::Win32::Devices::Usb::{UsbdPipeTypeBulk, WinUsb_ReadPipe, WinUsb_WritePipe};
use windows_sys::Win32::Foundation::ERROR_SEM_TIMEOUT;

use super::{EventPipe, Interface, TIMEOUT_MS, check};

const POLL_MS: u32 = 100;

pub(super) fn discover(
    usb: &Interface,
    interrupt: &EventPipe,
    events: &mut UsbEvents,
    handle: u16,
    limits: BufferSize,
) -> Result<(), String> {
    usb.set_timeout(interrupt.id, POLL_MS)?;
    let result = Session::new(usb, interrupt, events, handle, limits).and_then(|mut session| {
        let mut channel =
            Channel::new(AVDTP_PSM, 0x40, 672, 1).map_err(description("Create L2CAP channel"))?;
        session.send(
            &channel
                .connect()
                .map_err(description("Open L2CAP signal channel"))?,
        )?;
        println!("Sent L2CAP Connection Request for the AVDTP service.");
        let deadline = Instant::now() + Duration::from_secs(10);
        while !channel.is_open() {
            let packet = session.receive(deadline)?;
            let frame = Frame::parse(&packet).map_err(description("Parse L2CAP frame"))?;
            if frame.cid == 1 {
                println!("Received L2CAP signalling ({} bytes).", frame.payload.len());
                session.signalling(&mut channel, &packet)?;
            }
        }
        println!(
            "L2CAP AVDTP signalling channel opened (remote MTU {}).",
            channel.remote_mtu().unwrap_or_default()
        );

        let mut source = Source::new(1).map_err(description("Initialize AVDTP source"))?;
        let request = source
            .discover()
            .map_err(description("Build AVDTP Discover"))?;
        let response = session.exchange(&mut channel, &request)?;
        let sinks = source
            .discovered(&response)
            .map_err(description("Parse AVDTP Discover reply"))?;
        println!(
            "AVDTP discovered {} free audio sink endpoint(s).",
            sinks.len()
        );
        for sink in sinks {
            let request = source
                .get_capabilities(sink)
                .map_err(description("Build AVDTP Get Capabilities"))?;
            let response = session.exchange(&mut channel, &request)?;
            let caps = source
                .capabilities(&response)
                .map_err(description("Parse AVDTP capabilities"))?;
            let ldac_rates: Vec<_> = [44_100, 48_000, 88_200, 96_000]
                .into_iter()
                .filter(|rate| ldac_stereo(&caps, *rate).is_ok())
                .collect();
            if !ldac_rates.is_empty() {
                println!("Audio sink {sink} advertises LDAC stereo at {ldac_rates:?} Hz.");
            }
        }
        // Disconnecting the ACL link closes all its L2CAP channels.
        Ok(())
    });
    let restore_timeout = usb.set_timeout(interrupt.id, TIMEOUT_MS);
    result.and(restore_timeout)
}

fn description<E: std::fmt::Debug>(operation: &str) -> impl Fn(E) -> String + '_ {
    move |error| format!("{operation}: {error:?}")
}

struct Session<'a> {
    usb: &'a Interface,
    interrupt: &'a EventPipe,
    events: &'a mut UsbEvents,
    handle: u16,
    mtu: u16,
    bulk_in: u8,
    bulk_out: u8,
    bulk_buffer: Vec<u8>,
    interrupt_buffer: Vec<u8>,
    acl_usb: UsbAclPackets,
    acl: AclLink,
    credits: AclCredits,
}

impl<'a> Session<'a> {
    fn new(
        usb: &'a Interface,
        interrupt: &'a EventPipe,
        events: &'a mut UsbEvents,
        handle: u16,
        limits: BufferSize,
    ) -> Result<Self, String> {
        let pipes = usb.pipes()?;
        let bulk_in = pipes
            .iter()
            .find(|pipe| pipe.PipeType == UsbdPipeTypeBulk && pipe.PipeId & 0x80 != 0)
            .ok_or("Missing HCI ACL bulk IN endpoint")?;
        let bulk_out = pipes
            .iter()
            .find(|pipe| pipe.PipeType == UsbdPipeTypeBulk && pipe.PipeId & 0x80 == 0)
            .ok_or("Missing HCI ACL bulk OUT endpoint")?;
        if bulk_in.MaximumPacketSize < 4 || bulk_out.MaximumPacketSize < 4 {
            return Err("Invalid HCI ACL USB bulk packet size.".into());
        }
        usb.set_timeout(bulk_in.PipeId, POLL_MS)?;
        usb.set_timeout(bulk_out.PipeId, TIMEOUT_MS)?;
        Ok(Self {
            usb,
            interrupt,
            events,
            handle,
            mtu: limits.acl_data_len,
            bulk_in: bulk_in.PipeId,
            bulk_out: bulk_out.PipeId,
            bulk_buffer: vec![0; usize::from(bulk_in.MaximumPacketSize)],
            interrupt_buffer: vec![0; usize::from(interrupt.packet_size)],
            acl_usb: UsbAclPackets::new(),
            acl: AclLink::new(handle).map_err(description("Initialize ACL link"))?,
            credits: AclCredits::new(handle, limits.acl_packets)
                .map_err(description("Initialize ACL flow control"))?,
        })
    }

    fn check_events(&mut self) -> Result<(), String> {
        if let Some(event) =
            self.usb
                .read_event(self.interrupt, self.events, &mut self.interrupt_buffer)?
        {
            match event.first() {
                Some(5) => {
                    return Err(
                        "The controller reported that the Classic link disconnected.".into(),
                    );
                }
                Some(0x10) => {
                    return Err(format!(
                        "Controller reported an HCI Hardware Error: {:02x?}",
                        event.get(2..).unwrap_or_default()
                    ));
                }
                Some(0x16 | 0x17 | 0x31 | 0x33) => {
                    return Err(
                        "The peer requested Bluetooth authentication before AVDTP discovery."
                            .into(),
                    );
                }
                _ => self
                    .credits
                    .on_event(&event)
                    .map_err(description("Update ACL flow control"))?,
            }
        }
        Ok(())
    }

    fn send(&mut self, frame: &[u8]) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        for mut packet in
            fragment(self.handle, frame, self.mtu).map_err(description("Fragment ACL packet"))?
        {
            while self.credits.available() == 0 {
                if Instant::now() >= deadline {
                    return Err("Timed out waiting for a controller ACL transmit credit.".into());
                }
                self.check_events()?;
            }
            let mut written = 0;
            // The packet buffer stays live through the synchronous bulk transfer.
            check(
                unsafe {
                    WinUsb_WritePipe(
                        self.usb.handle,
                        self.bulk_out,
                        packet.as_mut_ptr(),
                        packet.len() as u32,
                        &mut written,
                        null(),
                    )
                },
                "Write HCI ACL data",
            )?;
            if written as usize != packet.len() {
                return Err("Short HCI ACL bulk write.".into());
            }
            self.credits
                .sent()
                .map_err(description("Spend ACL transmit credit"))?;
        }
        Ok(())
    }

    fn receive(&mut self, deadline: Instant) -> Result<Vec<u8>, String> {
        while Instant::now() < deadline {
            self.check_events()?;
            let mut received = 0;
            // Read at most one bulk USB packet to avoid waiting for a short transfer terminator.
            let success = unsafe {
                WinUsb_ReadPipe(
                    self.usb.handle,
                    self.bulk_in,
                    self.bulk_buffer.as_mut_ptr(),
                    self.bulk_buffer.len() as u32,
                    &mut received,
                    null(),
                )
            };
            if success == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() == Some(ERROR_SEM_TIMEOUT as i32) {
                    continue;
                }
                return Err(format!("Read HCI ACL data: {error}"));
            }
            let chunk = self
                .bulk_buffer
                .get(..received as usize)
                .ok_or("WinUSB returned too many ACL bytes")?;
            let Some(packet) = self
                .acl_usb
                .receive(chunk)
                .map_err(description("Assemble USB ACL packet"))?
            else {
                continue;
            };
            if let Some(frame) = self
                .acl
                .receive(&packet)
                .map_err(description("Reassemble L2CAP frame"))?
            {
                return Ok(frame);
            }
        }
        Err("Timed out waiting for L2CAP data.".into())
    }

    fn signalling(&mut self, channel: &mut Channel, packet: &[u8]) -> Result<(), String> {
        for reply in channel
            .on_signalling(packet)
            .map_err(description("Process L2CAP signalling"))?
        {
            self.send(&reply)?;
        }
        Ok(())
    }

    fn exchange(&mut self, channel: &mut Channel, request: &[u8]) -> Result<Vec<u8>, String> {
        self.send(
            &channel
                .send(request)
                .map_err(description("Build AVDTP L2CAP frame"))?,
        )?;
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let packet = self.receive(deadline)?;
            let frame = Frame::parse(&packet).map_err(description("Parse L2CAP frame"))?;
            if frame.cid == 1 {
                self.signalling(channel, &packet)?;
            } else {
                let reply = channel
                    .receive(&packet)
                    .map_err(description("Read AVDTP signalling"))?;
                let matching = matches!(reply, [header, signal, ..]
                    if header & 3 != 0 && header >> 4 == request[0] >> 4 && *signal == request[1]);
                if matching {
                    return Ok(reply.to_vec());
                }
            }
        }
    }
}
