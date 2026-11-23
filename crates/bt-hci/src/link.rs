//! BR/EDR ACL link management for the headset connection probe.

use crate::{EventError, inquiry::Address};

pub const MEDIA_PACKET_TYPES: u16 = 0xcc18;

pub struct CreateConnection(pub Address);

impl CreateConnection {
    pub fn packet(&self) -> [u8; 16] {
        // DM1-only for a diagnostic link.
        self.with_packet_types(0x3306)
    }

    pub fn media_packet(&self) -> [u8; 16] {
        // Enable every BR ACL type and leave the inverted EDR exclusion bits clear.
        self.with_packet_types(MEDIA_PACKET_TYPES)
    }

    fn with_packet_types(&self, packet_types: u16) -> [u8; 16] {
        let Address([a, b, c, d, e, f]) = self.0;
        let [low, high] = packet_types.to_le_bytes();
        // Use R1 and no known clock offset.
        [5, 4, 13, a, b, c, d, e, f, low, high, 1, 0, 0, 0, 1]
    }

    pub fn response(&self, event: &[u8]) -> Result<Option<u16>, EventError> {
        match event {
            [0x0f, 4, status, _, 5, 4] => status_result(*status, None),
            [3, 11, status, low, high, a, b, c, d, e, f, 1, _]
                if Address([*a, *b, *c, *d, *e, *f]) == self.0 =>
            {
                status_result(*status, Some(u16::from_le_bytes([*low, *high])))
            }
            [3, _, ..] if event.len() != 13 => Err(EventError::Length),
            _ => Ok(None),
        }
    }
}

pub struct Disconnect(pub u16);

impl Disconnect {
    pub fn packet(&self) -> [u8; 6] {
        let [low, high] = self.0.to_le_bytes();
        [6, 4, 3, low, high, 0x13]
    }

    pub fn response(&self, event: &[u8]) -> Result<bool, EventError> {
        match event {
            [0x0f, 4, status, _, 6, 4] => status_result(*status, false),
            [5, 4, status, low, high, _] if u16::from_le_bytes([*low, *high]) == self.0 => {
                status_result(*status, true)
            }
            [5, _, ..] if event.len() != 6 => Err(EventError::Length),
            _ => Ok(false),
        }
    }
}

pub struct ReadRssi(pub u16);

impl ReadRssi {
    pub fn packet(&self) -> [u8; 5] {
        let [low, high] = self.0.to_le_bytes();
        [5, 0x14, 2, low, high]
    }

    pub fn response(&self, event: &[u8]) -> Option<Result<i8, EventError>> {
        match event {
            [0x0e, 7, _, 5, 0x14, 0, low, high, value]
                if u16::from_le_bytes([*low, *high]) == self.0 =>
            {
                Some(Ok(*value as i8))
            }
            [0x0e, _, _, 5, 0x14, status @ 1..=255, ..]
            | [0x0f, 4, status @ 1..=255, _, 5, 0x14] => Some(Err(EventError::Status(*status))),
            _ => None,
        }
    }
}

fn status_result<T>(status: u8, value: T) -> Result<T, EventError> {
    if status != 0 {
        return Err(EventError::Status(status));
    }
    Ok(value)
}
