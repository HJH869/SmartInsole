//! RF-BM-2642 host text protocol. One decoder per open port, never per read or foot.
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::preview::{SILENCE, is_notice};

#[cfg(test)]
mod tests;

const MAX_LINE: usize = 512;
pub const MAX_TEXT: usize = 65536;

// This RF-BM-2642 pair reports the opposite foot. Preserve the tag for raw evidence.
#[derive(Clone, Copy, Serialize, Debug, PartialEq, Eq)]
pub enum WireLabel {
    L,
    R,
}

impl WireLabel {
    pub fn foot(self) -> Side {
        match self {
            Self::L => Side::R,
            Self::R => Side::L,
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum Side {
    L,
    R,
}

impl Side {
    pub fn index(self) -> usize {
        match self {
            Self::L => 0,
            Self::R => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measurements {
    acceleration_g: [f64; 3],
    gyro_dps: [f64; 3],
    fsr_v: [f64; 6],
    battery_v: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reply {
    Rate(u8),
    Accepted(u8),
    Rejected,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Packet {
    Frame(WireLabel, Measurements),
    Control(Reply),
    Notice,
    Bad(Invalid),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Invalid {
    Empty,
    Terminator,
    Length,
    NonAscii,
    Text,
    Fields,
    EmptyField,
    Side,
    Number,
    NonFinite,
    Legacy,
    Stale,
    MalformedReply,
}

impl Invalid {
    pub fn description(self) -> &'static str {
        match self {
            Self::Empty => "空行",
            Self::Terminator => "行尾不是 CRLF",
            Self::Length => "行过长",
            Self::NonAscii => "非 ASCII 字节",
            Self::Text => "未知提示或文本",
            Self::Fields => "字段数不等于 14",
            Self::EmptyField => "存在空字段",
            Self::Side => "足侧须为 L 或 R",
            Self::Number => "数值格式错误",
            Self::NonFinite => "存在非有限值",
            Self::Legacy => "无足侧的旧版 12 字段行",
            Self::Stale => "静默后丢弃未完成行",
            Self::MalformedReply => "采样率回复格式错误",
        }
    }
}

fn parse_rate(value: &str) -> Option<u8> {
    if !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|n| (1..=100).contains(n))
}

fn parse(line: &[u8]) -> Result<Packet, Invalid> {
    if line.is_empty() {
        return Err(Invalid::Empty);
    }
    if !line.is_ascii() {
        return Err(Invalid::NonAscii);
    }
    if is_notice(line) {
        return Ok(Packet::Notice);
    }
    let text = std::str::from_utf8(line).map_err(|_| Invalid::NonAscii)?;
    if text == "ERR RATE" {
        return Ok(Packet::Control(Reply::Rejected));
    }
    if let Some(value) = text.strip_prefix("OK RATE=") {
        return Ok(Packet::Control(Reply::Accepted(
            parse_rate(value).ok_or(Invalid::MalformedReply)?,
        )));
    }
    if let Some(value) = text.strip_prefix("RATE=") {
        return Ok(Packet::Control(Reply::Rate(
            parse_rate(value).ok_or(Invalid::MalformedReply)?,
        )));
    }
    if !text.contains(',') {
        return Err(Invalid::Text);
    }
    let mut fields = text.split(',');
    let tag = fields.next().unwrap_or_default();
    let count = fields.clone().count();
    if count == 11 && tag.parse::<f64>().is_ok() {
        return Err(Invalid::Legacy);
    }
    if count != 13 {
        return Err(Invalid::Fields);
    }
    let label = match tag {
        "L" => WireLabel::L,
        "R" => WireLabel::R,
        _ => return Err(Invalid::Side),
    };
    let mut values = [0.0; 13];
    for (dest, field) in values.iter_mut().zip(fields) {
        if field.is_empty() {
            return Err(Invalid::EmptyField);
        }
        *dest = field.parse::<f64>().map_err(|_| Invalid::Number)?;
        if !dest.is_finite() {
            return Err(Invalid::NonFinite);
        }
    }
    let [ax, ay, az, gx, gy, gz, f0, f1, f2, f3, f4, f5, battery_v] = values;
    Ok(Packet::Frame(
        label,
        Measurements {
            acceleration_g: [ax, ay, az],
            gyro_dps: [gx, gy, gz],
            fsr_v: [f0, f1, f2, f3, f4, f5],
            battery_v,
        },
    ))
}

#[derive(Default)]
struct Decoder {
    partial: Vec<u8>,
    discarding: bool,
    last: Option<Instant>,
}

impl Decoder {
    fn push(&mut self, data: &[u8], now: Instant, mut accept: impl FnMut(Packet, usize)) {
        if self.last.is_some_and(|t| now.duration_since(t) >= SILENCE)
            && (!self.partial.is_empty() || self.discarding)
        {
            self.partial.clear();
            self.discarding = false;
            accept(Packet::Bad(Invalid::Stale), 0);
        }
        self.last = Some(now);
        for (index, &byte) in data.iter().enumerate() {
            if byte == b'\n' {
                if !self.discarding {
                    let parsed = self
                        .partial
                        .strip_suffix(b"\r")
                        .ok_or(Invalid::Terminator)
                        .and_then(parse);
                    accept(parsed.unwrap_or_else(Packet::Bad), index + 1);
                }
                self.partial.clear();
                self.discarding = false;
            } else if !self.discarding {
                if self.partial.len() >= MAX_LINE {
                    self.partial.clear();
                    self.discarding = true;
                    accept(Packet::Bad(Invalid::Length), index + 1);
                } else {
                    self.partial.push(byte);
                }
            }
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub count: String,
    pub latest: Option<Measurements>,
    pub last_rx_ms: Option<String>,
    pub interrupted: bool,
    pub frequency_hz: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub sides: [Reading; 2],
    pub invalid: String,
    pub last_error: Option<&'static str>,
    pub notices: String,
    pub replies: String,
}

#[derive(Default)]
struct Foot {
    count: u64,
    latest: Option<Measurements>,
    received: Option<(Instant, SystemTime)>,
    window_start: Option<Instant>,
    window_count: u64,
    hz: Option<f64>,
}

impl Foot {
    fn add(&mut self, value: Measurements, time: Instant, wall: SystemTime) {
        if self
            .received
            .is_some_and(|(t, _)| time.duration_since(t) >= SILENCE)
        {
            self.window_start = None;
            self.window_count = 0;
            self.hz = None;
        }
        self.count += 1;
        self.latest = Some(value);
        self.received = Some((time, wall));
        self.window_start.get_or_insert(time);
        self.window_count += 1;
    }

    fn reading(&mut self, now: Instant) -> Reading {
        let interrupted = self
            .received
            .is_some_and(|(t, _)| now.duration_since(t) >= SILENCE);
        if let Some(start) = self.window_start {
            let seconds = now.duration_since(start).as_secs_f64();
            if seconds >= 2.0 {
                self.hz = Some(self.window_count as f64 / seconds);
                self.window_start = Some(now);
                self.window_count = 0;
            }
        }
        Reading {
            count: self.count.to_string(),
            latest: self.latest.filter(|_| !interrupted),
            last_rx_ms: self.received.map(|(_, t)| {
                t.duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis()
                    .to_string()
            }),
            interrupted,
            frequency_hz: self.hz.filter(|_| !interrupted),
        }
    }
}

#[derive(Default)]
pub struct Receiver {
    decoder: Decoder,
    sides: [Foot; 2],
    invalid: u64,
    last_error: Option<Invalid>,
    replies: u64,
    notices: u64,
}

impl Receiver {
    pub fn has_partial_line(&self) -> bool {
        !self.decoder.partial.is_empty()
    }

    pub fn last_input(&self) -> Option<Instant> {
        self.decoder.last
    }

    pub fn last_frames(&self) -> [Option<Instant>; 2] {
        self.sides.each_ref().map(|f| f.received.map(|(at, _)| at))
    }

    pub fn receive(
        &mut self,
        bytes: &[u8],
        now: Instant,
        wall: SystemTime,
        mut on_line: impl FnMut(Packet),
    ) {
        self.receive_indexed(bytes, now, wall, |packet, _| on_line(packet));
    }

    // For valid rows, end is the exclusive offset of the terminator in this
    // read. Earlier bytes can belong to any number of previous reads.
    pub fn receive_indexed(
        &mut self,
        bytes: &[u8],
        now: Instant,
        wall: SystemTime,
        mut on_line: impl FnMut(Packet, usize),
    ) {
        self.decoder.push(bytes, now, |packet, end| {
            match packet {
                Packet::Frame(label, value) => {
                    self.sides[label.foot().index()].add(value, now, wall)
                }
                Packet::Notice => self.notices += 1,
                Packet::Control(_) => self.replies += 1,
                Packet::Bad(reason) => {
                    self.invalid += 1;
                    self.last_error = Some(reason);
                }
            }
            on_line(packet, end);
        });
    }

    pub fn snapshot(&mut self, now: Instant) -> Summary {
        Summary {
            sides: self.sides.each_mut().map(|f| f.reading(now)),
            invalid: self.invalid.to_string(),
            last_error: self.last_error.map(Invalid::description),
            notices: self.notices.to_string(),
            replies: self.replies.to_string(),
        }
    }
}

/// A paste is editor text, not a serial byte capture. It has no observed clocks.
pub fn inspect(text: &str) -> Option<Summary> {
    if text.len() > MAX_TEXT || text.trim().is_empty() {
        return None;
    }
    let mut rx = Receiver::default();
    let now = Instant::now();
    for line in text.lines() {
        rx.receive(line.as_bytes(), now, UNIX_EPOCH, |_| {});
        rx.receive(b"\r\n", now, UNIX_EPOCH, |_| {});
    }
    let mut summary = rx.snapshot(now);
    for reading in &mut summary.sides {
        reading.last_rx_ms = None;
    }
    Some(summary)
}
