use super::*;
use crate::ble::types::Mode;
use crate::diagnostics::verify_file;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::time::{Duration, UNIX_EPOCH};

fn source() -> Source {
    Source {
        host: Uuid::new_v4(),
        origin: Instant::now(),
        device: Uuid::new_v4(),
        epoch: Uuid::new_v4(),
        subscription: Uuid::new_v4(),
        side: Side::Right,
        feature: Feature {
            id: Uuid::new_v4(),
            service: Uuid::new_v4(),
            characteristic: Uuid::new_v4(),
            handle: 27,
            mode: Mode::Indicate,
        },
    }
}

fn read_back(root: &Path, receipt: &Receipt) -> Vec<Value> {
    let data = std::fs::read_to_string(root.join(&receipt.file)).unwrap();
    assert!(data.ends_with('\n'));
    data.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[tokio::test]
async fn full_sequence_preserves_every_notification_and_marker_in_one_file() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("独立留样");
    let identity = source();
    let service = identity.feature.service;
    let ch = identity.feature.characteristic;
    let epoch = identity.epoch;
    let origin = identity.origin;
    let stamp = |n: u64| Arrival {
        at: origin + Duration::from_nanos(n),
        wall: UNIX_EPOCH + Duration::from_millis(1800000000000 + n),
    };
    let mut sample = Capture::begin(&directory, identity, "4.0", "", stamp(0))
        .await
        .unwrap();
    let id = sample.status().id;
    let payload: Vec<u8> = (0..=255).cycle().take(512).collect();
    for segment in 0..=12u8 {
        let moment = u64::from(segment) * 3;
        if segment != 0 {
            sample.mark(id, segment, stamp(moment)).await.unwrap();
        }
        sample
            .notification(stamp(moment + 1), moment + 81, &payload)
            .await
            .unwrap();
        sample
            .notification(stamp(moment + 2), moment + 82, &[0, 13, 10, 255])
            .await
            .unwrap();
    }
    let receipt = sample.finish(stamp(40), None).await;
    assert!(receipt.complete && receipt.verified);
    assert_eq!(receipt.notifications, "26");
    assert_eq!(receipt.bytes, (13 * 516).to_string());
    assert_eq!(receipt.marks, 13);
    assert_eq!(directory.read_dir().unwrap().count(), 1);
    let lines = read_back(&directory, &receipt);
    // This writer fixture deliberately supplies non-contiguous stream numbers
    // (81, 82, 84, 85...). The bytes round-trip but a sequence audit must fail.
    let audit = crate::diagnostics::run_fixture(&directory, &receipt.file);
    assert_eq!(audit.status.code(), Some(1));
    assert!(audit.stdout.is_empty());
    assert_eq!(lines.len(), 41);
    assert_eq!(lines[0]["feature"]["service"], service.to_string());
    assert_eq!(lines[0]["feature"]["characteristic"], ch.to_string());
    assert_eq!(lines[0]["feature"]["mode"], "indicate");
    assert_eq!(lines[0]["connectionEpoch"], epoch.to_string());
    assert_eq!(lines[0]["tentativeSide"], "right");
    assert_eq!(lines[0]["sideVerified"], false);
    assert_eq!(lines[0]["firmware"], "未知");
    assert!(lines[0].get("address").is_none() && lines[0].get("deviceName").is_none());
    assert_eq!(lines[1]["action"], "unloaded");
    for (i, row) in lines.iter().enumerate() {
        assert_eq!(row["recordNo"], (i + 1).to_string());
        assert!(row["unixMs"].is_string() && row["rxNs"].is_string());
    }
    for segment in 0..=12usize {
        let i = 1 + segment * 3;
        assert_eq!(lines[i]["step"], segment);
        if segment > 0 {
            assert_eq!(
                lines[i]["action"],
                if segment.is_multiple_of(2) {
                    "release"
                } else {
                    "press"
                }
            );
            assert_eq!(lines[i]["physicalPoint"], segment.div_ceil(2));
        }
        let hex = lines[i + 1]["hex"].as_str().unwrap();
        assert_eq!(hex.len(), 1024);
        let restored: Vec<_> = (0..hex.len())
            .step_by(2)
            .map(|j| u8::from_str_radix(&hex[j..j + 2], 16).unwrap())
            .collect();
        assert_eq!(restored, payload);
        assert_eq!(lines[i + 1]["length"], 512);
        assert_eq!(lines[i + 1]["rxNs"], (segment * 3 + 1).to_string());
        assert_eq!(lines[i + 2]["hex"], "000D0AFF");
        assert_eq!(
            lines[i + 2]["subscriptionSeq"],
            (segment * 3 + 82).to_string()
        );
    }
    assert_eq!(lines[40]["allStepsRecorded"], true);
}

