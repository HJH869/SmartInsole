//! The serial reader only queues bounded events, never waits for storage
//! between blocks. Stop drains the accepted prefix before appending a footer.
use super::Fault;
use crate::diagnostics::{Arrival, Journal};
use serde_json::Value;
use std::time::Duration;
use tokio::{sync::mpsc, task::JoinHandle, time};

const CAPACITY: usize = 1024;
// Even if a burst fills the data quota, a marker or stop remains possible.
const CONTROL_SLOTS: usize = 16;

struct Event {
    time: Arrival,
    row: Value,
    mark: bool,
}

pub(super) struct Writer {
    input: mpsc::Sender<Event>,
    task: JoinHandle<Result<Journal, Fault>>,
}

impl Writer {
    pub fn new(mut journal: Journal) -> Self {
        let (input, mut rx) = mpsc::channel::<Event>(CAPACITY);
        let task = tokio::spawn(async move {
            let mut interval = time::interval(Duration::from_millis(150));
            interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = interval.tick() => journal.flush().await?,
                    item = rx.recv() => match item {
                        None => break,
                        Some(event) => {
                            journal.append(event.time, event.row).await?;
                            if event.mark { journal.flush().await?; }
                        }
                    }
                }
            }
            Ok(journal)
        });
        Self { input, task }
    }

    pub fn failed(&self) -> bool {
        self.input.is_closed()
    }

    pub fn queue(&self, time: Arrival, row: Value, mark: bool) -> Result<(), Fault> {
        if !mark && self.input.capacity() <= CONTROL_SLOTS {
            return Err(Fault::Overflow);
        }
        self.input
            .try_send(Event { time, row, mark })
            .map_err(|error| match error {
                mpsc::error::TrySendError::Full(_) => Fault::Overflow,
                mpsc::error::TrySendError::Closed(_) => Fault::Storage,
            })
    }

    pub async fn drain(self) -> Result<Journal, Fault> {
        drop(self.input);
        self.task.await.map_err(|_| Fault::Storage)?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bounded_writer_preserves_the_accepted_prefix_and_reserves_markers() {
        let root = tempfile::tempdir().unwrap();
        let time = Arrival::now();
        let file = Journal::create(root.path(), "T04-burst", time.at)
            .await
            .unwrap();
        let queue = Writer::new(file);
        // This current-thread runtime does not poll the writer until we yield.
        for _ in 0..CAPACITY - CONTROL_SLOTS {
            queue
                .queue(time, serde_json::json!({"type":"block"}), false)
                .unwrap();
        }
        assert_eq!(queue.queue(time, Value::Null, false), Err(Fault::Overflow));
        queue
            .queue(time, serde_json::json!({"type":"marker"}), true)
            .unwrap();
        let file = queue.drain().await.unwrap().publish(false).await.unwrap();
        let rows = std::fs::read_to_string(root.path().join(file)).unwrap();
        assert_eq!(rows.lines().count(), CAPACITY - CONTROL_SLOTS + 1);
        assert!(rows.lines().last().unwrap().contains("marker"));
    }
}
