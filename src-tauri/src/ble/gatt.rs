//! Keep the exact WinRT service, attribute handle and callback for each epoch.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tokio::time::timeout;
use uuid::Uuid;
use windows::{
    Devices::Bluetooth::{
        BluetoothAddressType, BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
        GenericAttributeProfile::{
            GattCharacteristic, GattCharacteristicProperties as Properties,
            GattClientCharacteristicConfigurationDescriptorValue as Descriptor,
            GattCommunicationStatus as Status, GattDeviceService, GattValueChangedEventArgs,
        },
    },
    Foundation::TypedEventHandler,
    Storage::Streams::DataReader,
    core::{IInspectable, Ref},
};

use super::types::{Address, Arrival, Fault, Feature, Mode, Result};

fn communication(status: Status, fallback: Fault) -> Result<()> {
    match status {
        Status::Success => Ok(()),
        Status::AccessDenied => Err(Fault::Access),
        Status::Unreachable => Err(Fault::Disconnected),
        _ => Err(fallback),
    }
}

fn modes(props: Properties) -> impl Iterator<Item = Mode> {
    [
        (Properties::Notify, Mode::Notify),
        (Properties::Indicate, Mode::Indicate),
    ]
    .into_iter()
    .filter_map(move |(flag, mode)| props.contains(flag).then_some(mode))
}

pub struct Connection {
    device: BluetoothLEDevice,
    status_token: i64,
    services: Vec<GattDeviceService>,
    features: Vec<(Feature, GattCharacteristic)>,
}

impl Connection {
    pub async fn open(address: Address, lost: impl Fn() + Send + Sync + 'static) -> Result<Self> {
        let operation = match address.random {
            Some(random) => BluetoothLEDevice::FromBluetoothAddressWithBluetoothAddressTypeAsync(
                address.value,
                if random {
                    BluetoothAddressType::Random
                } else {
                    BluetoothAddressType::Public
                },
            ),
            None => BluetoothLEDevice::FromBluetoothAddressAsync(address.value),
        }
        .map_err(|_| Fault::Access)?;
        let device = operation.await.map_err(|_| Fault::Missing)?;
        let handler = TypedEventHandler::new(
            move |sender: Ref<BluetoothLEDevice>, _: Ref<IInspectable>| {
                if sender.as_ref().and_then(|s| s.ConnectionStatus().ok())
                    == Some(BluetoothConnectionStatus::Disconnected)
                {
                    lost();
                }
                Ok(())
            },
        );
        let status_token = device
            .ConnectionStatusChanged(&handler)
            .map_err(|_| Fault::Access)?;
        Ok(Self {
            device,
            status_token,
            services: Vec::new(),
            features: Vec::new(),
        })
    }

    pub fn connected(&self) -> bool {
        matches!(
            self.device.ConnectionStatus(),
            Ok(BluetoothConnectionStatus::Connected)
        )
    }

    pub async fn discover(&mut self) -> Result<(usize, usize, Vec<Feature>)> {
        // Uncached service discovery actually contacts the peripheral.
        let found = self
            .device
            .GetGattServicesWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .map_err(|_| Fault::Discovery)?
            .await
            .map_err(|_| Fault::Discovery)?;
        communication(
            found.Status().map_err(|_| Fault::Discovery)?,
            Fault::Discovery,
        )?;
        self.services = found
            .Services()
            .map_err(|_| Fault::Discovery)?
            .into_iter()
            .collect();
        let mut skipped = 0;
        for service in &self.services {
            match discover_service(service).await {
                Ok(features) => self.features.extend(features),
                Err(Fault::Disconnected) => return Err(Fault::Disconnected),
                Err(_) => skipped += 1,
            }
        }
        if self.services.is_empty() || self.services.len() == skipped {
            return Err(Fault::Discovery);
        }
        Ok((
            self.services.len(),
            skipped,
            self.features.iter().map(|(item, _)| item.clone()).collect(),
        ))
    }

    pub async fn subscribe(
        &self,
        feature_id: Uuid,
        receive: impl Fn(Arrival, Result<Vec<u8>>) + Send + Sync + 'static,
    ) -> Result<Subscription> {
        let (feature, characteristic) = self
            .features
            .iter()
            .find(|(item, _)| item.id == feature_id)
            .ok_or(Fault::Stale)?;
        let descriptor = match feature.mode {
            Mode::Notify => Descriptor::Notify,
            Mode::Indicate => Descriptor::Indicate,
        };
        let enabled = Arc::new(AtomicBool::new(true));
        let live = enabled.clone();
        let token = {
            let handler = TypedEventHandler::new(
                move |_: Ref<GattCharacteristic>, args: Ref<GattValueChangedEventArgs>| {
                    let time = Arrival::now();
                    if live.load(Ordering::Acquire) {
                        let bytes = args.as_ref().ok_or(Fault::InvalidData).and_then(read_bytes);
                        if live.load(Ordering::Acquire) {
                            receive(time, bytes);
                        }
                    }
                    Ok(())
                },
            );
            characteristic
                .ValueChanged(&handler)
                .map_err(|_| Fault::Subscribe)?
        };
        let guard = Subscription {
            characteristic: characteristic.clone(),
            token: Some(token),
            enabled,
        };
        guard.configure(descriptor, Fault::Subscribe).await?;
        Ok(guard)
    }
}