#[tokio::test]
async fn empty_duplicate_wrong_and_skipped_steps_cannot_complete_the_protocol() {
    let dir = tempfile::tempdir().unwrap();
    let mut sample = Capture::begin(dir.path(), source(), "", "", Arrival::now())
        .await
        .unwrap();
    let id = sample.status().id;
    sample.notification(Arrival::now(), 1, &[]).await.unwrap();
    assert_eq!(
        sample.mark(id, 1, Arrival::now()).await,
        Err(Fault::BadMarker)
    );
    sample.notification(Arrival::now(), 2, &[1]).await.unwrap();
    for (token, step) in [(id, 2), (id, 13), (Uuid::new_v4(), 1)] {
        assert_eq!(
            sample.mark(token, step, Arrival::now()).await,
            Err(Fault::BadMarker)
        );
    }
    sample.mark(id, 1, Arrival::now()).await.unwrap();
    assert_eq!(
        sample.mark(id, 1, Arrival::now()).await,
        Err(Fault::BadMarker)
    );
    let receipt = sample.finish(Arrival::now(), None).await;
    assert!(!receipt.complete && receipt.verified);
    assert!(receipt.file.ends_with(".incomplete.jsonl"));
    let rows = read_back(dir.path(), &receipt);
    let review = crate::diagnostics::check_fixture(dir.path(), &receipt.file, false);
    assert_eq!(review["state"], "INCOMPLETE");
    assert_eq!(rows[2]["length"], 0);
    assert_eq!(rows.last().unwrap()["allStepsRecorded"], false);
}

#[tokio::test]
async fn invalid_metadata_or_unwritable_directory_cannot_start_a_sample() {
    let root = tempfile::tempdir().unwrap();
    let file = root.path().join("not-a-directory");
    std::fs::write(&file, b"original").unwrap();
    assert!(matches!(
        Capture::begin(&file, source(), "", "", Arrival::now()).await,
        Err(Fault::Storage)
    ));
    assert_eq!(std::fs::read(file).unwrap(), b"original");
    for text in ["../trial", "a\nb", &["00"; 6].join(":"), &"a".repeat(33)] {
        assert!(matches!(
            Capture::begin(root.path(), source(), text, "", Arrival::now()).await,
            Err(Fault::Metadata)
        ));
    }
    assert_eq!(root.path().read_dir().unwrap().count(), 1);
}

#[tokio::test]
async fn corrupt_readback_and_write_errors_never_publish_success() {
    let root = tempfile::tempdir().unwrap();
    let sample = Capture::begin(root.path(), source(), "", "", Arrival::now())
        .await
        .unwrap();
    let output = sample.finish(Arrival::now(), Some(Fault::Storage)).await;
    assert!(!output.complete && !output.verified && output.file.ends_with(".partial"));
    let mut expected = Sha256::new();
    expected.update(b"unrelated");
    assert_eq!(
        verify_file(&root.path().join(output.file), expected).map_err(Fault::from),
        Err(Fault::Verify)
    );
}

#[tokio::test]
async fn silence_and_time_reversals_are_visible_even_with_all_markers() {
    let root = tempfile::tempdir().unwrap();
    for backwards in [false, true] {
        let mut current = Arrival::now();
        let mut sample = Capture::begin(root.path(), source(), "", "", current)
            .await
            .unwrap();
        let id = sample.status().id;
        for step in 0..=12 {
            if step > 0 {
                sample.mark(id, step, current).await.unwrap();
            }
            current.at += Duration::from_millis(100);
            sample
                .notification(current, step as u64 + 1, &[0])
                .await
                .unwrap();
        }
        if backwards {
            current.at -= Duration::from_millis(25);
        } else {
            current.at += SILENCE;
        }
        sample.notification(current, 14, &[255]).await.unwrap();
        let receipt = sample.finish(current, None).await;
        assert!(receipt.verified && !receipt.complete);
        let rows = read_back(root.path(), &receipt);
        let footer = rows.last().unwrap();
        assert_eq!(footer["allStepsRecorded"], true);
        assert_eq!(footer["complete"], false);
        assert_eq!(footer["outOfOrder"], backwards);
        assert_eq!(footer["silentIntervals"], if backwards { "0" } else { "1" });
        assert_eq!(rows[rows.len() - 2]["hex"], "FF");
    }
}
