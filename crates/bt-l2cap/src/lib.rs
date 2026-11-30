#![forbid(unsafe_code)]

//! One locally initiated BR/EDR Basic Mode channel. Multiplex using destination CIDs.

pub const AVDTP_PSM: u16 = 0x0019;
const SIGNALLING: u16 = 1;
const DEFAULT_MTU: u16 = 672;
const MIN_MTU: u16 = 48;
const CONNECT: u8 = 2;
const CONNECT_RESPONSE: u8 = 3;
const CONFIGURE: u8 = 4;
const CONFIGURE_RESPONSE: u8 = 5;
const DISCONNECT: u8 = 6;
const DISCONNECT_RESPONSE: u8 = 7;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Length,
    Address,
    Mtu,
    State,
    Continuation,
    Rejected(u16),
}

pub struct Frame<'a> {
    pub cid: u16,
    pub payload: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        let [len_lo, len_hi, cid_lo, cid_hi, payload @ ..] = bytes else {
            return Err(Error::Length);
        };
        if payload.len() != usize::from(word(*len_lo, *len_hi)) {
            return Err(Error::Length);
        }
        Ok(Self {
            cid: word(*cid_lo, *cid_hi),
            payload,
        })
    }

    /// Identify requests that can be answered after authentication without
    /// accepting any unauthenticated channel state.
    pub fn is_initial_signalling_request(&self) -> bool {
        self.cid == SIGNALLING
            && matches!(
                self.payload,
                [0x0a, 1..=255, 2, 0, _, _] | [CONNECT, 1..=255, 4, 0, _, _, _, _]
            )
    }
}

pub fn encode_frame(cid: u16, payload: &[u8]) -> Result<Vec<u8>, Error> {
    let length = u16::try_from(payload.len()).map_err(|_| Error::Length)?;
    let mut data = Vec::with_capacity(payload.len() + 4);
    data.extend_from_slice(&length.to_le_bytes());
    data.extend_from_slice(&cid.to_le_bytes());
    data.extend_from_slice(payload);
    Ok(data)
}

#[derive(Clone, Copy)]
enum State {
    Idle,
    Connecting(u8),
    Configuring {
        remote: u16,
        pending: Option<u8>,
        remote_mtu: Option<u16>,
    },
    Open {
        remote: u16,
        mtu: u16,
    },
    Disconnecting {
        remote: u16,
        id: u8,
    },
}

#[derive(Clone)]
pub struct Channel {
    psm: u16,
    local: u16,
    receive_mtu: u16,
    negotiated_mtu: u16,
    next_id: u8,
    state: State,
}

impl Channel {
    pub fn new(psm: u16, local: u16, receive_mtu: u16, first_id: u8) -> Result<Self, Error> {
        if psm & 0x0101 != 1 || local < 0x0040 || first_id == 0 {
            return Err(Error::Address);
        }
        if receive_mtu < MIN_MTU {
            return Err(Error::Mtu);
        }
        Ok(Self {
            psm,
            local,
            receive_mtu,
            negotiated_mtu: receive_mtu,
            next_id: first_id,
            state: State::Idle,
        })
    }

    pub fn connect(&mut self) -> Result<Vec<u8>, Error> {
        if !matches!(self.state, State::Idle) {
            return Err(Error::State);
        }
        self.negotiated_mtu = self.receive_mtu;
        let id = self.allocate_id();
        self.state = State::Connecting(id);
        command(CONNECT, id, &words(&[self.psm, self.local]), &[])
    }

    pub fn disconnect(&mut self) -> Result<Vec<u8>, Error> {
        let State::Open { remote, .. } = self.state else {
            return Err(Error::State);
        };
        let id = self.allocate_id();
        self.state = State::Disconnecting { remote, id };
        command(DISCONNECT, id, &words(&[remote, self.local]), &[])
    }

    /// True only once a channel has never connected or completed disconnection.
    /// Unlike is_open(), this stays false while a disconnect response is pending.
    pub fn is_disconnected(&self) -> bool {
        matches!(self.state, State::Idle)
    }

    pub fn is_open(&self) -> bool {
        self.remote_mtu().is_some()
    }

    pub fn remote_mtu(&self) -> Option<u16> {
        match self.state {
            State::Open { mtu, .. } => Some(mtu),
            _ => None,
        }
    }

    pub fn send(&self, payload: &[u8]) -> Result<Vec<u8>, Error> {
        let State::Open { remote, mtu } = self.state else {
            return Err(Error::State);
        };
        if payload.len() > usize::from(mtu) {
            return Err(Error::Mtu);
        }
        encode_frame(remote, payload)
    }

