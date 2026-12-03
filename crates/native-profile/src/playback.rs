//! Playback preferences and delivery policy, independent of Windows I/O.

use ldac_core::encode::Quality;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Mode {
    #[default]
    Auto,
    High,
    Balanced,
    Stable,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum Latency {
    #[default]
    Stable,
    Balanced,
    Responsive,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Settings {
    pub mode: Mode,
    pub latency: Latency,
    pub enabled: bool,
    pub depth: u8,
    pub rate: u8,
    pub comparison: u8,
    pub codec: u8,
    pub bitpool: u8,
    pub sbc_override: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            latency: Latency::Stable,
            enabled: true,
            depth: 0,
            rate: 0,
            comparison: 0,
            codec: 0,
            bitpool: 0,
            sbc_override: false,
        }
    }
}
impl Settings {
    pub const fn is_ldac(self) -> bool {
        self.codec == 0 || self.codec == 6
    }
    pub fn sbc_bitpool(self) -> Option<u8> {
        if self.codec != 1 && self.codec != 2 {
            return None;
        }
        Some(if self.bitpool != 0 {
            self.bitpool
        } else {
            match self.mode {
                Mode::High => {
                    if self.codec == 2 {
                        38
                    } else {
                        51
                    }
                }
                Mode::Stable => 2,
                _ => 27,
            }
        })
    }
    pub fn encode(self) -> u32 {
        if self.codec > 7
            || self.depth > 3
            || self.rate > 4
            || self.comparison > 2
            || self.bitpool == 1
            || self.bitpool > 250
        {
            return 0;
        }
        u32::from_le_bytes([
            7,
            self.mode as u8 | ((self.codec & 3) << 2) | ((self.bitpool & 15) << 4),
            self.latency as u8 | (self.depth << 2) | (self.rate << 4) | ((self.codec & 4) << 5),
            u8::from(self.enabled)
                | (self.comparison << 1)
                | (u8::from(self.sbc_override) << 3)
                | (self.bitpool & 0xf0),
        ])
    }
    pub fn decode(value: u32) -> Option<Self> {
        let [version, packed_mode, packed, flags] = value.to_le_bytes();
        let (bitpool, sbc_override, enabled) = if (4..=7).contains(&version) {
            (
                (packed_mode >> 4) | (flags & 0xf0),
                flags & 8 != 0,
                flags & 7,
            )
        } else {
            (0, false, flags)
        };
        let (mode, codec) = if version <= 2 {
            (packed_mode, 0)
        } else if (3..=7).contains(&version) {
            (
                packed_mode & 3,
                if version >= 4 {
                    ((packed_mode >> 2) & 3) | if version >= 5 { (packed >> 5) & 4 } else { 0 }
                } else {
                    packed_mode >> 2
                },
            )
        } else {
            return None;
        };
        let (latency, depth, rate) = if version == 1 {
            (packed, 0, 0)
        } else if (2..=7).contains(&version) && (version >= 5 || packed & 0x80 == 0) {
            (packed & 3, (packed >> 2) & 3, (packed >> 4) & 7)
        } else {
            return None;
        };
        if (version == 1 && enabled > 1)
            || enabled > 5
            || depth > 3
            || rate > 4
            || codec
                > if version == 7 {
                    7
                } else if version == 6 {
                    6
                } else if version == 5 {
                    5
                } else {
                    3
                }
            || bitpool == 1
            || bitpool > 250
        {
            return None;
        }
        Some(Self {
            mode: match mode {
                0 => Mode::Auto,
                1 => Mode::High,
                2 => Mode::Balanced,
                3 => Mode::Stable,
                _ => return None,
            },
            latency: match latency {
                0 => Latency::Stable,
                1 => Latency::Balanced,
                2 => Latency::Responsive,
                _ => return None,
            },
            enabled: enabled & 1 != 0,
            comparison: enabled >> 1,
            codec,
            bitpool,
            sbc_override,
            depth,
            rate,
        })
    }
    pub fn sample_rate(self) -> Option<u32> {
        [None, Some(44_100), Some(48_000), Some(88_200), Some(96_000)][usize::from(self.rate)]
    }
    pub fn pcm_depth(self) -> Option<u8> {
        [None, Some(16), Some(24), Some(32)][usize::from(self.depth)]
    }
}
impl Latency {
    pub const fn capture_ms(self) -> u32 {
        match self {
            Self::Stable => 40,
            Self::Balanced => 25,
            Self::Responsive => 15,
        }
    }
    pub const fn sender_ms(self) -> u32 {
        match self {
            Self::Stable => 32,
            Self::Balanced => 20,
            Self::Responsive => 10,
        }
    }
    pub const fn maximum_pcm_ms(self) -> u32 {
        match self {
            Self::Stable => 125,
            Self::Balanced => 100,
            Self::Responsive => 75,
        }
    }
}

