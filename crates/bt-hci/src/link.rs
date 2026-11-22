//! BR/EDR ACL link management for the headset connection probe.

use crate::{EventError, inquiry::Address};

pub struct CreateConnection(pub Address);

impl CreateConnection {
    pub fn packet(&self) -> [u8; 16] {
        let Address([a, b, c, d, e, f]) = self.0;
        // DM1-only for a diagnostic link. Use R1 and no known clock offset.
        [5, 4, 13, a, b, c, d, e, f, 0x06, 0x33, 1, 0, 0, 0, 1]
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

fn status_result<T>(status: u8, value: T) -> Result<T, EventError> {
    if status != 0 {
        return Err(EventError::Status(status));
    }
    Ok(value)
}
