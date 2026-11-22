//! General BR/EDR inquiry using the controller's default (standard) result mode.

use crate::EventError;

const GENERAL_INQUIRY_LAP: [u8; 3] = [0x33, 0x8b, 0x9e];
const INQUIRY_OPCODE: [u8; 2] = [0x01, 0x04];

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
        (0x02, [count, records @ ..]) => {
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
        (0x01 | 0x02, _) => Err(EventError::Length),
        _ => Ok(InquiryEvent::Other),
    }
}

fn status_result(status: u8, event: InquiryEvent) -> Result<InquiryEvent, EventError> {
    if status != 0 {
        return Err(EventError::Status(status));
    }
    Ok(event)
}