/// Opaque local profile key. It is not a credential or a cryptographic anonymizer.
/// Reports deliberately exclude it as well as the underlying Bluetooth address.
pub fn device_key(identity: &str) -> Option<u64> {
    let identity = identity.to_ascii_uppercase();
    let bytes = identity.as_bytes();
    let address = if bytes.len() == 12 && bytes.iter().all(u8::is_ascii_hexdigit) {
        bytes
    } else {
        bytes
            .windows(12)
            .enumerate()
            .find_map(|(offset, candidate)| {
                let before = &bytes[..offset];
                let after = &bytes[offset + 12..];
                let prefix = before.ends_with(b"&") || before.ends_with(b"DEV_");
                let suffix =
                    after.starts_with(b"_C") || after.starts_with(b"\\") || after.is_empty();
                (prefix && suffix && candidate.iter().all(u8::is_ascii_hexdigit))
                    .then_some(candidate)
            })?
    };
    if address.iter().all(|byte| *byte == b'0') || address.iter().all(|byte| *byte == b'F') {
        return None;
    }
    let hash = address.iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    });
    Some(hash.max(1))
}

pub const fn quality_code(quality: Quality) -> u8 {
    match quality {
        Quality::Kbps990 => 1,
        Quality::Kbps660 => 2,
        Quality::Kbps330 => 3,
    }
}
pub const fn quality_from_code(code: u8) -> Option<Quality> {
    match code {
        1 => Some(Quality::Kbps990),
        2 => Some(Quality::Kbps660),
        3 => Some(Quality::Kbps330),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pressure {
    Clear,
    Strained,
    Critical,
}

/// One delivery window. A single slow packet is not sustained congestion.
#[derive(Default)]
pub struct DeliveryWindow {
    packets: u32,
    slow: u32,
    late: u32,
    stalled: bool,
}
impl DeliveryWindow {
    pub fn record(&mut self, late: std::time::Duration, send: std::time::Duration) {
        use std::time::Duration;
        self.packets = self.packets.saturating_add(1);
        self.slow = self
            .slow
            .saturating_add(u32::from(send >= Duration::from_millis(8)));
        self.late = self
            .late
            .saturating_add(u32::from(late >= Duration::from_millis(24)));
        self.stalled |= send >= Duration::from_millis(40) || late >= Duration::from_millis(120);
    }
    pub fn pressure(&self, dropped: bool, reset: bool) -> Pressure {
        if dropped || reset || self.stalled {
            Pressure::Critical
        } else if (self.slow >= 3 && u64::from(self.slow) * 50 >= u64::from(self.packets))
            || self.late >= 3
        {
            Pressure::Strained
        } else {
            Pressure::Clear
        }
    }
}

pub struct Adaptive {
    mode: Mode,
    ceiling: u8,
    tier: u8,
    weak: u8,
    clear: u8,
    recovery_wait: u8,
    probe: u8,
    failed_probes: u8,
}
impl Adaptive {
    pub fn resume(mode: Mode, ceiling: Quality, previous: Quality) -> Self {
        let mut policy = Self::new(mode, ceiling);
        if mode == Mode::Auto {
            policy.tier = quality_code(previous).max(policy.ceiling);
        }
        policy
    }
    pub fn new(mode: Mode, ceiling: Quality) -> Self {
        let ceiling = quality_code(ceiling);
        Self {
            mode,
            ceiling,
            tier: (mode as u8).max(1).max(ceiling),
            weak: 0,
            clear: 0,
            recovery_wait: 30,
            probe: 0,
            failed_probes: 0,
        }
    }
    pub fn quality(&self) -> Quality {
        quality_from_code(self.tier).expect("tier is always between one and three")
    }
    pub fn reason(&self, previous: Quality) -> Reason {
        if self.tier > quality_code(previous) {
            Reason::DeliveryPressure
        } else if self.tier < quality_code(previous) {
            Reason::RecoveringQuality
        } else if self.tier > (self.mode as u8).max(1) && self.tier == self.ceiling {
            Reason::MediaLimit
        } else if self.mode == Mode::Auto && self.tier > self.ceiling {
            Reason::DeliveryPressure
        } else {
            Reason::Selected
        }
    }
    /// Called once for each completed active one-second delivery window.
    pub fn observe(&mut self, active: bool, pressure: bool) -> Quality {
        self.observe_delivery(
            active,
            if pressure {
                Pressure::Strained
            } else {
                Pressure::Clear
            },
        )
    }
    pub fn observe_delivery(&mut self, active: bool, pressure: Pressure) -> Quality {
        if self.mode != Mode::Auto || !active {
            self.weak = 0;
            self.clear = 0;
            return self.quality();
        }
        let probing = self.probe > 0;
        if probing && pressure == Pressure::Clear && self.weak == 0 {
            self.probe -= 1;
            if self.probe == 0 {
                self.failed_probes = 0;
                self.recovery_wait = 30;
            }
        }
        if pressure != Pressure::Clear {
            self.clear = 0;
            self.weak = self.weak.saturating_add(2);
            if self.weak >= 4 || pressure == Pressure::Critical {
                if probing {
                    self.failed_probes = (self.failed_probes + 1).min(2);
                    self.recovery_wait = 30 << self.failed_probes;
                }
                self.tier = (self.tier + 1).min(3);
                self.weak = 0;
                self.probe = 0;
            }
        } else {
            self.weak = self.weak.saturating_sub(1);
            if self.weak != 0 {
                self.clear = 0;
                return self.quality();
            }
            self.clear = self.clear.saturating_add(1);
            if self.clear >= self.recovery_wait {
                if self.tier > self.ceiling {
                    self.probe = 10;
                }
                self.tier = self.tier.saturating_sub(1).max(self.ceiling);
                self.clear = 0;
            }
        }
        self.quality()
    }
    /// A delivery timeout is pressure; unplugging or stopping is not.
    pub fn send_failed(&mut self, error: &std::io::Error) -> Quality {
        if error.kind() == std::io::ErrorKind::TimedOut
            || matches!(error.raw_os_error(), Some(121 | 1460))
        {
            self.observe_delivery(true, Pressure::Critical)
        } else {
            self.quality()
        }
    }
    pub fn set_mode(&mut self, mode: Mode) {
        if self.mode != mode {
            *self = Self::new(
                mode,
                quality_from_code(self.ceiling).expect("valid ceiling"),
            );
        }
    }
}
#[derive(Default)]
pub struct Retry {
    step: usize,
}
impl Retry {
    pub fn failed(&mut self) -> u64 {
        let delay = [250, 500, 1000, 2000, 5000][self.step];
        self.step = (self.step + 1).min(4);
        delay
    }
    pub fn reset(&mut self) {
        self.step = 0;
    }
}

pub const REQUEST_LEN: usize = 24;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Get,
    Set(Settings),
    Retry,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
    pub key: u64,
    pub command: Command,
}
impl Request {
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; REQUEST_LEN] = bytes.try_into().ok()?;
        if &bytes[..4] != b"OLDC" || ![4, 5, 6, 7].contains(&bytes[4]) || bytes[15] != 0 {
            return None;
        }
        let key = u64::from_le_bytes(bytes[16..].try_into().ok()?);
        let command = match bytes[5] {
            0 | 2 if bytes[6..15] == [0; 9] => {
                if bytes[5] == 0 {
                    Command::Get
                } else {
                    Command::Retry
                }
            }
            1 if key != 0
                && bytes[6] <= 3
                && bytes[12]
                    <= if bytes[4] == 7 {
                        7
                    } else if bytes[4] == 6 {
                        6
                    } else if bytes[4] == 5 {
                        5
                    } else {
                        3
                    }
                && bytes[13] != 1
                && bytes[13] <= 250
                && bytes[14] <= 1
                && bytes[7] <= 2
                && bytes[8] <= 1
                && bytes[9] <= 3
                && bytes[10] <= 4
                && bytes[11] <= 2 =>
            {
                Command::Set(Settings::decode(u32::from_le_bytes([
                    7,
                    bytes[6] | ((bytes[12] & 3) << 2) | ((bytes[13] & 15) << 4),
                    bytes[7] | (bytes[9] << 2) | (bytes[10] << 4) | ((bytes[12] & 4) << 5),
                    bytes[8] | (bytes[11] << 1) | (bytes[14] << 3) | (bytes[13] & 0xf0),
                ]))?)
            }
            _ => return None,
        };
        if command == Command::Retry && key == 0 {
            return None;
        }
        Some(Self { key, command })
    }
}