    pub fn receive<'a>(&self, bytes: &'a [u8]) -> Result<&'a [u8], Error> {
        if !self.is_open() {
            return Err(Error::State);
        }
        let frame = Frame::parse(bytes)?;
        if frame.cid != self.local {
            return Err(Error::Address);
        }
        if frame.payload.len() > usize::from(self.negotiated_mtu) {
            return Err(Error::Mtu);
        }
        Ok(frame.payload)
    }

    pub fn on_signalling(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
        self.handle_signalling(bytes, true)
    }

    /// Process the same signalling frame for a second channel without replying
    /// twice to commands addressed to the link as a whole.
    pub fn on_additional_signalling(&mut self, bytes: &[u8]) -> Result<Vec<Vec<u8>>, Error> {
        self.handle_signalling(bytes, false)
    }

    fn handle_signalling(&mut self, bytes: &[u8], primary: bool) -> Result<Vec<Vec<u8>>, Error> {
        let Frame {
            cid: SIGNALLING,
            mut payload,
        } = Frame::parse(bytes)?
        else {
            return Err(Error::Address);
        };
        let mut updated = self.clone();
        let mut outgoing = Vec::new();
        while !payload.is_empty() {
            let [code, id, len_lo, len_hi, rest @ ..] = payload else {
                return Err(Error::Length);
            };
            if *id == 0 {
                return Err(Error::Address);
            }
            let (params, next) = rest
                .split_at_checked(usize::from(word(*len_lo, *len_hi)))
                .ok_or(Error::Length)?;
            match updated.handle(*code, *id, params, primary) {
                Ok(reply) => outgoing.extend(reply),
                Err(error @ Error::Rejected(_)) => {
                    self.state = State::Idle;
                    return Err(error);
                }
                Err(error) => return Err(error),
            }
            payload = next;
        }
        *self = updated;
        Ok(outgoing)
    }

    fn handle(
        &mut self,
        code: u8,
        id: u8,
        params: &[u8],
        primary: bool,
    ) -> Result<Option<Vec<u8>>, Error> {
        if matches!(code, CONFIGURE | DISCONNECT) {
            let [low, high, ..] = params else {
                return Err(Error::Length);
            };
            if word(*low, *high) != self.local {
                return Ok(None);
            }
        }
        let response = match (code, self.state) {
            (CONNECT, _) if primary => {
                let [_, _, low, high] = params else {
                    return Err(Error::Length);
                };
                command(
                    CONNECT_RESPONSE,
                    id,
                    &words(&[0, word(*low, *high), 2, 0]),
                    &[],
                )?
            }
            (0x08, _) if primary => command(0x09, id, params, &[])?, // Echo Request/Response
            (0x0a, _) if primary => {
                let [low, high] = params else {
                    return Err(Error::Length);
                };
                let kind = word(*low, *high);
                match kind {
                    2 => command(0x0b, id, &words(&[kind, 0]), &[0; 4])?, // Basic Mode, no extended features.
                    _ => command(0x0b, id, &words(&[kind, 1]), &[])?,
                }
            }
            (CONNECT_RESPONSE, State::Connecting(expected)) if expected == id => {
                let [
                    remote_lo,
                    remote_hi,
                    local_lo,
                    local_hi,
                    result_lo,
                    result_hi,
                    _,
                    _,
                ] = params
                else {
                    return Err(Error::Length);
                };
                if word(*local_lo, *local_hi) != self.local {
                    return Err(Error::Address);
                }
                match word(*result_lo, *result_hi) {
                    0 => (),
                    1 => return Ok(None), // Connection pending, same identifier on final response.
                    result => return Err(Error::Rejected(result)),
                }
                let remote = word(*remote_lo, *remote_hi);
                if remote < 0x0040 {
                    return Err(Error::Address);
                }
                let request_id = self.allocate_id();
                self.state = State::Configuring {
                    remote,
                    pending: Some(request_id),
                    remote_mtu: None,
                };
                command(
                    CONFIGURE,
                    request_id,
                    &words(&[remote, 0]),
                    &mtu_option(self.receive_mtu),
                )?
            }
            (
                CONFIGURE,
                State::Configuring {
                    remote, pending, ..
                },
            ) => {
                let options = config(params, self.local, 4)?;
                let requested = match parse_options(options) {
                    Ok(mtu) if mtu >= MIN_MTU => mtu,
                    Ok(_) => {
                        return command(
                            CONFIGURE_RESPONSE,
                            id,
                            &words(&[remote, 0, 1]),
                            &mtu_option(MIN_MTU),
                        )
                        .map(Some);
                    }
                    Err(OptionError::Unknown(option)) => {
                        return command(CONFIGURE_RESPONSE, id, &words(&[remote, 0, 3]), option)
                            .map(Some);
                    }
                    Err(OptionError::Malformed) => return Err(Error::Length),
                };
                self.finish_configuration(remote, pending, Some(requested));
                command(
                    CONFIGURE_RESPONSE,
                    id,
                    &words(&[remote, 0, 0]),
                    &mtu_option(requested),
                )?
            }
            (
                CONFIGURE_RESPONSE,
                State::Configuring {
                    remote,
                    pending: Some(expected),
                    remote_mtu,
                },
            ) if expected == id => {
                let options = config(params, self.local, 6)?;
                let result = word(params[4], params[5]);
                if result != 0 {
                    return Err(Error::Rejected(result));
                }
                if !options.is_empty() {
                    let mtu = parse_options(options).map_err(|_| Error::Length)?;
                    if mtu < MIN_MTU {
                        return Err(Error::Mtu);
                    }
                    self.negotiated_mtu = self.receive_mtu.min(mtu);
                }
                self.finish_configuration(remote, None, remote_mtu);
                return Ok(None);
            }
            (
                DISCONNECT,
                State::Open { remote, .. }
                | State::Disconnecting { remote, .. }
                | State::Configuring { remote, .. },
            ) => {
                if params != words(&[self.local, remote]) {
                    return Err(Error::Address);
                }
                self.state = State::Idle;
                command(DISCONNECT_RESPONSE, id, params, &[])?
            }
            (
                DISCONNECT_RESPONSE,
                State::Disconnecting {
                    remote,
                    id: expected,
                },
            ) if expected == id => {
                if params != words(&[remote, self.local]) {
                    return Err(Error::Address);
                }
                self.state = State::Idle;
                return Ok(None);
            }
            // The connection dispatcher may deliver unrelated commands on this fixed CID.
            _ => return Ok(None),
        };
        Ok(Some(response))
    }

    fn finish_configuration(&mut self, remote: u16, pending: Option<u8>, remote_mtu: Option<u16>) {
        self.state = match (pending, remote_mtu) {
            (None, Some(mtu)) => State::Open { remote, mtu },
            _ => State::Configuring {
                remote,
                pending,
                remote_mtu,
            },
        };
    }

    fn allocate_id(&mut self) -> u8 {
        let id = self.next_id;
        self.next_id = if id == u8::MAX { 1 } else { id + 1 };
        id
    }
}