async fn discover_service(
    service: &GattDeviceService,
) -> Result<Vec<(Feature, GattCharacteristic)>> {
    let service_id = Uuid::from_u128(service.Uuid().map_err(|_| Fault::Discovery)?.to_u128());
    let list = service
        .GetCharacteristicsWithCacheModeAsync(BluetoothCacheMode::Uncached)
        .map_err(|_| Fault::Discovery)?
        .await
        .map_err(|_| Fault::Discovery)?;
    communication(
        list.Status().map_err(|_| Fault::Discovery)?,
        Fault::Discovery,
    )?;
    let mut choices = Vec::new();
    for characteristic in list.Characteristics().map_err(|_| Fault::Discovery)? {
        let props = characteristic
            .CharacteristicProperties()
            .map_err(|_| Fault::Discovery)?;
        for mode in modes(props) {
            let feature = Feature {
                id: Uuid::new_v4(),
                service: service_id,
                characteristic: Uuid::from_u128(
                    characteristic
                        .Uuid()
                        .map_err(|_| Fault::Discovery)?
                        .to_u128(),
                ),
                handle: characteristic
                    .AttributeHandle()
                    .map_err(|_| Fault::Discovery)?,
                mode,
            };
            choices.push((feature, characteristic.clone()));
        }
    }
    Ok(choices)
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.device.RemoveConnectionStatusChanged(self.status_token);
        self.features.clear();
        for service in self.services.drain(..) {
            let _ = service.Close();
        }
        let _ = self.device.Close();
    }
}

fn read_bytes(args: &GattValueChangedEventArgs) -> Result<Vec<u8>> {
    let value = args.CharacteristicValue().map_err(|_| Fault::InvalidData)?;
    let reader = DataReader::FromBuffer(&value).map_err(|_| Fault::InvalidData)?;
    let size = reader
        .UnconsumedBufferLength()
        .map_err(|_| Fault::InvalidData)? as usize;
    if size > 4096 {
        return Err(Fault::InvalidData);
    }
    let mut bytes = vec![0; size];
    reader
        .ReadBytes(&mut bytes)
        .map_err(|_| Fault::InvalidData)?;
    Ok(bytes)
}

pub struct Subscription {
    characteristic: GattCharacteristic,
    token: Option<i64>,
    enabled: Arc<AtomicBool>,
}

impl Subscription {
    async fn configure(&self, descriptor: Descriptor, failure: Fault) -> Result<()> {
        let write = self
            .characteristic
            .WriteClientCharacteristicConfigurationDescriptorAsync(descriptor)
            .map_err(|_| failure)?;
        let status = timeout(Duration::from_secs(8), write)
            .await
            .map_err(|_| Fault::Timeout)?
            .map_err(|_| failure)?;
        communication(status, failure)
    }

    fn remove(&mut self) -> Result<()> {
        self.enabled.store(false, Ordering::Release);
        if let Some(token) = self.token {
            self.characteristic
                .RemoveValueChanged(token)
                .map_err(|_| Fault::Unsubscribe)?;
            self.token = None;
        }
        Ok(())
    }

    pub async fn stop(mut self) -> Result<()> {
        self.remove()?;
        self.configure(Descriptor::None, Fault::Unsubscribe)
            .await
            .map_err(|_| Fault::Unsubscribe)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_real_properties_not_uuid_or_position() {
        assert_eq!(modes(Properties::Read | Properties::Write).count(), 0);
        assert_eq!(
            modes(Properties::Indicate).collect::<Vec<_>>(),
            [Mode::Indicate]
        );
        assert_eq!(
            modes(Properties::Notify | Properties::Indicate).collect::<Vec<_>>(),
            [Mode::Notify, Mode::Indicate]
        );
        assert_eq!(
            communication(Status::AccessDenied, Fault::Subscribe),
            Err(Fault::Access)
        );
        assert_eq!(
            communication(Status::Unreachable, Fault::Discovery),
            Err(Fault::Disconnected)
        );
        assert_eq!(
            communication(Status::ProtocolError, Fault::Subscribe),
            Err(Fault::Subscribe)
        );
    }
}
