#![forbid(unsafe_code)]

//! Source-side AVDTP signalling for one audio stream, independent of L2CAP I/O.

const DISCOVER: u8 = 1;
const GET_CAPABILITIES: u8 = 2;
const SET_CONFIGURATION: u8 = 3;
const OPEN: u8 = 6;
const START: u8 = 7;
const CLOSE: u8 = 8;
const SUSPEND: u8 = 9;
const ABORT: u8 = 10;
const MEDIA_TRANSPORT: u8 = 1;
const MEDIA_CODEC: u8 = 7;

#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    Malformed,
    Fragmented,
    InvalidEndpoint,
    UnexpectedState,
    UnexpectedResponse,
    Busy,
    Rejected(Vec<u8>),
    UnsupportedCodec,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Idle,
    Configured,
    OpeningMedia,
    Open,
    Streaming,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Capability<'a> {
    pub category: u8,
    pub bytes: &'a [u8],
}

pub struct Source {
    local: u8,
    remote: Option<u8>,
    stage: Stage,
    label: u8,
    pending: Option<(u8, u8)>,
    configuring_remote: Option<u8>,
}

impl Source {
    pub fn new(local: u8) -> Result<Self, Error> {
        if !valid_seid(local) {
            return Err(Error::InvalidEndpoint);
        }
        Ok(Self {
            local,
            remote: None,
            stage: Stage::Idle,
            label: 0,
            pending: None,
            configuring_remote: None,
        })
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn discover(&mut self) -> Result<Vec<u8>, Error> {
        self.require(Stage::Idle)?;
        self.begin(DISCOVER, &[])
    }

    pub fn discovered(&mut self, packet: &[u8]) -> Result<Vec<u8>, Error> {
        let payload = self.response(DISCOVER, packet)?;
        let mut sinks = Vec::new();
        let mut entries = payload.chunks_exact(2);
        for entry in &mut entries {
            let seid = entry[0] >> 2;
            let free = entry[0] & 0x02 == 0;
            let audio_sink = entry[1] & 0xf8 == 0x08;
            if !valid_seid(seid) {
                return Err(Error::InvalidEndpoint);
            }
            if free && audio_sink {
                sinks.push(seid);
            }
        }
        if !entries.remainder().is_empty() {
            return Err(Error::Malformed);
        }
        self.pending = None;
        Ok(sinks)
    }

    pub fn get_capabilities(&mut self, remote: u8) -> Result<Vec<u8>, Error> {
        self.require(Stage::Idle)?;
        if !valid_seid(remote) {
            return Err(Error::InvalidEndpoint);
        }
        self.begin(GET_CAPABILITIES, &[remote << 2])
    }

    pub fn capabilities<'a>(&mut self, packet: &'a [u8]) -> Result<Vec<Capability<'a>>, Error> {
        let mut rest = self.response(GET_CAPABILITIES, packet)?;
        let mut capabilities = Vec::new();
        while !rest.is_empty() {
            let [category, len, trailing @ ..] = rest else {
                return Err(Error::Malformed);
            };
            let (bytes, next) = trailing
                .split_at_checked(usize::from(*len))
                .ok_or(Error::Malformed)?;
            capabilities.push(Capability {
                category: *category,
                bytes,
            });
            rest = next;
        }
        self.pending = None;
        Ok(capabilities)
    }

    pub fn set_configuration(&mut self, remote: u8, codec: &[u8]) -> Result<Vec<u8>, Error> {
        self.require(Stage::Idle)?;
        if !valid_seid(remote) {
            return Err(Error::InvalidEndpoint);
        }
        let length = u8::try_from(codec.len()).map_err(|_| Error::Malformed)?;
        if length < 2 {
            return Err(Error::Malformed);
        }
        let mut payload = vec![
            remote << 2,
            self.local << 2,
            MEDIA_TRANSPORT,
            0,
            MEDIA_CODEC,
            length,
        ];
        payload.extend_from_slice(codec);
        let packet = self.begin(SET_CONFIGURATION, &payload)?;
        self.configuring_remote = Some(remote);
        Ok(packet)
    }

    pub fn open(&mut self) -> Result<Vec<u8>, Error> {
        self.require(Stage::Configured)?;
        self.stream_command(OPEN)
    }

    pub fn media_connected(&mut self) -> Result<(), Error> {
        self.require(Stage::OpeningMedia)?;
        self.stage = Stage::Open;
        Ok(())
    }

    pub fn start(&mut self) -> Result<Vec<u8>, Error> {
        self.require(Stage::Open)?;
        self.stream_command(START)
    }

    pub fn suspend(&mut self) -> Result<Vec<u8>, Error> {
        self.require(Stage::Streaming)?;
        self.stream_command(SUSPEND)
    }

    pub fn close(&mut self) -> Result<Vec<u8>, Error> {
        if !matches!(self.stage, Stage::Open | Stage::Streaming) {
            return Err(Error::UnexpectedState);
        }
        self.stream_command(CLOSE)
    }

    pub fn abort(&mut self) -> Result<Vec<u8>, Error> {
        self.stream_command(ABORT)
    }

    pub fn acknowledge(&mut self, packet: &[u8]) -> Result<(), Error> {
        let (_, signal) = self.pending.ok_or(Error::UnexpectedResponse)?;
        let next = match signal {
            SET_CONFIGURATION => Stage::Configured,
            OPEN => Stage::OpeningMedia,
            START => Stage::Streaming,
            SUSPEND => Stage::Open,
            CLOSE | ABORT => Stage::Idle,
            _ => return Err(Error::UnexpectedResponse),
        };
        if !self.response(signal, packet)?.is_empty() {
            return Err(Error::Malformed);
        }
        if next == Stage::Configured {
            self.remote = self.configuring_remote.take();
        }
        if next == Stage::Idle {
            self.remote = None;
        }
        self.stage = next;
        self.pending = None;
        Ok(())
    }

    fn require(&self, expected: Stage) -> Result<(), Error> {
        if self.stage != expected {
            return Err(Error::UnexpectedState);
        }
        Ok(())
    }

    fn stream_command(&mut self, signal: u8) -> Result<Vec<u8>, Error> {
        let remote = self.remote.ok_or(Error::UnexpectedState)?;
        self.begin(signal, &[remote << 2])
    }

    fn begin(&mut self, signal: u8, payload: &[u8]) -> Result<Vec<u8>, Error> {
        if self.pending.is_some() {
            return Err(Error::Busy);
        }
        let mut packet = vec![self.label << 4, signal];
        self.pending = Some((self.label, signal));
        self.label = (self.label + 1) & 0x0f;
        packet.extend_from_slice(payload);
        Ok(packet)
    }

    fn response<'a>(&mut self, expected: u8, packet: &'a [u8]) -> Result<&'a [u8], Error> {
        let [header, signal, payload @ ..] = packet else {
            return Err(Error::Malformed);
        };
        if header & 0x0c != 0 {
            return Err(Error::Fragmented);
        }
        if signal & 0xc0 != 0 {
            return Err(Error::Malformed);
        }
        if *signal != expected || self.pending != Some((header >> 4, expected)) {
            return Err(Error::UnexpectedResponse);
        }
        match header & 3 {
            2 => Ok(payload),
            1 | 3 => {
                self.pending = None;
                self.configuring_remote = None;
                Err(Error::Rejected(payload.to_vec()))
            }
            _ => Err(Error::UnexpectedResponse),
        }
    }
}

