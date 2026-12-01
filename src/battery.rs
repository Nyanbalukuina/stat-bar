mod hid;

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};
use windows::{
    Devices::{
        Bluetooth::{
            BluetoothCacheMode, BluetoothConnectionStatus, BluetoothLEDevice,
            GenericAttributeProfile::{
                GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
            },
        },
        Enumeration::DeviceInformation,
    },
    Gaming::Input::RawGameController,
    Storage::Streams::DataReader,
    System::Power::BatteryStatus,
    core::RuntimeType,
};
use windows_future::{AsyncStatus, IAsyncOperation};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, Properties::*},
        Foundation::DEVPROPKEY,
        UI::Input::XboxController::*,
    },
    core::GUID,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Mouse,
    Headset,
    Keyboard,
    Controller,
    Other,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::Headset => "Headset",
            Self::Keyboard => "Keyboard",
            Self::Controller => "Controller",
            Self::Other => "Device",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Self::Mouse => "\u{E962}",
            Self::Headset => "\u{E95B}",
            Self::Keyboard => "\u{E765}",
            Self::Controller => "\u{E7FC}",
            Self::Other => "\u{EBA7}",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Level {
    Percent(u8),
    Coarse(&'static str),
}

impl std::fmt::Display for Level {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Percent(value) => write!(output, "{value}%"),
            Self::Coarse(value) => output.write_str(value),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub level: Level,
    pub charging: bool,
}

impl Reading {
    pub fn text(&self) -> String {
        format!("{}{}", self.level, if self.charging { " ⚡" } else { "" })
    }
}

pub struct Sampler {
    _apartment: Option<crate::win::ComApartment>,
}

impl Sampler {
    pub fn new() -> Self {
        Self {
            _apartment: crate::win::ComApartment::start().ok(),
        }
    }

    pub fn read(&self) -> Vec<Reading> {
        let mut readings = bluetooth();
        if self._apartment.is_some() {
            read_ble(&mut readings);
            let controller_data = game_controllers();
            if !controller_data.is_empty() {
                let bt_xbox = readings.values().any(|entry| {
                    entry.kind == Kind::Controller && entry.name.to_lowercase().contains("xbox")
                });
                for controller in controller_data {
                    if bt_xbox && controller.name.to_lowercase().contains("xbox") {
                        continue;
                    }
                    readings.insert(controller.id.clone(), controller);
                }
            }
        }
        if !readings.values().any(|reading| {
            reading.kind == Kind::Controller && reading.name.to_lowercase().contains("xbox")
        }) {
            for reading in xinput() {
                readings.insert(reading.id.clone(), reading);
            }
        }
        hid::read(&mut readings);
        let mut readings: Vec<_> = readings.into_values().collect();
        readings.sort_by(|a, b| (a.kind, &a.name, &a.id).cmp(&(b.kind, &b.name, &b.id)));
        readings
    }
}

const BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};
const CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
};

struct DeviceSet(HDEVINFO);

impl Drop for DeviceSet {
    fn drop(&mut self) {
        unsafe { SetupDiDestroyDeviceInfoList(self.0) };
    }
}

