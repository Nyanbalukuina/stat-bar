mod drivers;
mod io;

use super::{DeviceSet, Kind, Level, Reading, classify, property, property_text};
use std::{
    collections::{BTreeMap, BTreeSet},
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Devices::{DeviceAndDriverInstallation::*, HumanInterfaceDevice::*, Properties::*},
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    },
    core::GUID,
};

struct File(HANDLE);

impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

struct Descriptor(PHIDP_PREPARSED_DATA);

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe {
            HidD_FreePreparsedData(self.0);
        }
    }
}

pub fn read(readings: &mut BTreeMap<String, Reading>) {
    let mut class = GUID::default();
    unsafe {
        HidD_GetHidGuid(&mut class);
    }
    let set = unsafe {
        SetupDiGetClassDevsW(
            &class,
            null(),
            null_mut(),
            DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
        )
    };
    if set == -1 {
        return;
    }
    let set = DeviceSet(set);
    let mut hidpp_containers = BTreeSet::new();
    for index in 0.. {
        let mut interface = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInterfaces(set.0, null(), &class, index, &mut interface) } == 0
        {
            break;
        }
        if let Some(reading) = try_read(&set, &interface, readings, &mut hidpp_containers) {
            readings.insert(reading.id.clone(), reading);
        }
    }
}

fn try_read(
    set: &DeviceSet,
    interface: &SP_DEVICE_INTERFACE_DATA,
    readings: &mut BTreeMap<String, Reading>,
    hidpp_containers: &mut BTreeSet<String>,
) -> Option<Reading> {
    let mut required = 0;
    unsafe {
        SetupDiGetDeviceInterfaceDetailW(
            set.0,
            interface,
            null_mut(),
            0,
            &mut required,
            null_mut(),
        );
    }
    if !(size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32..=32768).contains(&required) {
        return None;
    }
    let mut storage = vec![0_u32; (required as usize).div_ceil(size_of::<u32>())];
    let detail = storage
        .as_mut_ptr()
        .cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
    let mut node = SP_DEVINFO_DATA {
        cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
        ..Default::default()
    };
    unsafe {
        (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
    }
    if unsafe {
        SetupDiGetDeviceInterfaceDetailW(set.0, interface, detail, required, null_mut(), &mut node)
    } == 0
    {
        return None;
    }
    let path = unsafe { (&raw const (*detail).DevicePath).cast::<u16>() };
    let path_length = (required as usize
        - std::mem::offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath))
        / 2;
    let path_slice = unsafe { std::slice::from_raw_parts(path, path_length) };
    let path_end = path_slice.iter().position(|unit| *unit == 0)?;
    let path_text = String::from_utf16_lossy(&path_slice[..path_end]).to_ascii_lowercase();
    // Bluetooth devices use the Windows or BLE routes; don't query them again through HID.
    if path_text.contains("bthenum") || path_text.contains("bthle") {
        return None;
    }
    if let Some((DEVPROP_TYPE_STRING, enumerator)) =
        property(set, &node, &DEVPKEY_Device_EnumeratorName)
    {
        let text = String::from_utf16_lossy(
            &enumerator
                .chunks_exact(2)
                .map(|units| u16::from_le_bytes([units[0], units[1]]))
                .collect::<Vec<_>>(),
        );
        if text.to_ascii_lowercase().starts_with("bth") {
            return None;
        }
    }

    let container = property(set, &node, &DEVPKEY_Device_ContainerId)
        .filter(|(kind, bytes)| *kind == DEVPROP_TYPE_GUID && bytes.len() == 16)
        .map(|(_, bytes)| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        });
    let id = format!("hid:{}", container.as_deref().unwrap_or(&path_text));
    if hidpp_containers.contains(&id) {
        return None;
    }
    let handle = unsafe {
        CreateFileW(
            path,
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return None;
    }
    let file = File(handle);
    let mut descriptor = PHIDP_PREPARSED_DATA::default();
    if !unsafe { HidD_GetPreparsedData(file.0, &mut descriptor) } {
        return None;
    }
    let descriptor = Descriptor(descriptor);
    let mut caps = HIDP_CAPS::default();
    if unsafe { HidP_GetCaps(descriptor.0, &mut caps) } != HIDP_STATUS_SUCCESS {
        return None;
    }
    if path_text.contains("vid_046d&pid_")
        && let Some(paired) = drivers::read_logitech(path, &path_text, &id, &caps)
        && !paired.is_empty()
    {
        readings.remove(&id);
        hidpp_containers.insert(id);
        for reading in paired {
            readings.entry(reading.id.clone()).or_insert(reading);
        }
        return None;
    }
    if readings.contains_key(&id) {
        return None;
    }
    if let Some((name, kind, level, charging)) =
        drivers::battery(&file, path, &path_text, &id, &caps)
    {
        return Some(Reading {
            id,
            name: name.into(),
            kind,
            level: Level::Percent(level),
            charging,
        });
    }

    // Only read Battery Strength on standard collections with a known purpose.
    let mut name = [0_u16; 128];
    let name = if unsafe {
        HidD_GetProductString(file.0, name.as_mut_ptr().cast(), size_of_val(&name) as u32)
    } {
        let end = name
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(name.len());
        String::from_utf16_lossy(&name[..end])
    } else {
        property_text(set, &node, &DEVPKEY_Device_FriendlyName)?
    };
    let kind = match (caps.UsagePage, caps.Usage) {
        (1, 1 | 2) => Kind::Mouse,
        (1, 4 | 5) => Kind::Controller,
        (1, 6 | 7) => Kind::Keyboard,
        (0x0c, 1) => classify(&name),
        _ => return None,
    };
    if kind == Kind::Other {
        return None;
    }
    let level = battery_level(&file, &descriptor, &caps)?;
    Some(Reading {
        id,
        name,
        kind,
        level: Level::Percent(level),
        charging: false,
    })
}

