//! General BR/EDR inquiry and standard, RSSI and extended results.

use crate::EventError;

const GENERAL_INQUIRY_LAP: [u8; 3] = [0x33, 0x8b, 0x9e];
const INQUIRY_OPCODE: [u8; 2] = [0x01, 0x04];
const REMOTE_NAME_OPCODE: [u8; 2] = [0x19, 0x04];

pub struct Inquiry(u8);

impl Inquiry {
    pub fn new(intervals: u8) -> Result<Self, EventError> {
        if !(1..=0x30).contains(&intervals) {
            return Err(EventError::Length);
        }
        Ok(Self(intervals))
    }

    pub fn duration_ms(&self) -> u64 {
        u64::from(self.0) * 1280
    }

    pub fn packet(&self) -> [u8; 8] {
        let [low, high] = INQUIRY_OPCODE;
        let [lap_low, lap_mid, lap_high] = GENERAL_INQUIRY_LAP;
        [low, high, 5, lap_low, lap_mid, lap_high, self.0, 0]
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum InquiryEvent {
    Started,
    Results(Vec<[u8; 6]>),
    Extended {
        address: [u8; 6],
        name: Option<String>,
    },
    Complete,
    Other,
}

pub fn parse_inquiry_event(packet: &[u8]) -> Result<InquiryEvent, EventError> {
    let [event, length, payload @ ..] = packet else {
        return Err(EventError::Length);
    };
    if usize::from(*length) != payload.len() {
        return Err(EventError::Length);
    }
    match (event, payload) {
        (0x0f, [status, _, low, high]) if [*low, *high] == INQUIRY_OPCODE => {
            status_result(*status, InquiryEvent::Started)
        }
        (0x01, [status]) => status_result(*status, InquiryEvent::Complete),
        (0x02 | 0x22, [count, records @ ..]) => {
            let count = usize::from(*count);
            if records.len() != count * 14 {
                return Err(EventError::Length);
            }
            let mut addresses = Vec::with_capacity(count);
            for address in records[..count * 6].chunks_exact(6) {
                addresses.push(address.try_into().map_err(|_| EventError::Length)?);
            }
            Ok(InquiryEvent::Results(addresses))
        }
        (0x2f, [1, a, b, c, d, e, f, _, _, _, _, _, _, _, _, data @ ..]) if data.len() == 240 => {
            Ok(InquiryEvent::Extended {
                address: [*a, *b, *c, *d, *e, *f],
                name: eir_name(data)?,
            })
        }
        (0x01 | 0x02 | 0x22 | 0x2f, _) => Err(EventError::Length),
        _ => Ok(InquiryEvent::Other),
    }
}

fn eir_name(mut data: &[u8]) -> Result<Option<String>, EventError> {
    let mut name = None;
    while let Some((&length, tail)) = data.split_first() {
        if length == 0 {
            break;
        }
        let (field, remaining) = tail
            .split_at_checked(usize::from(length))
            .ok_or(EventError::Length)?;
        let [kind, value @ ..] = field else {
            return Err(EventError::Length);
        };
        if *kind == 9 || (*kind == 8 && name.is_none()) {
            name = std::str::from_utf8(value).ok().map(str::to_owned);
        }
        data = remaining;
    }
    Ok(name)
}

fn status_result(status: u8, event: InquiryEvent) -> Result<InquiryEvent, EventError> {
    if status != 0 {
        return Err(EventError::Status(status));
    }
    Ok(event)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Address(pub(crate) [u8; 6]);

impl Address {
    pub const fn from_hci_bytes(address: [u8; 6]) -> Self {
        Self(address)
    }

    pub fn to_hex(self) -> String {
        self.0
            .iter()
            .rev()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Reads a Windows-style, most-significant-byte-first Bluetooth address.
    pub fn from_hex(address: &str) -> Option<Self> {
        let mut hci_address = [0; 6];
        if address.len() != 12 || !address.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        for (index, byte) in hci_address.iter_mut().rev().enumerate() {
            let offset = index * 2;
            *byte = u8::from_str_radix(address.get(offset..offset + 2)?, 16).ok()?;
        }
        Some(Self(hci_address))
    }
}

pub struct RemoteNameRequest(Address);

impl RemoteNameRequest {
    pub fn new(address: Address) -> Self {
        Self(address)
    }

    pub fn from_hex(address: &str) -> Option<Self> {
        Address::from_hex(address).map(Self)
    }

    pub fn packet(&self) -> [u8; 13] {
        let [low, high] = REMOTE_NAME_OPCODE;
        let Address([a, b, c, d, e, f]) = self.0;
        // R1 and an invalid clock offset when there is no fresh inquiry result.
        [low, high, 10, a, b, c, d, e, f, 1, 0, 0, 0]
    }

    pub fn response(&self, event: &[u8]) -> Result<Option<String>, EventError> {
        match event {
            [0x0f, 4, status, _, low, high] if [*low, *high] == REMOTE_NAME_OPCODE => {
                name_status(*status)?;
                Ok(None)
            }
            [0x07, 0xff, status, a, b, c, d, e, f, name @ ..] if name.len() == 248 => {
                if Address([*a, *b, *c, *d, *e, *f]) != self.0 {
                    return Ok(None);
                }
                name_status(*status)?;
                let end = name
                    .iter()
                    .position(|byte| *byte == 0)
                    .unwrap_or(name.len());
                Ok(Some(String::from_utf8_lossy(&name[..end]).into_owned()))
            }
            [0x07, ..] => Err(EventError::Length),
            _ => Ok(None),
        }
    }
}

fn name_status(status: u8) -> Result<(), EventError> {
    if status != 0 {
        return Err(EventError::Status(status));
    }
    Ok(())
}