fn property(set: &DeviceSet, node: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<(u32, Vec<u8>)> {
    let mut data = vec![0; 512];
    let mut kind = 0;
    let mut size = 0;
    if unsafe {
        SetupDiGetDevicePropertyW(
            set.0,
            node,
            key,
            &mut kind,
            data.as_mut_ptr(),
            data.len() as u32,
            &mut size,
            0,
        )
    } == 0
    {
        return None;
    }
    data.truncate(size as usize);
    Some((kind, data))
}

fn property_text(set: &DeviceSet, node: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<String> {
    let (kind, bytes) = property(set, node, key)?;
    if kind != DEVPROP_TYPE_STRING {
        return None;
    }
    let units: Vec<_> = bytes
        .chunks_exact(2)
        .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
        .take_while(|unit| *unit != 0)
        .collect();
    (!units.is_empty()).then(|| String::from_utf16_lossy(&units))
}

fn bluetooth_address(instance: &str) -> Option<String> {
    let (_, address) = instance.split_once("DEV_")?;
    let address = address.get(..12)?;
    address
        .bytes()
        .all(|value| value.is_ascii_hexdigit())
        .then(|| address.to_ascii_uppercase())
}

#[derive(Default)]
struct BluetoothDevice {
    name: Option<String>,
    level: Option<u8>,
    connected: Option<bool>,
    key: Option<String>,
    address: Option<String>,
}

fn bluetooth() -> BTreeMap<String, Reading> {
    let handle = unsafe {
        SetupDiGetClassDevsW(
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            DIGCF_PRESENT | DIGCF_ALLCLASSES,
        )
    };
    if handle == -1 {
        return BTreeMap::new();
    }
    let handle = DeviceSet(handle);
    let mut devices = BTreeMap::<String, BluetoothDevice>::new();
    for index in 0.. {
        let mut node = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInfo(handle.0, index, &mut node) } == 0 {
            break;
        }
        let mut instance = [0_u16; 512];
        if unsafe {
            SetupDiGetDeviceInstanceIdW(
                handle.0,
                &node,
                instance.as_mut_ptr(),
                instance.len() as u32,
                std::ptr::null_mut(),
            )
        } == 0
        {
            continue;
        }
        let end = instance
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(instance.len());
        let instance = String::from_utf16_lossy(&instance[..end]).to_ascii_uppercase();
        if !["BTHENUM\\", "BTHLE\\", "BTHLEDEVICE\\"]
            .iter()
            .any(|prefix| instance.starts_with(prefix))
        {
            continue;
        }
        let container = property(&handle, &node, &DEVPKEY_Device_ContainerId)
            .filter(|(kind, bytes)| *kind == DEVPROP_TYPE_GUID && bytes.len() == 16)
            .map(|(_, bytes)| {
                bytes
                    .iter()
                    .map(|byte| format!("{byte:02x}"))
                    .collect::<String>()
            });
        let address = bluetooth_address(&instance);
        let main_node =
            instance.starts_with("BTHENUM\\DEV_") || instance.starts_with("BTHLE\\DEV_");
        let key = container.or_else(|| address.clone()).unwrap_or(instance);
        let device = devices.entry(key.clone()).or_default();
        device.key.get_or_insert(key);
        if let Some(address) = address {
            device.address.get_or_insert(address);
        }
        let name = property_text(&handle, &node, &DEVPKEY_Device_FriendlyName)
            .or_else(|| property_text(&handle, &node, &DEVPKEY_Device_DeviceDesc));
        if main_node || device.name.is_none() {
            device.name = name.or(device.name.take());
        }
        if let Some((DEVPROP_TYPE_BYTE, bytes)) = property(&handle, &node, &BATTERY)
            && let [level @ 0..=100] = bytes[..]
            && (main_node || device.level.is_none())
        {
            device.level = Some(level);
        }
        if let Some((DEVPROP_TYPE_BOOLEAN, bytes)) = property(&handle, &node, &CONNECTED)
            && let [connected] = bytes[..]
            && (main_node || device.connected.is_none())
        {
            device.connected = Some(connected != 0);
        }
    }
    devices
        .into_values()
        .filter_map(|device| {
            if device.connected != Some(true) {
                return None;
            }
            let id = format!("bt:{}", device.address.or(device.key)?);
            let name = device.name.unwrap_or_else(|| "Bluetooth device".into());
            let level = Level::Percent(device.level?);
            let kind = classify(&name);
            Some((
                id.clone(),
                Reading {
                    id,
                    name,
                    kind,
                    level,
                    charging: false,
                },
            ))
        })
        .collect()
}

fn classify(name: &str) -> Kind {
    let name = name.to_ascii_lowercase();
    for (kind, keywords) in [
        (
            Kind::Controller,
            &["controller", "gamepad", "xbox", "dualsense", "joy-con"][..],
        ),
        (
            Kind::Headset,
            &["headset", "headphone", "earbud", "airpods", "buds"][..],
        ),
        (
            Kind::Mouse,
            &["mouse", "trackball", "mx master", "mx anywhere"][..],
        ),
        (Kind::Keyboard, &["keyboard", "keychron", "mx keys"][..]),
    ] {
        if keywords.iter().any(|word| name.contains(word)) {
            return kind;
        }
    }
    Kind::Other
}

fn await_operation<T: RuntimeType + 'static>(operation: IAsyncOperation<T>) -> Option<T> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        match operation.Status().ok()? {
            AsyncStatus::Completed => return operation.GetResults().ok(),
            AsyncStatus::Started => std::thread::sleep(Duration::from_millis(30)),
            _ => return None,
        }
    }
    let _ = operation.Cancel();
    None
}

fn read_ble(readings: &mut BTreeMap<String, Reading>) {
    let Ok(selector) = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    ) else {
        return;
    };
    let Ok(operation) = DeviceInformation::FindAllAsyncAqsFilter(&selector) else {
        return;
    };
    let Some(devices) = await_operation(operation) else {
        return;
    };
    for index in 0..devices.Size().unwrap_or(0).min(24) {
        let Some(info) = devices.GetAt(index).ok().filter(|info| {
            info.Pairing()
                .and_then(|pair| pair.IsPaired())
                .unwrap_or(false)
        }) else {
            continue;
        };
        let Some(device) = info
            .Id()
            .ok()
            .and_then(|id| BluetoothLEDevice::FromIdAsync(&id).ok())
            .and_then(await_operation)
        else {
            continue;
        };
        let Ok(address) = device.BluetoothAddress() else {
            continue;
        };
        let id = format!("bt:{address:012X}");
        let name = info
            .Name()
            .map(|name| name.to_string())
            .unwrap_or_else(|_| "Bluetooth LE device".into());
        if readings.contains_key(&id)
            || (name != "Bluetooth LE device" && readings.values().any(|item| item.name == name))
        {
            continue;
        }
        if let Some(level) = ble_level(&device) {
            readings.insert(
                id.clone(),
                Reading {
                    id,
                    kind: classify(&name),
                    name,
                    level,
                    charging: false,
                },
            );
        }
    }
}

