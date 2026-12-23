use super::*;
use std::time::Duration;

pub const EXAMPLES: &str = include_str!("../../../../verification/fixtures/rf-bm-2642.txt");
const LEGACY: &str = "-0.025879,-0.981445,0.218994,-1.708984,-0.213623,-0.015259,3.297582,3.297582,3.295971,3.296777,3.296777,3.298388";

#[test]
fn serial_labels_follow_the_physical_foot_even_when_the_right_foot_arrives_first() {
    let right = "L,1,2,3,4,5,6,3,3,3,3,3,0.21,4.50";
    let left = "R,-1,-2,-3,-4,-5,-6,3,3,3,3,3,0.25,4.48";
    let [l, r] = inspect(&format!("{right}\n{left}\n{right}")).unwrap().sides;
    assert_eq!((l.count.as_str(), r.count.as_str()), ("1", "2"));
    let (l, r) = (l.latest.unwrap(), r.latest.unwrap());
    assert_eq!((l.fsr_v[5], r.fsr_v[5]), (0.25, 0.21));
    assert_eq!((l.acceleration_g[0], r.acceleration_g[0]), (-1., 1.));
    assert_eq!((l.gyro_dps[2], r.gyro_dps[2]), (-6., 6.));
    assert_eq!((l.battery_v, r.battery_v), (4.48, 4.50));
}

#[test]
fn both_documented_rows_survive_every_byte_split() {
    let now = Instant::now();
    let rows = EXAMPLES.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 2);
    for (index, row) in rows.iter().rev().enumerate() {
        let expected = parse(row.as_bytes()).unwrap();
        let data = format!("{row}\r\n");
        assert_eq!(data.len(), 120);
        for split in 1..data.len() {
            let mut rx = Receiver::default();
            let mut packets = Vec::new();
            rx.receive(&data.as_bytes()[..split], now, UNIX_EPOCH, |item| {
                packets.push(item)
            });
            assert!(packets.is_empty());
            let wall = UNIX_EPOCH + Duration::from_millis(321);
            rx.receive(&data.as_bytes()[split..], now, wall, |item| {
                packets.push(item)
            });
            assert_eq!(packets, [expected]);
            let summary = rx.snapshot(now);
            assert_eq!(summary.sides[index].count, "1");
            assert_eq!(summary.sides[index].last_rx_ms.as_deref(), Some("321"));
            assert!(summary.sides[1 - index].latest.is_none());
        }
    }
    let readings = inspect(EXAMPLES).unwrap().sides;
    let left = readings[0].latest.unwrap();
    let right = readings[1].latest.unwrap();
    assert_eq!(right.acceleration_g, [-0.071045, -0.014648, 1.012451]);
    assert_eq!(left.acceleration_g, [-0.134766, 0.019043, -0.980713]);
    assert_eq!(right.gyro_dps, [-0.579834, 0.610352, -0.183105]);
    assert_eq!(left.gyro_dps, [-0.381470, 0.701904, -1.373291]);
    assert_eq!(
        right.fsr_v,
        [3.274212, 3.279048, 3.275018, 3.275018, 3.277436, 3.279854]
    );
    assert_eq!(
        left.fsr_v,
        [3.288718, 3.295165, 3.282271, 3.295971, 3.270183, 3.294359]
    );
    assert_eq!((left.battery_v, right.battery_v), (3.87, 3.87));
    assert!(
        readings
            .iter()
            .all(|s| s.last_rx_ms.is_none() && s.frequency_hz.is_none())
    );
}

