use super::*;
use tokio::io::AsyncWriteExt;

pub(super) fn config() -> Config {
    serde_json::from_str(
        r#"{
        "baudRate":512000,"dataBits":"Eight","parity":"None","stopBits":"One","flowControl":"None"
    }"#,
    )
    .unwrap()
}

fn source() -> Port {
    Port {
        name: "offline".into(),
        description: "unit test input".into(),
    }
}

#[tokio::test]
async fn reader_and_commands_share_one_stream_and_reject_old_epoch() {
    let service = Arc::new(Service::new());
    let mut worker = service
        .begin(Uuid::new_v4(), source(), config())
        .unwrap()
        .unwrap();
    let epoch = worker.epoch;
    let (mut wire, mut port) = tokio::io::duplex(512);
    let owner = service.clone();
    let handle = tokio::spawn(async move {
        let result = worker.read(&owner, &mut port, |_| true).await;
        owner.finish(epoch, result);
    });
    let query = rate::Request::Query {
        side: protocol::Side::R,
        isolated: true,
    };
    assert!(matches!(
        service.dispatch(Uuid::new_v4(), query),
        Err(Fault::Stale)
    ));
    assert_eq!(
        service.dispatch(epoch, query).unwrap().await.unwrap(),
        Err(Fault::RateGuard)
    );
    let line = "R,0,0,1,1,2,3,1,2,3,4,5,6,3.80\r\n";
    wire.write_all(line.repeat(2).as_bytes()).await.unwrap();
    observe(&service, |p| p.total_blocks == "1").await;
    service
        .dispatch(epoch, query)
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    let mut read = [0; 7];
    time::timeout(Duration::from_secs(2), wire.read_exact(&mut read))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&read, b"RATE?\r\n");
    wire.write_all(b"RATE=5").await.unwrap();
    observe(&service, |p| p.total_blocks == "2").await;
    wire.write_all(b"0\r\n").await.unwrap();
    observe(&service, |p| p.total_blocks == "3").await;
    let status = serde_json::to_value(service.feed.latest.borrow().clone()).unwrap();
    assert_eq!(status["rate"]["confirmedHz"], 50);
    assert_eq!(status["readings"]["sides"][1]["count"], "2");
    let ticket = serde_json::from_value(status["rate"]["ticket"].clone()).unwrap();
    service
        .dispatch(
            epoch,
            rate::Request::Set {
                side: protocol::Side::R,
                isolated: true,
                hz: 100,
                ticket,
            },
        )
        .unwrap()
        .await
        .unwrap()
        .unwrap();
    let mut command = [0; 10];
    time::timeout(Duration::from_secs(2), wire.read_exact(&mut command))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(&command, b"RATE=100\r\n");
    wire.write_all(b"ERR RATE\r\n").await.unwrap();
    observe(&service, |p| p.total_blocks == "4").await;
    let status = serde_json::to_value(service.feed.latest.borrow().clone()).unwrap();
    assert_eq!(status["rate"]["state"], "rejected");
    service.shutdown();
    handle.await.unwrap();
    assert!(service.dispatch(epoch, query).is_err());
}

#[test]
fn settings_are_strict_and_validated_before_any_open() {
    let settings = config();
    assert_eq!(settings.validate(), Ok(()));
    assert_eq!(
        Config {
            baud_rate: 0,
            ..settings
        }
        .validate(),
        Err(Fault::Config)
    );
    assert_eq!(
        Config {
            data_bits: tokio_serial::DataBits::Five,
            stop_bits: tokio_serial::StopBits::Two,
            ..settings
        }
        .validate(),
        Err(Fault::Config)
    );
    let mut input = serde_json::to_value(settings).unwrap();
    input["side"] = "left".into();
    assert!(serde_json::from_value::<Config>(input).is_err());
}

#[test]
fn concurrent_open_and_stale_callbacks_cannot_take_over_a_reconnection() {
    let service = Service::new();
    let id = Uuid::new_v4();
    let begin = |request| service.begin(request, source(), config());
    let first = begin(id).unwrap().unwrap();
    assert!(begin(id).unwrap().is_none());
    assert!(matches!(begin(Uuid::new_v4()), Err(Fault::Active)));
    service.disconnect(Some(first.epoch)).unwrap();
    assert!(matches!(begin(Uuid::new_v4()), Err(Fault::Active)));
    service.publish(first.epoch, |s| s.phase = Phase::Connected);
    assert_eq!(
        service.feed.latest.borrow().as_ref().unwrap().phase,
        Phase::Closing
    );
    service.finish(first.epoch, Ok(()));
    let next = begin(Uuid::new_v4()).unwrap().unwrap();
    assert_ne!(next.epoch, first.epoch);
    service.publish(first.epoch, |s| s.phase = Phase::Failed);
    service.finish(first.epoch, Err(Fault::Lost));
    assert_eq!(service.set_preview(first.epoch, false), Err(Fault::Stale));
    assert_eq!(service.disconnect(Some(first.epoch)), Err(Fault::Stale));
    let current = service.feed.latest.borrow().clone().unwrap();
    assert_eq!(current.phase, Phase::Opening);
    assert_eq!(current.epoch, next.epoch);
    assert!(current.preview.is_none());
}

