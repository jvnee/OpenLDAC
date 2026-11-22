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
