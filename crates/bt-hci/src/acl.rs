//! Host Controller Interface ACL packets and per-connection L2CAP reassembly.

const HANDLE_MASK: u16 = 0x0fff;
const MAX_HANDLE: u16 = 0x0eff;
const CONTINUATION: u16 = 1 << 12;
const HEADER_SIZE: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Handle,
    Length,
    Boundary,
    UnexpectedContinuation,
    Credits,
}

pub fn fragment(handle: u16, l2cap: &[u8], acl_mtu: u16) -> Result<Vec<Vec<u8>>, Error> {
    if handle > MAX_HANDLE {
        return Err(Error::Handle);
    }
    let limit = usize::from(acl_mtu);
    if limit < HEADER_SIZE || frame_size(l2cap)? != l2cap.len() {
        return Err(Error::Length);
    }

    Ok(l2cap
        .chunks(limit)
        .enumerate()
        .map(|(index, chunk)| {
            let mut packet = Vec::with_capacity(HEADER_SIZE + chunk.len());
            let flags = if index == 0 { 0 } else { CONTINUATION };
            packet.extend_from_slice(&(handle | flags).to_le_bytes());
            packet.extend_from_slice(&(chunk.len() as u16).to_le_bytes());
            packet.extend_from_slice(chunk);
            packet
        })
        .collect())
}

pub struct AclLink {
    handle: u16,
    partial: Option<(usize, Vec<u8>)>,
}

impl AclLink {
    pub fn new(handle: u16) -> Result<Self, Error> {
        if handle > MAX_HANDLE {
            return Err(Error::Handle);
        }
        Ok(Self {
            handle,
            partial: None,
        })
    }

    pub fn receive(&mut self, packet: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        let [low, high, len_low, len_high, payload @ ..] = packet else {
            return Err(Error::Length);
        };
        let header = u16::from_le_bytes([*low, *high]);
        if header & HANDLE_MASK != self.handle {
            return Err(Error::Handle);
        }
        if payload.len() != usize::from(u16::from_le_bytes([*len_low, *len_high]))
            || payload.is_empty()
        {
            self.partial = None;
            return Err(Error::Length);
        }

        match header >> 12 {
            0 | 2 => {
                self.partial = None;
                let expected = frame_size(payload)?;
                self.append(expected, Vec::new(), payload)
            }
            1 => {
                let (expected, data) = self.partial.take().ok_or(Error::UnexpectedContinuation)?;
                self.append(expected, data, payload)
            }
            _ => {
                self.partial = None;
                Err(Error::Boundary)
            }
        }
    }

    fn append(
        &mut self,
        expected: usize,
        mut data: Vec<u8>,
        fragment: &[u8],
    ) -> Result<Option<Vec<u8>>, Error> {
        if data.len() + fragment.len() > expected {
            return Err(Error::Length);
        }
        data.extend_from_slice(fragment);
        if data.len() == expected {
            return Ok(Some(data));
        }
        self.partial = Some((expected, data));
        Ok(None)
    }
}

fn frame_size(start: &[u8]) -> Result<usize, Error> {
    let [low, high, _, _, ..] = start else {
        return Err(Error::Length);
    };
    Ok(HEADER_SIZE + usize::from(u16::from_le_bytes([*low, *high])))
}

#[derive(Default)]
pub struct UsbAclPackets {
    packet: Vec<u8>,
}

impl UsbAclPackets {
    pub fn new() -> Self {
        Self::default()
    }

    /// Builds one legacy HCI bulk transfer from one or more USB reads.
    pub fn receive(&mut self, chunk: &[u8]) -> Result<Option<Vec<u8>>, Error> {
        if chunk.len() > usize::from(u16::MAX) + HEADER_SIZE - self.packet.len() {
            self.packet.clear();
            return Err(Error::Length);
        }
        self.packet.extend_from_slice(chunk);
        let [_, _, low, high, ..] = self.packet.as_slice() else {
            return Ok(None);
        };
        let expected = HEADER_SIZE + usize::from(u16::from_le_bytes([*low, *high]));
        match self.packet.len().cmp(&expected) {
            std::cmp::Ordering::Less => Ok(None),
            std::cmp::Ordering::Equal => Ok(Some(std::mem::take(&mut self.packet))),
            std::cmp::Ordering::Greater => {
                self.packet.clear();
                Err(Error::Length)
            }
        }
    }
}

/// Packet-based controller flow control for one Classic ACL link.
pub struct AclCredits {
    handle: u16,
    window: u16,
    pending: u16,
    completed: u64,
}

impl AclCredits {
    pub fn new(handle: u16, window: u16) -> Result<Self, Error> {
        if handle > MAX_HANDLE {
            return Err(Error::Handle);
        }
        if window == 0 {
            return Err(Error::Credits);
        }
        Ok(Self {
            handle,
            window,
            pending: 0,
            completed: 0,
        })
    }

    pub fn available(&self) -> u16 {
        self.window - self.pending
    }

    pub fn completed(&self) -> u64 {
        self.completed
    }

    pub fn sent(&mut self) -> Result<(), Error> {
        if self.available() == 0 {
            return Err(Error::Credits);
        }
        self.pending += 1;
        Ok(())
    }

    pub fn on_event(&mut self, event: &[u8]) -> Result<(), Error> {
        if event.first() != Some(&0x13) {
            return Ok(());
        }
        let [_, size, count, entries @ ..] = event else {
            return Err(Error::Length);
        };
        if usize::from(*size) != entries.len() + 1 || entries.len() != usize::from(*count) * 4 {
            return Err(Error::Length);
        }
        let completed = entries
            .chunks_exact(4)
            .filter_map(|entry| {
                (u16::from_le_bytes([entry[0], entry[1]]) == self.handle)
                    .then_some(u32::from(u16::from_le_bytes([entry[2], entry[3]])))
            })
            .sum::<u32>();
        if completed > u32::from(self.pending) {
            return Err(Error::Credits);
        }
        self.pending -= completed as u16;
        self.completed += u64::from(completed);
        Ok(())
    }
}