fn ble_level(device: &BluetoothLEDevice) -> Option<Level> {
    let services = await_operation(
        device
            .GetGattServicesForUuidWithCacheModeAsync(
                GattServiceUuids::Battery().ok()?,
                BluetoothCacheMode::Cached,
            )
            .ok()?,
    )?;
    if services.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let service = services.Services().ok()?.GetAt(0).ok()?;
    let chars = await_operation(
        service
            .GetCharacteristicsForUuidWithCacheModeAsync(
                GattCharacteristicUuids::BatteryLevel().ok()?,
                BluetoothCacheMode::Cached,
            )
            .ok()?,
    )?;
    if chars.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let value = await_operation(
        chars
            .Characteristics()
            .ok()?
            .GetAt(0)
            .ok()?
            .ReadValueWithCacheModeAsync(BluetoothCacheMode::Uncached)
            .ok()?,
    )?;
    if value.Status().ok()? != GattCommunicationStatus::Success {
        return None;
    }
    let level = DataReader::FromBuffer(&value.Value().ok()?)
        .ok()?
        .ReadByte()
        .ok()?;
    (level <= 100).then_some(Level::Percent(level))
}

fn game_controllers() -> Vec<Reading> {
    let Ok(devices) = RawGameController::RawGameControllers() else {
        return Vec::new();
    };
    (0..devices.Size().unwrap_or(0))
        .filter_map(|index| {
            let device = devices.GetAt(index).ok()?;
            let report = device.TryGetBatteryReport().ok()?;
            let status = report.Status().ok()?;
            if status == BatteryStatus::NotPresent {
                return None;
            }
            let remaining = report
                .RemainingCapacityInMilliwattHours()
                .ok()?
                .Value()
                .ok()?;
            let full = report
                .FullChargeCapacityInMilliwattHours()
                .ok()?
                .Value()
                .ok()?;
            if !(0..=full).contains(&remaining) || full == 0 {
                return None;
            }
            let level =
                Level::Percent((f64::from(remaining) / f64::from(full) * 100.0).round() as u8);
            Some(Reading {
                id: format!("wgi:{}", device.NonRoamableId().ok()?),
                name: device.DisplayName().ok()?.to_string(),
                kind: Kind::Controller,
                level,
                charging: status == BatteryStatus::Charging,
            })
        })
        .collect()
}

fn xinput() -> Vec<Reading> {
    (0..XUSER_MAX_COUNT)
        .filter_map(|index| {
            let mut state = XINPUT_STATE::default();
            let mut info = XINPUT_BATTERY_INFORMATION::default();
            if unsafe { XInputGetState(index, &mut state) } != 0
                || unsafe { XInputGetBatteryInformation(index, BATTERY_DEVTYPE_GAMEPAD, &mut info) }
                    != 0
                || !matches!(info.BatteryType, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH)
            {
                return None;
            }
            let level = match info.BatteryLevel {
                BATTERY_LEVEL_EMPTY => "Empty",
                BATTERY_LEVEL_LOW => "Low",
                BATTERY_LEVEL_MEDIUM => "Medium",
                BATTERY_LEVEL_FULL => "Full",
                _ => return None,
            };
            Some(Reading {
                id: format!("xinput:{index}"),
                name: format!("Xbox controller {}", index + 1),
                kind: Kind::Controller,
                level: Level::Coarse(level),
                charging: false,
            })
        })
        .collect()
}

pub fn demo() -> Vec<Reading> {
    [
        (Kind::Mouse, 52),
        (Kind::Headset, 24),
        (Kind::Keyboard, 68),
        (Kind::Controller, 53),
    ]
    .into_iter()
    .map(|(kind, level)| Reading {
        id: format!("demo:{}", kind.label()),
        name: kind.label().into(),
        kind,
        level: Level::Percent(level),
        charging: false,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_transport_addresses_are_normalized() {
        assert_eq!(
            bluetooth_address(r"BTHLE\DEV_abcdeF123456\1").as_deref(),
            Some("ABCDEF123456")
        );
        assert_eq!(bluetooth_address(r"BTHLE\DEV_ABC\1"), None);
        assert_eq!(Level::Coarse("Low").to_string(), "Low");
    }
}