fn battery_level(file: &File, descriptor: &Descriptor, caps: &HIDP_CAPS) -> Option<u8> {
    const PAGE: u16 = 0x06;
    const BATTERY_STRENGTH: u16 = 0x20;
    for (report_type, count, length) in [
        (
            HidP_Feature,
            caps.NumberFeatureValueCaps,
            caps.FeatureReportByteLength,
        ),
        (
            HidP_Input,
            caps.NumberInputValueCaps,
            caps.InputReportByteLength,
        ),
    ] {
        if count == 0 || length == 0 || count > 512 || length > 8192 {
            continue;
        }
        let mut value_caps = vec![HIDP_VALUE_CAPS::default(); count as usize];
        let mut actual = count;
        if unsafe {
            HidP_GetValueCaps(
                report_type,
                value_caps.as_mut_ptr(),
                &mut actual,
                descriptor.0,
            )
        } != HIDP_STATUS_SUCCESS
        {
            continue;
        }
        for cap in value_caps.iter().take(actual as usize) {
            if cap.UsagePage != PAGE || cap.LogicalMin < 0 || cap.LogicalMax <= cap.LogicalMin {
                continue;
            }
            let has_usage = unsafe {
                if cap.IsRange {
                    (cap.Anonymous.Range.UsageMin..=cap.Anonymous.Range.UsageMax)
                        .contains(&BATTERY_STRENGTH)
                } else {
                    cap.Anonymous.NotRange.Usage == BATTERY_STRENGTH
                }
            };
            if !has_usage {
                continue;
            }
            let mut report = vec![0_u8; length as usize];
            report[0] = cap.ReportID;
            let read = unsafe {
                if report_type == HidP_Feature {
                    HidD_GetFeature(file.0, report.as_mut_ptr().cast(), length.into())
                } else {
                    HidD_GetInputReport(file.0, report.as_mut_ptr().cast(), length.into())
                }
            };
            if !read {
                continue;
            }
            let mut raw = 0;
            let status = unsafe {
                HidP_GetUsageValue(
                    report_type,
                    PAGE,
                    cap.LinkCollection,
                    BATTERY_STRENGTH,
                    &mut raw,
                    descriptor.0,
                    report.as_ptr(),
                    length.into(),
                )
            };
            if status == HIDP_STATUS_SUCCESS
                && (cap.LogicalMin as u32..=cap.LogicalMax as u32).contains(&raw)
            {
                let ratio = f64::from(raw - cap.LogicalMin as u32)
                    / f64::from(cap.LogicalMax - cap.LogicalMin);
                return Some((ratio * 100.0).round() as u8);
            }
        }
    }
    None
}