use std::{
    io,
    sync::{
        Mutex,
        atomic::{AtomicU8, AtomicU32, AtomicU64, Ordering},
    },
};

#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Phase {
    Waiting,
    Connecting,
    Streaming,
    Recovering,
    Paused,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Reason {
    Selected,
    DeliveryPressure,
    RecoveringQuality,
    MediaLimit,
}

pub struct Control {
    active: Mutex<(u64, u32)>,
    preferences: AtomicU32,
    quality: AtomicU8,
    target_quality: AtomicU8,
    phase: AtomicU8,
    reason: AtomicU8,
    retry: AtomicU64,
}
impl Default for Control {
    fn default() -> Self {
        Self {
            active: Mutex::new((0, 0)),
            preferences: AtomicU32::new(Settings::default().encode()),
            quality: AtomicU8::new(1),
            target_quality: AtomicU8::new(1),
            phase: AtomicU8::new(0),
            reason: AtomicU8::new(0),
            retry: AtomicU64::new(0),
        }
    }
}
impl Control {
    pub fn settings(&self) -> Settings {
        Settings::decode(self.preferences.load(Ordering::Acquire))
            .expect("only validated settings are stored")
    }
    pub fn generation(&self) -> u64 {
        self.retry.load(Ordering::Acquire)
    }
    pub fn phase(&self, phase: Phase) {
        self.phase.store(phase as u8, Ordering::Release);
    }
    pub fn effective(&self, quality: Quality, reason: Reason) {
        self.target_quality
            .store(quality_code(quality), Ordering::Release);
        self.reason.store(reason as u8, Ordering::Release);
    }
    pub fn quality(&self) -> Quality {
        quality_from_code(self.target_quality.load(Ordering::Acquire)).expect("validated quality")
    }
    pub fn sent(&self, quality: Quality) {
        self.quality.store(quality_code(quality), Ordering::Release);
    }
    pub fn bind(&self, key: u64, load: impl FnOnce() -> Settings) {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if key != 0 && active.0 != key {
            self.preferences.store(load().encode(), Ordering::Release);
            self.target_quality.store(1, Ordering::Release);
            self.quality.store(1, Ordering::Release);
            self.reason.store(0, Ordering::Release);
            *active = (key, active.1.wrapping_add(1));
        }
    }
    /// Persistence and binding are serialized here, outside the audio path.
    pub fn handle(
        &self,
        request: Request,
        save: impl FnOnce(u64, Settings) -> io::Result<()>,
    ) -> [u8; 32] {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut status = 0;
        if active.0 == 0 {
            status = 4;
        } else if (request.key != 0 && request.key != active.0)
            || (request.key == 0 && request.command != Command::Get)
        {
            status = 3;
        } else {
            match request.command {
                Command::Get => (),
                Command::Retry => {
                    self.retry.fetch_add(1, Ordering::AcqRel);
                }
                Command::Set(settings) => {
                    if Settings::decode(settings.encode()) != Some(settings) {
                        status = 1;
                    } else if save(active.0, settings).is_ok() {
                        let old = self.settings();
                        let latency_changed = old.latency != settings.latency
                            || old.rate != settings.rate
                            || old.codec != settings.codec;
                        self.preferences.store(settings.encode(), Ordering::Release);
                        if latency_changed {
                            self.retry.fetch_add(1, Ordering::AcqRel);
                        }
                        active.1 = active.1.wrapping_add(1);
                    } else {
                        status = 2;
                    }
                }
            }
        }
        let settings = self.settings();
        let mut reply = [0; 32];
        reply[..4].copy_from_slice(b"OLDR");
        reply[4] = 4;
        reply[5] = status;
        reply[6] = settings.mode as u8;
        reply[7] = settings.latency as u8;
        reply[8] = u8::from(settings.enabled);
        reply[9] = self.quality.load(Ordering::Acquire);
        reply[10] = self.phase.load(Ordering::Acquire);
        reply[11] = self.reason.load(Ordering::Acquire);
        reply[12] = settings.depth;
        reply[13] = settings.rate;
        reply[14] = settings.comparison;
        reply[15] = settings.codec;
        reply[28] = settings.bitpool;
        reply[29] = u8::from(settings.sbc_override);
        reply[16..24].copy_from_slice(&active.0.to_le_bytes());
        reply[24..28].copy_from_slice(&active.1.to_le_bytes());
        reply
    }
}
