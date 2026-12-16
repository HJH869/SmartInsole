//! Local diagnostic files. No trial store, interpretation or device address.
use std::{
    fmt::Write as _,
    io::{self, Read},
    path::{Path, PathBuf},
    time::Instant,
};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    fs,
    io::{AsyncWriteExt, BufWriter},
};
use uuid::Uuid;

use super::types::{Arrival, Fault, Feature, Receipt, Recording, Result, Side};
use crate::preview::SILENCE;

#[cfg(test)]
mod tests;

pub struct Source {
    pub host: Uuid,
    pub origin: Instant,
    pub device: Uuid,
    pub epoch: Uuid,
    pub subscription: Uuid,
    pub feature: Feature,
    pub side: Side,
}

pub struct Capture {
    source: Source,
    id: Uuid,
    path: PathBuf,
    writer: BufWriter<fs::File>,
    hash: Sha256,
    records: u64,
    notices: u64,
    bytes: u64,
    step: u8,
    segment: [bool; 13],
    last_nonempty: Instant,
    last_record: Instant,
    silent_intervals: u64,
    out_of_order: bool,
}

fn version(label: &str) -> Result<&str> {
    let label = label.trim();
    if label.is_empty() {
        return Ok("未知");
    }
    if label.chars().count() > 32
        || label
            .chars()
            .any(|c| !c.is_alphanumeric() && !" ._+-".contains(c))
        || (label.replace(['-', ' '], "").len() == 12
            && label
                .chars()
                .all(|c| c.is_ascii_hexdigit() || "- ".contains(c)))
    {
        return Err(Fault::Metadata);
    }
    Ok(label)
}

pub fn checked_directory(root: &Path) -> Result<()> {
    let meta = std::fs::symlink_metadata(root).map_err(|_| Fault::Storage)?;
    if !meta.is_dir() || meta.is_symlink() {
        return Err(Fault::Storage);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return Err(Fault::Storage);
        }
    }
    Ok(())
}

impl Capture {
    pub async fn begin(
        root: &Path,
        source: Source,
        hardware: &str,
        firmware: &str,
        time: Arrival,
    ) -> Result<Self> {
        let hardware = version(hardware)?;
        let firmware = version(firmware)?;
        fs::create_dir_all(root).await.map_err(|_| Fault::Storage)?;
        checked_directory(root)?;
        let id = Uuid::new_v4();
        let path = root.join(format!("T04-{id}.partial"));
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .await
            .map_err(|_| Fault::Storage)?;
        let mut capture = Self {
            source,
            id,
            path,
            writer: BufWriter::with_capacity(32768, file),
            hash: Sha256::new(),
            records: 0,
            notices: 0,
            bytes: 0,
            step: 0,
            segment: [false; 13],
            last_nonempty: time.at,
            last_record: time.at,
            silent_intervals: 0,
            out_of_order: false,
        };
        let s = &capture.source;
        let header = json!({
            "type": "header", "schema": "smartsole.ble.diagnostic.v1",
            "appVersion": env!("CARGO_PKG_VERSION"), "sampleId": id,
            "hostSession": s.host, "sourceId": s.device, "connectionEpoch": s.epoch,
            "subscriptionId": s.subscription, "transport": "BLE", "feature": s.feature,
            "tentativeSide": s.side, "sideVerified": false, "hardware": hardware, "firmware": firmware,
            "timebase": "host monotonic ns since app session and Unix ms at receipt",
            "pointOrder": "physical order only, channel mapping unknown"
        });
        capture.append(time, header).await?;
        capture
            .append(
                time,
                json!({"type":"marker", "action":"unloaded", "step":0}),
            )
            .await?;
        capture.flush().await?;
        Ok(capture)
    }

    async fn append(&mut self, time: Arrival, mut event: Value) -> Result<()> {
        if time.at < self.last_record {
            event["outOfOrder"] = true.into();
            self.out_of_order = true;
        }
        self.last_record = self.last_record.max(time.at);
        event["recordNo"] = (self.records + 1).to_string().into();
        event["rxNs"] = time
            .at
            .duration_since(self.source.origin)
            .as_nanos()
            .to_string()
            .into();
        event["unixMs"] = time.unix_ms().into();
        let mut line = serde_json::to_vec(&event).map_err(|_| Fault::Storage)?;
        line.push(b'\n');
        self.writer
            .write_all(&line)
            .await
            .map_err(|_| Fault::Storage)?;
        self.hash.update(&line);
        self.records += 1;
        Ok(())
    }

    pub fn status(&self) -> Recording {
        Recording {
            id: self.id,
            step: self.step,
            notifications: self.notices.to_string(),
            bytes: self.bytes.to_string(),
            segment_has_bytes: self.segment[self.step as usize],
        }
    }