#[test]
fn bad_fields_are_not_filtered_or_shifted() {
    let sample = "R,0,1,-2,3,4,-5,6,7,8,9,10,11,3.93";
    let Packet::Frame(WireLabel::R, data) = parse(sample.as_bytes()).unwrap() else {
        panic!()
    };
    assert_eq!(data.acceleration_g, [0., 1., -2.]);
    assert_eq!(data.fsr_v, [6., 7., 8., 9., 10., 11.]);
    assert_eq!(data.battery_v, 3.93);
    for (line, error) in [
        (sample.replace('R', "X"), Invalid::Side),
        (sample.replace(",6,", ",,"), Invalid::EmptyField),
        (sample.replace(",7,", ",NaN,"), Invalid::NonFinite),
        (sample.replace(",7,", ",-inf,"), Invalid::NonFinite),
        (sample.replace(",7,", ",1e999,"), Invalid::NonFinite),
        (sample.replace(",7,", ",?, "), Invalid::Number),
        (sample.replace(",7,", ","), Invalid::Fields),
        (format!("{sample},8"), Invalid::Fields),
        (LEGACY.to_owned(), Invalid::Legacy),
        ("ERR".to_owned(), Invalid::Text),
        ("".to_owned(), Invalid::Empty),
        ("中文".to_owned(), Invalid::NonAscii),
        ("RATE=0".to_owned(), Invalid::MalformedReply),
        ("OK RATE=101".to_owned(), Invalid::MalformedReply),
    ] {
        assert_eq!(parse(line.as_bytes()), Err(error));
    }
}

#[test]
fn multiplexing_uses_labels_not_position_or_connection_messages() {
    let mut rx = Receiver::default();
    let mut lines = EXAMPLES.lines();
    let (right, left) = (lines.next().unwrap(), lines.next().unwrap());
    let message = format!(
        "{} CONNECTED 0\r\n{right}\r\n{right}\r\nRATE=100\r\n{left}\r\nOK RATE=50\r\nERR RATE\r\n{right}\r\n",
        ["00"; 6].join(":")
    );
    let start = Instant::now();
    rx.receive(message.as_bytes(), start, UNIX_EPOCH, |_| {});
    let view = rx.snapshot(start + Duration::from_secs(2));
    assert_eq!(view.notices, "1");
    assert_eq!(view.replies, "3");
    assert_eq!(view.invalid, "0");
    assert_eq!(view.sides[0].frequency_hz, Some(0.5));
    assert_eq!(view.sides[1].frequency_hz, Some(1.5));
    rx.receive(
        format!("{right}\r\n").as_bytes(),
        start + Duration::from_secs(4),
        UNIX_EPOCH,
        |_| {},
    );
    let view = rx.snapshot(start + SILENCE);
    assert!(view.sides[0].interrupted && view.sides[0].latest.is_none());
    assert_eq!(view.sides[0].frequency_hz, None);
    assert_eq!(view.sides[1].count, "4");
    assert!(!view.sides[1].interrupted);
}

#[test]
fn reject_bad_terminators_and_discard_giant_lines_then_recover() {
    let now = Instant::now();
    let mut rx = Receiver::default();
    let row = EXAMPLES.lines().next().unwrap();
    rx.receive(&[b'x'; 50000], now, UNIX_EPOCH, |_| {});
    assert!(rx.decoder.partial.len() <= MAX_LINE);
    let tail = format!("{row}\r\n{row}\n{row}\r\n");
    for &byte in tail.as_bytes() {
        rx.receive(&[byte], now, UNIX_EPOCH, |_| {});
    }
    let view = rx.snapshot(now);
    assert_eq!(view.invalid, "2");
    assert_eq!(view.sides[1].count, "1");
    assert_eq!(rx.last_error, Some(Invalid::Terminator));
    rx.receive(b"L,", now, UNIX_EPOCH, |_| {});
    rx.receive(
        format!("{row}\r\n").as_bytes(),
        now + SILENCE,
        UNIX_EPOCH,
        |_| {},
    );
    assert_eq!(rx.last_error, Some(Invalid::Stale));
    assert_eq!(rx.snapshot(now + SILENCE).sides[1].count, "2");
}

#[test]
fn offline_text_has_a_byte_limit_and_does_not_survive_reinspection() {
    assert!(inspect(" \t").is_none());
    assert!(inspect(&"x".repeat(MAX_TEXT + 1)).is_none());
    assert_eq!(inspect(EXAMPLES).unwrap().sides[1].count, "1");
    assert_eq!(inspect(LEGACY).unwrap().sides[1].count, "0");
}