async fn observe(service: &Service, condition: impl Fn(&Preview) -> bool) -> Preview {
    let mut rx = service.feed.latest.subscribe();
    let value = time::timeout(
        Duration::from_secs(3),
        rx.wait_for(|s| {
            s.as_ref()
                .and_then(|s| s.preview.as_ref())
                .is_some_and(&condition)
        }),
    )
    .await
    .unwrap()
    .unwrap();
    value.as_ref().unwrap().preview.clone().unwrap()
}

#[tokio::test]
async fn split_reads_preview_toggle_and_shutdown_use_the_actual_reader_loop() {
    // Exercise the byte consumer without a COM device, driver or application fixture.
    let service = Arc::new(Service::new());
    let mut worker = service
        .begin(Uuid::new_v4(), source(), config())
        .unwrap()
        .unwrap();
    let epoch = worker.epoch;
    let (mut write, mut read) = tokio::io::duplex(120);
    let owner = service.clone();
    let handle = tokio::spawn(async move {
        let result = worker.read(&owner, &mut read, |_| true).await;
        owner.finish(epoch, result);
        result
    });
    let address = ["00"; 6].join(":");
    write
        .write_all(format!("{address} CON").as_bytes())
        .await
        .unwrap();
    observe(&service, |s| s.total_blocks == "1").await;
    write.write_all(b"NECTED 0\r\n").await.unwrap();
    let s = observe(&service, |s| s.notices == "1").await;
    assert_eq!(s.blocks.len(), 2);
    service.set_preview(epoch, false).unwrap();
    observe(&service, |s| !s.visible).await;
    write.write_all(b"unverified\r\n").await.unwrap();
    let hidden = observe(&service, |s| s.total_blocks == "3").await;
    assert!(hidden.blocks.is_empty());
    service.set_preview(epoch, true).unwrap();
    assert!(observe(&service, |s| s.visible).await.blocks.is_empty());
    service.shutdown();
    assert_eq!(
        time::timeout(Duration::from_secs(1), handle)
            .await
            .unwrap()
            .unwrap(),
        Ok(())
    );
    assert_eq!(
        service.feed.latest.borrow().as_ref().unwrap().phase,
        Phase::Disconnected
    );
}

#[tokio::test]
async fn driver_loss_and_eof_are_visible_and_release_the_slot() {
    let service = Service::new();
    for live in [false, true] {
        let mut reader = service
            .begin(Uuid::new_v4(), source(), config())
            .unwrap()
            .unwrap();
        let result = reader
            .read(&service, &mut tokio::io::empty(), |_| live)
            .await;
        assert_eq!(result, Err(Fault::Lost));
        service.finish(reader.epoch, result);
        let snapshot = service.feed.latest.borrow().clone().unwrap();
        assert_eq!(snapshot.phase, Phase::Failed);
        assert_eq!(snapshot.error.unwrap().code, "SERIAL_LOST");
    }
}

#[tokio::test]
async fn reconnect_has_no_old_bytes_or_partial_notice() {
    let service = Arc::new(Service::new());
    let mut previous_epoch = None;
    let start = format!("{} CON", ["00"; 6].join(":"));
    for bytes in [start.as_bytes(), b"NECTED 0\r\n"] {
        let mut worker = service
            .begin(Uuid::new_v4(), source(), config())
            .unwrap()
            .unwrap();
        let epoch = worker.epoch;
        assert_ne!(previous_epoch, Some(epoch));
        previous_epoch = Some(epoch);
        let (mut writer, mut reader) = tokio::io::duplex(64);
        let owner = service.clone();
        let task = tokio::spawn(async move {
            let result = worker.read(&owner, &mut reader, |_| true).await;
            owner.finish(epoch, result);
        });
        writer.write_all(bytes).await.unwrap();
        let view = observe(&service, |p| !p.blocks.is_empty()).await;
        assert_eq!(view.notices, "0");
        assert_eq!(view.total_blocks, "1");
        assert_eq!(view.total_bytes, bytes.len().to_string());
        service.disconnect(Some(epoch)).unwrap();
        time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap();
    }
}
