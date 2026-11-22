//! Host-side HCI state machine for user-confirmed BR/EDR Secure Simple Pairing.

use crate::inquiry::Address;

const AUTHENTICATE: u16 = 0x0411;
const ENABLE_ENCRYPTION: u16 = 0x0413;
const READ_ENCRYPTION_SIZE: u16 = 0x1408;
const KEY_REPLY: u16 = 0x040b;
const KEY_NEGATIVE_REPLY: u16 = 0x040c;
const IO_CAPABILITY_REPLY: u16 = 0x042b;
const CONFIRM_REPLY: u16 = 0x042c;
const CONFIRM_NEGATIVE_REPLY: u16 = 0x042d;

pub struct LinkKey([u8; 16]);

impl LinkKey {
    pub fn new(bytes: [u8; 16]) -> Result<Self, PairingError> {
        if bytes == [0; 16] {
            return Err(PairingError::Key);
        }
        Ok(Self(bytes))
    }

    pub fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }
}

pub enum Action {
    Ignore,
    Send(Vec<u8>),
    Confirm,
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PairingError {
    Packet,
    State,
    Controller(u8),
    UnexpectedPairing,
    UnsupportedMethod,
    Key,
    Encryption,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Stage {
    Idle,
    Authenticating,
    Confirming,
    Encrypting,
    CheckingKeySize(u8),
    Ready,
    Rejected,
}

/// Send these controller commands before paging a peer for a pairing attempt.
pub fn setup_commands() -> [Vec<u8>; 2] {
    let mut mask = (1_u64 << 45) - 1; // HCI reset's default event mask.
    for event in [0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x3b] {
        mask |= 1 << (event - 1);
    }
    [packet(0x0c01, &mask.to_le_bytes()), packet(0x0c56, &[1])]
}

pub struct Pairing {
    peer: Address,
    handle: u16,
    stage: Stage,
    existing_key: Option<LinkKey>,
    new_key: Option<LinkKey>,
    peer_io_accepted: bool,
    user_confirmed: bool,
}

impl Pairing {
    /// Passing a key selects authentication only. A rejected stored key does not trigger a fresh bond.
    pub fn new(
        peer: Address,
        handle: u16,
        existing_key: Option<LinkKey>,
    ) -> Result<Self, PairingError> {
        if handle > 0x0eff {
            return Err(PairingError::Packet);
        }
        Ok(Self {
            peer,
            handle,
            stage: Stage::Idle,
            existing_key,
            new_key: None,
            peer_io_accepted: false,
            user_confirmed: false,
        })
    }

    pub fn start(&mut self) -> Result<Vec<u8>, PairingError> {
        if self.stage != Stage::Idle {
            return Err(PairingError::State);
        }
        self.stage = Stage::Authenticating;
        Ok(packet(AUTHENTICATE, &self.handle.to_le_bytes()))
    }

    pub fn confirm(&mut self, accepted: bool) -> Result<Vec<u8>, PairingError> {
        if self.stage != Stage::Confirming {
            return Err(PairingError::State);
        }
        self.user_confirmed = accepted;
        self.stage = if accepted {
            Stage::Authenticating
        } else {
            Stage::Rejected
        };
        Ok(packet(
            if accepted {
                CONFIRM_REPLY
            } else {
                CONFIRM_NEGATIVE_REPLY
            },
            &self.peer.0,
        ))
    }

    pub fn receive(&mut self, bytes: &[u8]) -> Result<Action, PairingError> {
        let [code, length, payload @ ..] = bytes else {
            return Err(PairingError::Packet);
        };
        if payload.len() != usize::from(*length) {
            return Err(PairingError::Packet);
        }
        let own_handle = self.handle.to_le_bytes();
        match (*code, payload) {
            (0x17, address) if address == self.peer.0 => self.link_key_request(),
            (0x31, address) if address == self.peer.0 => {
                self.require_fresh()?;
                let args = [self.peer.0.as_slice(), &[3, 0, 4]].concat(); // No I/O, no OOB, general bonding.
                Ok(Action::Send(packet(IO_CAPABILITY_REPLY, &args)))
            }
            (0x32, [address @ .., io, oob, requirements]) if address == self.peer.0 => {
                self.require_fresh()?;
                if *io > 4 || *oob != 0 || *requirements > 5 || requirements & 1 != 0 {
                    return Err(PairingError::UnsupportedMethod);
                }
                self.peer_io_accepted = true;
                Ok(Action::Ignore)
            }
            (0x33, [address @ .., _, _, _, _]) if address == self.peer.0 => {
                self.require_fresh()?;
                if !self.peer_io_accepted || self.user_confirmed {
                    return Err(PairingError::State);
                }
                self.stage = Stage::Confirming;
                Ok(Action::Confirm)
            }
            (0x16 | 0x34 | 0x35 | 0x3b, data) if data.starts_with(&self.peer.0) => {
                Err(PairingError::UnsupportedMethod)
            }
            (0x36, [status, address @ ..]) if address == self.peer.0 => {
                self.require_fresh()?;
                check_status(*status)?;
                Ok(Action::Ignore)
            }
            (0x18, [address @ .., key_type])
                if address.len() == 22 && address.starts_with(&self.peer.0) =>
            {
                self.require_fresh()?;
                if !self.user_confirmed || !matches!(key_type, 4 | 5 | 7 | 8) {
                    return Err(PairingError::Key);
                }
                let key = address[6..].try_into().map_err(|_| PairingError::Packet)?;
                self.new_key = Some(LinkKey::new(key)?);
                Ok(Action::Ignore)
            }
            (6, [status, low, high]) if [*low, *high] == own_handle => {
                if self.stage != Stage::Authenticating {
                    return Err(PairingError::State);
                }
                check_status(*status)?;
                if self.existing_key.is_none() && self.new_key.is_none() {
                    return Err(PairingError::Key);
                }
                self.stage = Stage::Encrypting;
                Ok(Action::Send(packet(ENABLE_ENCRYPTION, &[*low, *high, 1])))
            }
            (8, [status, low, high, mode]) if [*low, *high] == own_handle => {
                if self.stage != Stage::Encrypting {
                    return Err(PairingError::State);
                }
                check_status(*status)?;
                let minimum = match mode {
                    1 => 7,
                    2 => 16,
                    _ => return Err(PairingError::Encryption),
                };
                self.stage = Stage::CheckingKeySize(minimum);
                Ok(Action::Send(packet(READ_ENCRYPTION_SIZE, &own_handle)))
            }
            (0x0e, [_, 8, 0x14, status, low, high, size]) if [*low, *high] == own_handle => {
                let Stage::CheckingKeySize(minimum) = self.stage else {
                    return Err(PairingError::State);
                };
                check_status(*status)?;
                if !(minimum..=16).contains(size) {
                    return Err(PairingError::Encryption);
                }
                self.stage = Stage::Ready;
                Ok(Action::Ready)
            }
            (0x0f, [status, _, 0x11 | 0x13, 4])
            | (0x0e, [_, 0x0b | 0x0c | 0x2b | 0x2c | 0x2d, 4, status, ..]) => {
                check_status(*status)?;
                Ok(Action::Ignore)
            }
            _ => Ok(Action::Ignore),
        }
    }

    pub fn take_new_bond(&mut self) -> Option<LinkKey> {
        if self.stage != Stage::Ready {
            return None;
        }
        self.new_key.take()
    }

    fn require_fresh(&self) -> Result<(), PairingError> {
        if self.existing_key.is_some() {
            return Err(PairingError::UnexpectedPairing);
        }
        if self.stage != Stage::Authenticating {
            return Err(PairingError::State);
        }
        Ok(())
    }

    fn link_key_request(&self) -> Result<Action, PairingError> {
        if self.stage != Stage::Authenticating {
            return Err(PairingError::State);
        }
        let response = match &self.existing_key {
            Some(key) => packet(
                KEY_REPLY,
                &[self.peer.0.as_slice(), key.as_bytes()].concat(),
            ),
            None => packet(KEY_NEGATIVE_REPLY, &self.peer.0),
        };
        Ok(Action::Send(response))
    }
}

fn check_status(status: u8) -> Result<(), PairingError> {
    if status != 0 {
        return Err(PairingError::Controller(status));
    }
    Ok(())
}

fn packet(opcode: u16, params: &[u8]) -> Vec<u8> {
    let [low, high] = opcode.to_le_bytes();
    let mut packet = vec![low, high, params.len() as u8];
    packet.extend_from_slice(params);
    packet
}
