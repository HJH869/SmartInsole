use std::sync::{Arc, Mutex};
use tauri::ipc::Channel;
use tokio::sync::{Notify, oneshot, watch};
use uuid::Uuid;

struct Subscriber {
    id: Uuid,
    acknowledged: Arc<Notify>,
    _stop_on_drop: oneshot::Sender<()>,
}

/// A single local WebView consumes the latest diagnostic snapshot. At most
/// one message can be in flight. Slow renders never stall the port reader.
pub struct Feed<T> {
    pub latest: watch::Sender<T>,
    subscriber: Mutex<Option<Subscriber>>,
}

impl<T: Clone + Send + Sync + serde::Serialize + 'static> Feed<T> {
    pub fn new(value: T) -> Self {
        Self {
            latest: watch::Sender::new(value),
            subscriber: Mutex::default(),
        }
    }

    pub fn subscribe(&self, id: Uuid, channel: Channel<T>) {
        let mut source = self.latest.subscribe();
        let (stop, mut replaced) = oneshot::channel();
        let acknowledged = Arc::new(Notify::new());
        *self.subscriber.lock().unwrap() = Some(Subscriber {
            id,
            acknowledged: acknowledged.clone(),
            _stop_on_drop: stop,
        });
        tauri::async_runtime::spawn(async move {
            let publish = async {
                loop {
                    let snapshot = source.borrow_and_update().clone();
                    if channel.send(snapshot).is_err() {
                        break;
                    }
                    acknowledged.notified().await;
                    if source.changed().await.is_err() {
                        break;
                    }
                }
            };
            tokio::select! { biased; _ = &mut replaced => (), _ = publish => () }
        });
    }

    pub fn acknowledge(&self, id: Uuid) {
        if let Some(active) = self.subscriber.lock().unwrap().as_ref()
            && active.id == id
        {
            active.acknowledged.notify_one();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::{sync::mpsc, time::timeout};

    fn sink() -> (Channel<u32>, mpsc::UnboundedReceiver<String>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let channel = Channel::new(move |body| {
            if let tauri::ipc::InvokeResponseBody::Json(value) = body {
                let _ = tx.send(value);
            }
            Ok(())
        });
        (channel, rx)
    }

    #[tokio::test]
    async fn slow_or_reloaded_webview_only_gets_the_latest_snapshot() {
        let feed = Feed::new(0u32);
        let first = Uuid::new_v4();
        let (channel, mut rx) = sink();
        feed.subscribe(first, channel);
        let deadline = Duration::from_secs(2);
        assert_eq!(timeout(deadline, rx.recv()).await.unwrap().unwrap(), "0");
        for i in 1..1000 {
            feed.latest.send_replace(i);
        }
        assert!(rx.try_recv().is_err());
        feed.acknowledge(first);
        assert_eq!(timeout(deadline, rx.recv()).await.unwrap().unwrap(), "999");
        let next = Uuid::new_v4();
        let (channel, mut next_rx) = sink();
        feed.subscribe(next, channel);
        assert_eq!(
            timeout(deadline, next_rx.recv()).await.unwrap().unwrap(),
            "999"
        );
        assert!(timeout(deadline, rx.recv()).await.unwrap().is_none());
        feed.acknowledge(first);
        feed.latest.send_replace(1000);
        assert!(
            timeout(Duration::from_millis(30), next_rx.recv())
                .await
                .is_err()
        );
        feed.acknowledge(next);
        assert_eq!(
            timeout(deadline, next_rx.recv()).await.unwrap().unwrap(),
            "1000"
        );
    }
}
