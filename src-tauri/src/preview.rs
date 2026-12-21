//! Diagnostic transport observations only. Never assign a foot, frame or sampling rate here.
use std::{
    collections::VecDeque,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

const HISTORY: usize = 24;
const DISPLAY_BYTES: usize = 256;
const NOTICE_LIMIT: usize = 96;
pub const SILENCE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Fragment,
    Notice,
    Unverified,
    Mixed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    number: String,
    rx_ns: String,
    unix_ms: String,
    length: usize,
    kind: Kind,
    bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Signal {
    Waiting,
    NoPayload,
    Unverified,
    Interrupted,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub visible: bool,
    pub signal: Signal,
    pub blocks: VecDeque<Block>,
    pub total_blocks: String,
    pub total_bytes: String,
    pub notices: String,
    pub last_rx_ms: Option<String>,
}

/// Only the receiver's documented status lines are recognized. A short tail may
/// span multiple reads. An overlong line is never reinterpreted by its suffix.
#[derive(Default)]
struct Notices {
    line: Vec<u8>,
    overlong: bool,
    count: u64,
}

pub(crate) fn is_notice(line: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(line) else {
        return false;
    };
    let text = text.trim();
    let (device, suffix) = if let Some(rest) = text.strip_prefix("BLE:") {
        (rest.trim_start(), " CONNECTED 0* => 1")
    } else {
        (text, " CONNECTED 0")
    };
    let Some(address) = device.strip_suffix(suffix) else {
        return false;
    };
    address.len() == 17
        && address
            .split(':')
            .all(|pair| pair.len() == 2 && pair.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

impl Notices {
    fn observe(&mut self, bytes: &[u8]) -> Kind {
        let before = self.count;
        let mut other = false;
        for &byte in bytes {
            if matches!(byte, b'\n' | b'\r') {
                if !self.overlong && is_notice(&self.line) {
                    self.count += 1;
                } else if self.overlong || !self.line.is_empty() {
                    other = true;
                }
                self.line.clear();
                self.overlong = false;
            } else if self.line.len() < NOTICE_LIMIT {
                self.line.push(byte);
            } else {
                self.overlong = true;
            }
        }
        // Binary/long input need not have a line terminator.
        other |= self.overlong || self.line.iter().any(|b| !b.is_ascii() || *b == b',');
        match (self.count != before, other) {
            (true, true) => Kind::Mixed,
            (true, false) => Kind::Notice,
            (false, true) => Kind::Unverified,
            _ => Kind::Fragment,
        }
    }
}

pub struct Observer {
    start: Instant,
    last_rx: Instant,
    last_payload: Option<Instant>,
    last_rx_ms: Option<String>,
    blocks: VecDeque<Block>,
    notices: Notices,
    total_blocks: u64,
    total_bytes: u64,
    visible: bool,
}

impl Observer {
    pub fn new(start: Instant) -> Self {
        Self {
            start,
            last_rx: start,
            last_payload: None,
            last_rx_ms: None,
            blocks: VecDeque::new(),
            notices: Notices::default(),
            total_blocks: 0,
            total_bytes: 0,
            visible: true,
        }
    }

    pub fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        if !visible {
            self.blocks.clear();
        }
    }

    pub fn receive(&mut self, bytes: &[u8], now: Instant, wall: SystemTime) {
        if bytes.is_empty() {
            return;
        }
        if now.duration_since(self.last_rx) >= SILENCE {
            self.notices.line.clear();
            self.notices.overlong = false;
        }
        self.last_rx = now;
        let kind = self.notices.observe(bytes);
        self.record(bytes, now, wall, kind);
    }

    pub fn notification(&mut self, bytes: &[u8], now: Instant, wall: SystemTime) {
        self.record(bytes, now, wall, Kind::Unverified);
    }

    fn record(&mut self, bytes: &[u8], now: Instant, wall: SystemTime, kind: Kind) {
        if !bytes.is_empty() && matches!(kind, Kind::Unverified | Kind::Mixed) {
            self.last_payload = Some(now);
        }
        let unix_ms = wall
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .to_string();
        self.total_blocks += 1;
        self.total_bytes += bytes.len() as u64;
        self.last_rx_ms = Some(unix_ms.clone());
        if !self.visible {
            return;
        }
        if self.blocks.len() == HISTORY {
            self.blocks.pop_back();
        }
        self.blocks.push_front(Block {
            number: self.total_blocks.to_string(),
            rx_ns: now.duration_since(self.start).as_nanos().to_string(),
            unix_ms,
            length: bytes.len(),
            kind,
            bytes: bytes[..bytes.len().min(DISPLAY_BYTES)].to_vec(),
        });
    }

    pub fn signal(&self, now: Instant) -> Signal {
        match self.last_payload {
            Some(t) if now.duration_since(t) >= SILENCE => Signal::Interrupted,
            Some(_) => Signal::Unverified,
            None if now.duration_since(self.start) >= SILENCE => Signal::NoPayload,
            None => Signal::Waiting,
        }
    }

    pub fn snapshot(&self, now: Instant) -> Preview {
        Preview {
            visible: self.visible,
            signal: self.signal(now),
            blocks: self.blocks.clone(),
            total_blocks: self.total_blocks.to_string(),
            total_bytes: self.total_bytes.to_string(),
            notices: self.notices.count.to_string(),
            last_rx_ms: self.last_rx_ms.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Documented messages with an unassigned address, never a physical device.
    fn prompts() -> String {
        let id = ["00"; 6].join(":");
        format!("{id} CONNECTED 0\r\nBLE:{id} CONNECTED 0* => 1\r\n")
    }

    #[test]
    fn every_notice_split_preserves_read_boundaries_without_counting_a_payload() {
        let bytes = prompts();
        for split in 1..bytes.len() {
            let mut observer = Observer::new(Instant::now());
            for part in [&bytes.as_bytes()[..split], &bytes.as_bytes()[split..]] {
                observer.receive(part, Instant::now(), UNIX_EPOCH);
            }
            let s = observer.snapshot(Instant::now() + SILENCE);
            assert_eq!(s.signal, Signal::NoPayload);
            assert_eq!(s.total_blocks, "2");
            assert_eq!(s.notices, "2");
            assert_eq!(s.blocks[1].length, split);
            assert_eq!(s.blocks[0].bytes, &bytes.as_bytes()[split..]);
        }
    }

    #[test]
    fn mixed_read_is_unverified_and_silence_never_becomes_a_frame_rate() {
        let start = Instant::now();
        let mut observer = Observer::new(start);
        assert_eq!(observer.snapshot(start).signal, Signal::Waiting);
        let rx = start + Duration::from_nanos(202);
        let bytes = format!("{}-0.025879,-0.981445,", prompts());
        observer.receive(
            bytes.as_bytes(),
            rx,
            UNIX_EPOCH + Duration::from_millis(123),
        );
        let s = observer.snapshot(rx);
        assert_eq!(s.signal, Signal::Unverified);
        assert_eq!(s.notices, "2");
        assert_eq!(s.blocks[0].kind, Kind::Mixed);
        assert_eq!(s.blocks[0].rx_ns, "202");
        assert_eq!(s.blocks[0].unix_ms, "123");
        observer.receive(prompts().as_bytes(), rx + SILENCE, UNIX_EPOCH);
        assert_eq!(observer.snapshot(rx + SILENCE).signal, Signal::Interrupted);
        assert_eq!(observer.snapshot(rx + SILENCE).notices, "4");
        assert_eq!(
            observer.snapshot(rx + SILENCE).blocks[1].bytes,
            bytes.as_bytes()
        );
    }

    #[test]
    fn display_memory_is_bounded_and_hidden_bytes_are_not_replayed() {
        let t = Instant::now();
        let mut observer = Observer::new(t);
        for _ in 0..HISTORY + 1 {
            observer.receive(&[255; 4096], t, UNIX_EPOCH);
        }
        let s = observer.snapshot(t);
        assert_eq!(s.blocks.len(), HISTORY);
        assert_eq!(s.blocks[0].bytes.len(), DISPLAY_BYTES);
        assert_eq!(s.blocks[0].length, 4096);
        assert_eq!(s.total_bytes, (4096 * (HISTORY + 1)).to_string());
        assert_eq!(s.blocks.back().unwrap().number, "2");
        assert!(observer.notices.line.len() <= NOTICE_LIMIT);
        observer.set_visible(false);
        observer.receive(b"not displayed\r\n", t, UNIX_EPOCH);
        assert!(observer.snapshot(t).blocks.is_empty());
        observer.set_visible(true);
        observer.receive(b"new read\r\n", t, UNIX_EPOCH);
        assert_eq!(observer.snapshot(t).blocks.len(), 1);
        assert_eq!(observer.snapshot(t).blocks[0].bytes, b"new read\r\n");
    }

    #[test]
    fn arbitrary_text_does_not_claim_a_connection() {
        for input in [
            "NOT CONNECTED 0\r\n",
            "BLE:unknown CONNECTED 0* => 1\r\n",
            "CONNECTED\r\n",
        ] {
            let mut classifier = Notices::default();
            assert_eq!(classifier.observe(input.as_bytes()), Kind::Unverified);
            assert_eq!(classifier.count, 0);
        }
    }
}
