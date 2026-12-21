//! Local diagnostic files. No trial store, interpretation or device address.
use crate::diagnostics::{Failure, Journal, hex, version};
use serde_json::json;
use std::{path::Path, time::Instant};
use uuid::Uuid;

use super::types::{Arrival, Fault, Feature, Receipt, Recording, Result, Side};
use crate::preview::SILENCE;

impl From<Failure> for Fault {
    fn from(f: Failure) -> Self {
        match f {
            Failure::Metadata => Fault::Metadata,
            Failure::Storage => Fault::Storage,
            Failure::Verify => Fault::Verify,
        }
    }
}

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
    file: Journal,
    notices: u64,
    bytes: u64,
    step: u8,
    segment: [bool; 13],
    last_nonempty: Instant,
    silent_intervals: u64,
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
        let id = Uuid::new_v4();
        let file = Journal::create(root, &format!("T04-{id}"), source.origin).await?;
        let mut capture = Self {
            source,
            id,
            file,
            notices: 0,
            bytes: 0,
            step: 0,
            segment: [false; 13],
            last_nonempty: time.at,
            silent_intervals: 0,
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
        capture.file.append(time, header).await?;
        capture
            .file
            .append(
                time,
                json!({"type":"marker", "action":"unloaded", "step":0}),
            )
            .await?;
        capture.flush().await?;
        Ok(capture)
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
        let mut row = json!({
            "type":"notification", "subscriptionSeq":sequence.to_string(),
            "length":bytes.len(), "hex":hex(bytes), "step":self.step,
        });
        if !bytes.is_empty() {
            let gap = time.at.duration_since(self.last_nonempty);
            if gap >= SILENCE {
                row["silenceNs"] = gap.as_nanos().to_string().into();
                self.silent_intervals += 1;
            }
            self.last_nonempty = self.last_nonempty.max(time.at);
        }
        self.file.append(time, row).await?;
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
        self.file
            .append(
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
        Ok(self.file.flush().await?)
    }

    pub async fn finish(mut self, time: Arrival, error: Option<Fault>) -> Receipt {
        let out_of_order = self.file.out_of_order(time);
        if time.at.duration_since(self.last_nonempty) >= SILENCE {
            self.silent_intervals += 1;
        }
        let complete = error.is_none()
            && self.silent_intervals == 0
            && !out_of_order
            && self.segment.iter().all(|filled| *filled);
        let detail = match error {
            Some(e) => e.message(),
            None if complete => "空载及六次按下、松开均有通知，实物对应关系待核验。",
            None if self.bytes == 0 => "未收到非空通知，请核对特征后重新留样。",
            None if out_of_order => "主机时间顺序异常，原始通知已保留，请复核顺序并重新留样。",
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
        self.file.append(time, json!({
            "type":"end", "notifications":self.notices.to_string(), "bytes":self.bytes.to_string(),
            "marks": self.step + 1, "segmentsWithBytes":self.segment,
            "allStepsRecorded": self.segment.iter().all(|present| *present),
            "silentIntervals": self.silent_intervals.to_string(), "outOfOrder": self.file.out_of_order(time),
            "complete": complete, "detail":detail,
        })).await?;
        Ok(self.file.publish(complete).await?)
    }
}
