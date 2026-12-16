//! Windows BLE discovery. The watcher only runs on explicit user request.
use std::time::Duration;
use tokio::{sync::mpsc, time};
use uuid::Uuid;
use windows::{
    Devices::{
        Bluetooth::{
            Advertisement::{
                BluetoothLEAdvertisementReceivedEventArgs as Received,
                BluetoothLEAdvertisementWatcher as Watcher,
                BluetoothLEAdvertisementWatcherStatus as WatcherStatus, BluetoothLEScanningMode,
            },
            BluetoothAdapter, BluetoothAddressType,
        },
        Radios::RadioState,
    },
    Foundation::TypedEventHandler,
    core::Ref,
};

use super::types::{Address, Fault, Result};

fn stage(name: &'static str) -> impl FnOnce(windows::core::Error) -> Fault {
    move |err| Fault::ScanStage(name, err.code().0)
}

pub struct Discovery {
    pub address: Address,
    pub name: String,
    pub rssi: i16,
    pub hint: bool,
}

impl Discovery {
    fn read(event: &Received) -> windows::core::Result<Self> {
        let info = event.Advertisement()?;
        let name = info.LocalName()?.to_string();
        let random = match event.BluetoothAddressType() {
            Ok(BluetoothAddressType::Public) => Some(false),
            Ok(BluetoothAddressType::Random) => Some(true),
            _ => None,
        };
        Ok(Self {
            address: Address {
                value: event.BluetoothAddress()?,
                random,
            },
            name: name
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(64)
                .collect(),
            rssi: event.RawSignalStrengthInDBm()?,
            hint: info.ServiceUuids().is_ok_and(|services| {
                services.into_iter().any(|id| {
                    Uuid::from_u128(id.to_u128())
                        == uuid::uuid!("0000ffe0-0000-1000-8000-00805f9b34fb")
                })
            }),
        })
    }
}

pub struct ScanGuard {
    watcher: Watcher,
    token: i64,
    pub events: mpsc::Receiver<Discovery>,
}

impl ScanGuard {
    pub async fn start() -> Result<Self> {
        let adapter = BluetoothAdapter::GetDefaultAsync()
            .map_err(|_| Fault::Radio)?
            .await
            .map_err(|_| Fault::Radio)?;
        if !adapter.IsLowEnergySupported().unwrap_or(false) {
            return Err(Fault::Radio);
        }
        let radio = adapter
            .GetRadioAsync()
            .map_err(|_| Fault::Access)?
            .await
            .map_err(|_| Fault::Access)?;
        if radio.State().map_err(|_| Fault::Radio)? != RadioState::On {
            return Err(Fault::Radio);
        }
        let watcher = Watcher::new().map_err(stage("创建扫描器"))?;
        watcher
            .SetScanningMode(BluetoothLEScanningMode::Active)
            .map_err(stage("配置扫描模式"))?;
        let (tx, events) = mpsc::channel(512);
        let token = {
            let handler = TypedEventHandler::new(move |_: Ref<Watcher>, args: Ref<Received>| {
                if let Some(event) = args.as_ref()
                    && let Ok(item) = Discovery::read(event)
                    && item.address.value != 0
                {
                    // These are replaceable advertisements, never sample data.
                    let _ = tx.try_send(item);
                }
                Ok(())
            });
            watcher.Received(&handler).map_err(stage("注册扫描回调"))?
        };
        let guard = Self {
            watcher,
            token,
            events,
        };
        guard.watcher.Start().map_err(stage("启动扫描"))?;
        // On Windows 11 the first Status query after a successful Start may
        // still report Created. Never announce scanning until Started is seen.
        await_started(|| guard.watcher.Status().map_err(stage("查询启动状态"))).await?;
        Ok(guard)
    }

    pub fn check_running(&self) -> Result<()> {
        match self.watcher.Status().map_err(stage("查询扫描状态"))? {
            WatcherStatus::Started => Ok(()),
            status => Err(Fault::ScanStage("扫描器状态", status.0)),
        }
    }
}

async fn await_started(mut state: impl FnMut() -> Result<WatcherStatus>) -> Result<()> {
    time::timeout(Duration::from_secs(3), async {
        loop {
            match state()? {
                WatcherStatus::Started => return Ok(()),
                WatcherStatus::Created => time::sleep(Duration::from_millis(25)).await,
                status => return Err(Fault::ScanStage("扫描器启动状态", status.0)),
            }
        }
    })
    .await
    .map_err(|_| Fault::ScanStage("扫描器启动超时", WatcherStatus::Created.0))?
}

impl Drop for ScanGuard {
    fn drop(&mut self) {
        let _ = self.watcher.RemoveReceived(self.token);
        let _ = self.watcher.Stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn created_is_pending_and_aborted_is_never_a_scan() {
        let mut states = [
            WatcherStatus::Created,
            WatcherStatus::Created,
            WatcherStatus::Started,
        ]
        .into_iter();
        assert_eq!(await_started(|| Ok(states.next().unwrap())).await, Ok(()));
        assert!(states.next().is_none());
        for terminal in [
            WatcherStatus::Aborted,
            WatcherStatus::Stopped,
            WatcherStatus::Stopping,
        ] {
            assert!(matches!(
                await_started(|| Ok(terminal)).await,
                Err(Fault::ScanStage(_, _))
            ));
        }
        assert_eq!(
            await_started(|| Err(Fault::Access)).await,
            Err(Fault::Access)
        );
    }
}