    pub async fn notification(&mut self, time: Arrival, sequence: u64, bytes: &[u8]) -> Result<()> {
        let mut hex = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            write!(hex, "{b:02X}").unwrap();
        }
        let mut row = json!({
            "type":"notification", "subscriptionSeq":sequence.to_string(),
            "length":bytes.len(), "hex":hex, "step":self.step,
        });
        if !bytes.is_empty() {
            let gap = time.at.duration_since(self.last_nonempty);
            if gap >= SILENCE {
                row["silenceNs"] = gap.as_nanos().to_string().into();
                self.silent_intervals += 1;
            }
            self.last_nonempty = self.last_nonempty.max(time.at);
        }
        self.append(time, row).await?;
        self.segment[self.step as usize] |= !bytes.is_empty();
        self.notices += 1;
        self.bytes += bytes.len() as u64;
        Ok(())
    }

    pub async fn mark(&mut self, id: Uuid, step: u8, time: Arrival) -> Result<()> {
        if id != self.id || step != self.step + 1 || step > 12 || !self.segment[self.step as usize]
        {
            return Err(Fault::BadMarker);
        }
        let action = if step.is_multiple_of(2) {
            "release"
        } else {
            "press"
        };
        self.append(
            time,
            json!({
                "type":"marker", "action":action, "step":step, "physicalPoint": step.div_ceil(2)
            }),
        )
        .await?;
        self.flush().await?;
        self.step = step;
        Ok(())
    }

    pub async fn flush(&mut self) -> Result<()> {
        self.writer.flush().await.map_err(|_| Fault::Storage)
    }

    pub async fn finish(mut self, time: Arrival, error: Option<Fault>) -> Receipt {
        self.out_of_order |= time.at < self.last_record;
        if time.at.duration_since(self.last_nonempty) >= SILENCE {
            self.silent_intervals += 1;
        }
        let complete = error.is_none()
            && self.silent_intervals == 0
            && !self.out_of_order
            && self.segment.iter().all(|filled| *filled);
        let detail = match error {
            Some(e) => e.message(),
            None if complete => "空载及六次按下、松开均有通知，实物对应关系待核验。",
            None if self.bytes == 0 => "未收到非空通知，请核对特征后重新留样。",
            None if self.out_of_order => "主机时间顺序异常，原始通知已保留，请复核顺序并重新留样。",
            None if self.silent_intervals > 0 => {
                "存在至少 5 秒没有非空通知的区间，请检查连接后重新留样。"
            }
            None => "已保留短片段。缺少完整的六点操作或操作后的通知。",
        };
        let mut receipt = Receipt {
            id: self.id,
            side: self.source.side,
            source: self.source.device,
            epoch: self.source.epoch,
            file: format!("T04-{}.partial", self.id),
            notifications: self.notices.to_string(),
            bytes: self.bytes.to_string(),
            marks: self.step + 1,
            complete: false,
            verified: false,
            detail,
        };
        let result = self.commit(time, complete, detail, error).await;
        match result {
            Ok(file) => {
                receipt.file = file;
                receipt.verified = true;
                receipt.complete = complete;
            }
            Err(fault) => receipt.detail = fault.message(),
        }
        receipt
    }

    async fn commit(
        mut self,
        time: Arrival,
        complete: bool,
        detail: &str,
        error: Option<Fault>,
    ) -> Result<String> {
        // Never retry a potentially partial write as if it were a complete row.
        if error == Some(Fault::Storage) {
            return Err(Fault::Storage);
        }
        self.append(time, json!({
            "type":"end", "notifications":self.notices.to_string(), "bytes":self.bytes.to_string(),
            "marks": self.step + 1, "segmentsWithBytes":self.segment,
            "allStepsRecorded": self.segment.iter().all(|present| *present),
            "silentIntervals": self.silent_intervals.to_string(), "outOfOrder": self.out_of_order,
            "complete": complete, "detail":detail,
        })).await?;
        self.flush().await?;
        self.writer
            .get_ref()
            .sync_all()
            .await
            .map_err(|_| Fault::Storage)?;
        drop(self.writer);
        let name = if complete {
            format!("T04-{}.jsonl", self.id)
        } else {
            format!("T04-{}.incomplete.jsonl", self.id)
        };
        let path = self.path;
        tokio::task::spawn_blocking(move || {
            checked_directory(path.parent().ok_or(Fault::Storage)?)?;
            verify_file(&path, self.hash)?;
            let destination = path.with_file_name(&name);
            if destination.try_exists().map_err(|_| Fault::Storage)? {
                return Err(Fault::Storage);
            }
            std::fs::rename(path, destination).map_err(|_| Fault::Storage)?;
            Ok(name)
        })
        .await
        .map_err(|_| Fault::Verify)?
    }
}

fn verify_file(path: &Path, hash: Sha256) -> Result<()> {
    let mut file = std::fs::File::open(path).map_err(|_| Fault::Verify)?;
    let mut check = Sha256::new();
    let mut buffer = [0; 32768];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => check.update(&buffer[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(Fault::Verify),
        }
    }
    if check.finalize() != hash.finalize() {
        return Err(Fault::Verify);
    }
    Ok(())
}