fn config(params: &[u8], local: u16, header: usize) -> Result<&[u8], Error> {
    if params.len() < header {
        return Err(Error::Length);
    }
    if word(params[0], params[1]) != local {
        return Err(Error::Address);
    }
    if word(params[2], params[3]) != 0 {
        return Err(Error::Continuation);
    }
    Ok(&params[header..])
}

enum OptionError<'a> {
    Malformed,
    Unknown(&'a [u8]),
}

fn parse_options(mut remaining: &[u8]) -> Result<u16, OptionError<'_>> {
    let mut mtu = None;
    while !remaining.is_empty() {
        let [kind, size, ..] = remaining else {
            return Err(OptionError::Malformed);
        };
        let (option, next) = remaining
            .split_at_checked(2 + usize::from(*size))
            .ok_or(OptionError::Malformed)?;
        match (kind & 0x7f, &option[2..]) {
            (1, [low, high]) if mtu.is_none() => mtu = Some(word(*low, *high)),
            (1, _) => return Err(OptionError::Malformed),
            _ if kind & 0x80 != 0 => (),
            _ => return Err(OptionError::Unknown(option)),
        }
        remaining = next;
    }
    Ok(mtu.unwrap_or(DEFAULT_MTU))
}

fn word(low: u8, high: u8) -> u16 {
    u16::from_le_bytes([low, high])
}

fn words(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn mtu_option(mtu: u16) -> [u8; 4] {
    let [low, high] = mtu.to_le_bytes();
    [1, 2, low, high]
}

fn command(code: u8, id: u8, params: &[u8], options: &[u8]) -> Result<Vec<u8>, Error> {
    let length = u16::try_from(params.len() + options.len()).map_err(|_| Error::Length)?;
    let [low, high] = length.to_le_bytes();
    let mut payload = vec![code, id, low, high];
    payload.extend_from_slice(params);
    payload.extend_from_slice(options);
    encode_frame(SIGNALLING, &payload)
}
