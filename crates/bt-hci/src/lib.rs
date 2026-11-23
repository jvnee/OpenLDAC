#![forbid(unsafe_code)]

//! USB HCI command and Command Complete framing for the controller probe.

pub mod acl;
pub mod adaptive;
pub mod inquiry;
pub mod link;
pub mod pairing;

const COMMAND_COMPLETE: u8 = 0x0e;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Reset,
    ReadLocalVersion,
    ReadLocalSupportedFeatures,
    ReadLocalExtendedFeatures(u8),
    ReadBufferSize,
    WriteExtendedInquiryMode,
}

impl Command {
    pub const fn opcode(self) -> u16 {
        match self {
            Self::Reset => 0x0c03,
            Self::ReadLocalVersion => 0x1001,
            Self::ReadLocalSupportedFeatures => 0x1003,
            Self::ReadLocalExtendedFeatures(_) => 0x1004,
            Self::ReadBufferSize => 0x1005,
            Self::WriteExtendedInquiryMode => 0x0c45,
        }
    }

    pub fn packet(self) -> Vec<u8> {
        let [low, high] = self.opcode().to_le_bytes();
        match self {
            Self::ReadLocalExtendedFeatures(page) => vec![low, high, 1, page],
            Self::WriteExtendedInquiryMode => vec![low, high, 1, 2],
            _ => vec![low, high, 0],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UsbIdentity {
    pub vendor: u16,
    pub product: u16,
}

impl UsbIdentity {
    pub fn is_barrot(self) -> bool {
        self.vendor == 0x33fa && matches!(self.product, 0x0010 | 0x0012)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct ExtendedFeatures {
    pub page: u8,
    pub max_page: u8,
    pub features: [u8; 8],
}

#[derive(Debug, Eq, PartialEq)]
pub struct BufferSize {
    pub acl_data_len: u16,
    pub acl_packets: u16,
}

#[derive(Debug, Eq, PartialEq)]
pub struct LocalVersion {
    pub hci_version: u8,
    pub hci_revision: u16,
    pub lmp_version: u8,
    pub manufacturer: u16,
    pub lmp_subversion: u16,
}

#[derive(Debug, Eq, PartialEq)]
pub enum EventError {
    Length,
    EventCode(u8),
    Opcode(u16),
    Status(u8),
}

#[derive(Debug, Eq, PartialEq)]
pub struct CommandComplete<'a> {
    credits: u8,
    opcode: u16,
    parameters: &'a [u8],
}

pub fn parse_command_complete(packet: &[u8]) -> Result<CommandComplete<'_>, EventError> {
    let [event, length, payload @ ..] = packet else {
        return Err(EventError::Length);
    };
    if usize::from(*length) != payload.len() {
        return Err(EventError::Length);
    }
    if *event != COMMAND_COMPLETE {
        return Err(EventError::EventCode(*event));
    }
    let [credits, low, high, parameters @ ..] = payload else {
        return Err(EventError::Length);
    };

    Ok(CommandComplete {
        credits: *credits,
        opcode: u16::from_le_bytes([*low, *high]),
        parameters,
    })
}

/// Parses a single legacy USB event transfer and reports whether Barrot padding was removed.
pub fn parse_usb_command_complete(
    packet: &[u8],
    device: UsbIdentity,
) -> Result<(CommandComplete<'_>, bool), EventError> {
    // Linux btusb documents one extra byte after successful opcode 0x1004 replies on 33FA:0012.
    // Keep standard HCI parsing strict and apply the same narrow USB workaround to 33FA:0010.
    let extended_opcode = Command::ReadLocalExtendedFeatures(0).opcode().to_le_bytes();
    if device.is_barrot()
        && matches!(packet, [COMMAND_COMPLETE, 14, _, low, high, 0, ..] if [*low, *high] == extended_opcode)
        && packet.len() == 17
    {
        return parse_command_complete(&packet[..16]).map(|event| (event, true));
    }
    parse_command_complete(packet).map(|event| (event, false))
}

#[derive(Debug, Eq, PartialEq)]
pub enum UsbEvent {
    Incomplete,
    Padding,
    Complete { bytes: Vec<u8>, padded: bool },
}

/// Assembles a legacy USB HCI event from reads of at most one interrupt packet.
pub struct UsbEvents {
    device: UsbIdentity,
    packet_size: usize,
    event: Vec<u8>,
    trailing_barrot_byte: bool,
}

impl UsbEvents {
    pub fn new(device: UsbIdentity, packet_size: u16) -> Self {
        Self {
            device,
            packet_size: usize::from(packet_size),
            event: Vec::new(),
            trailing_barrot_byte: false,
        }
    }

    pub fn receive(&mut self, chunk: &[u8]) -> Result<UsbEvent, EventError> {
        if chunk.is_empty() {
            return Ok(UsbEvent::Incomplete);
        }
        if chunk.len() > self.packet_size {
            self.event.clear();
            self.trailing_barrot_byte = false;
            return Err(EventError::Length);
        }
        if std::mem::take(&mut self.trailing_barrot_byte) && chunk.len() == 1 {
            return Ok(UsbEvent::Padding);
        }
        self.event.extend_from_slice(chunk);
        let Some(length) = self.event.get(1).map(|length| 2 + usize::from(*length)) else {
            return Ok(UsbEvent::Incomplete);
        };
        if self.event.len() < length {
            return Ok(UsbEvent::Incomplete);
        }

        let mut bytes = std::mem::take(&mut self.event);
        let padded = match parse_usb_command_complete(&bytes, self.device) {
            Ok((reply, padded)) => {
                self.trailing_barrot_byte = !padded
                    && self.device.is_barrot()
                    && chunk.len() == self.packet_size
                    && reply.local_extended_features().is_ok();
                padded
            }
            Err(EventError::EventCode(_)) => false,
            Err(error) => return Err(error),
        };
        bytes.truncate(length);
        Ok(UsbEvent::Complete { bytes, padded })
    }
}

impl CommandComplete<'_> {
    pub fn command_credits(&self) -> u8 {
        self.credits
    }

    pub fn opcode(&self) -> u16 {
        self.opcode
    }

    pub fn reset(&self) -> Result<(), EventError> {
        self.success_payload::<0>(Command::Reset).map(|_| ())
    }

    pub fn inquiry_mode_written(&self) -> Result<(), EventError> {
        self.success_payload::<0>(Command::WriteExtendedInquiryMode)
            .map(|_| ())
    }

    pub fn local_version(&self) -> Result<LocalVersion, EventError> {
        let [hci, hci_lo, hci_hi, lmp, id_lo, id_hi, lmp_lo, lmp_hi] =
            self.success_payload(Command::ReadLocalVersion)?;
        Ok(LocalVersion {
            hci_version: hci,
            hci_revision: u16::from_le_bytes([hci_lo, hci_hi]),
            lmp_version: lmp,
            manufacturer: u16::from_le_bytes([id_lo, id_hi]),
            lmp_subversion: u16::from_le_bytes([lmp_lo, lmp_hi]),
        })
    }

    pub fn local_features(&self) -> Result<[u8; 8], EventError> {
        self.success_payload(Command::ReadLocalSupportedFeatures)
    }

    pub fn local_extended_features(&self) -> Result<ExtendedFeatures, EventError> {
        let [page, max_page, a, b, c, d, e, f, g, h] =
            self.success_payload(Command::ReadLocalExtendedFeatures(0))?;
        Ok(ExtendedFeatures {
            page,
            max_page,
            features: [a, b, c, d, e, f, g, h],
        })
    }

    pub fn buffer_size(&self) -> Result<BufferSize, EventError> {
        let [length_low, length_high, _, count_low, count_high, _, _] =
            self.success_payload(Command::ReadBufferSize)?;
        Ok(BufferSize {
            acl_data_len: u16::from_le_bytes([length_low, length_high]),
            acl_packets: u16::from_le_bytes([count_low, count_high]),
        })
    }

    fn success_payload<const N: usize>(&self, command: Command) -> Result<[u8; N], EventError> {
        if self.opcode != command.opcode() {
            return Err(EventError::Opcode(self.opcode));
        }
        let [status, payload @ ..] = self.parameters else {
            return Err(EventError::Length);
        };
        if *status != 0 {
            return Err(EventError::Status(*status));
        }
        payload.try_into().map_err(|_| EventError::Length)
    }
}