fn valid_seid(seid: u8) -> bool {
    (1..=0x3e).contains(&seid)
}

/// Selects one advertised rate and stereo mode, returning the Media Codec capability bytes.
pub fn ldac_stereo(capabilities: &[Capability<'_>], rate: u32) -> Result<[u8; 10], Error> {
    const SONY_LDAC: [u8; 8] = [0, 0xff, 0x2d, 0x01, 0, 0, 0xaa, 0];
    let rate_bit = match rate {
        44_100 => 0x20,
        48_000 => 0x10,
        88_200 => 0x08,
        96_000 => 0x04,
        _ => return Err(Error::UnsupportedCodec),
    };
    let transport = capabilities
        .iter()
        .any(|cap| cap.category == MEDIA_TRANSPORT && cap.bytes.is_empty());
    let ldac = capabilities.iter().any(|cap| {
        cap.category == MEDIA_CODEC
            && cap.bytes.len() == 10
            && cap.bytes.starts_with(&SONY_LDAC)
            && cap.bytes[8] & rate_bit != 0
            && cap.bytes[9] & 1 != 0
    });
    if !transport || !ldac {
        return Err(Error::UnsupportedCodec);
    }

    let mut chosen = [0; 10];
    chosen[..8].copy_from_slice(&SONY_LDAC);
    chosen[8] = rate_bit;
    chosen[9] = 1;
    Ok(chosen)
}
