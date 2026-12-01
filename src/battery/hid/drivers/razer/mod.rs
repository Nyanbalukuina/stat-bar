mod barracuda;
mod headset;

pub(super) use headset::{
    feature_battery as headset_feature_battery, stream_battery as headset_battery,
};

use super::super::File;
use std::{thread, time::Duration};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HidD_GetAttributes, HidD_GetFeature, HidD_SetFeature,
};

// Protocol and device IDs: OpenRazer's mouse driver and supported-device table.
// https://github.com/openrazer/openrazer/blob/master/driver/razermouse_driver.c
// https://github.com/openrazer/openrazer#mice
const VENDOR_ID: u16 = 0x1532;
const REPORT_LEN: usize = 91; // Windows prepends the HID report ID to the 90-byte payload.
const POWER_CLASS: u8 = 0x07;
const BATTERY_LEVEL: u8 = 0x80;
const CHARGING_STATUS: u8 = 0x84;
const CHECKSUM_INDEX: usize = 89;
type Report = [u8; REPORT_LEN];

struct Receiver {
    name: &'static str,
    transaction: u8,
    rechargeable: bool,
}

fn receiver(product_id: u16) -> Option<Receiver> {
    let (name, transaction, rechargeable) = match product_id {
        0x0072 => ("Razer Mamba Wireless", 0x3f, true),
        0x007b => ("Razer Viper Ultimate", 0xff, true),
        0x007d => ("Razer DeathAdder V2 Pro", 0x3f, true),
        0x0083 => ("Razer Basilisk X HyperSpeed", 0xff, false),
        0x0088 => ("Razer Basilisk Ultimate", 0x1f, true),
        0x0062 => ("Razer Atheris", 0x1f, false),
        0x006f => ("Razer Lancehead Wireless", 0x1f, true),
        0x0077 => ("Razer Pro Click", 0x1f, true),
        0x0090 => ("Razer Naga Pro", 0x1f, true),
        0x0094 => ("Razer Orochi V2", 0x1f, false),
        0x009a => ("Razer Pro Click Mini", 0x1f, false),
        0x009c => ("Razer DeathAdder V2 X HyperSpeed", 0x1f, false),
        0x009f => ("Razer Viper Mini Signature Edition", 0x1f, true),
        0x00a6 => ("Razer Viper V2 Pro", 0x1f, true),
        0x00a8 => ("Razer Naga V2 Pro", 0x1f, true),
        0x00ab => ("Razer Basilisk V3 Pro", 0x1f, true),
        0x00b0 => ("Razer Cobra Pro", 0x1f, true),
        0x00b4 => ("Razer Naga V2 HyperSpeed", 0x1f, false),
        0x00b7 | 0x00c3 => ("Razer DeathAdder V3 Pro", 0x1f, true),
        0x00b8 => ("Razer Viper V3 HyperSpeed", 0x1f, false),
        0x00b9 => ("Razer Basilisk V3 X HyperSpeed", 0x1f, false),
        0x00bf => ("Razer DeathAdder V4 Pro", 0x1f, true),
        0x00c1 => ("Razer Viper V3 Pro", 0x1f, true),
        0x00c5 => ("Razer DeathAdder V3 HyperSpeed", 0x1f, true),
        0x00cd => ("Razer Basilisk V3 Pro 35K", 0x1f, true),
        0x00e6 => ("Razer Viper V4 Pro", 0x1f, true),
        _ => return None,
    };
    Some(Receiver {
        name,
        transaction,
        rechargeable,
    })
}

pub(super) fn battery(file: &File, caps: &HIDP_CAPS) -> Option<(&'static str, u8, bool)> {
    if usize::from(caps.FeatureReportByteLength) != REPORT_LEN {
        return None;
    }
    let mut attributes = HIDD_ATTRIBUTES {
        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    if !unsafe { HidD_GetAttributes(file.0, &mut attributes) } || attributes.VendorID != VENDOR_ID {
        return None;
    }
    let model = receiver(attributes.ProductID)?;
    let raw = query(file, model.transaction, BATTERY_LEVEL)?;
    let charging = model.rechargeable && query(file, model.transaction, CHARGING_STATUS) == Some(1);
    let percent = ((u16::from(raw) * 100 + 127) / 255) as u8;
    Some((model.name, percent, charging))
}

fn checksum(report: &Report) -> u8 {
    report[3..CHECKSUM_INDEX]
        .iter()
        .fold(0, |sum, byte| sum ^ byte)
}

fn request(transaction: u8, command: u8) -> Report {
    let mut report = [0; REPORT_LEN];
    report[2] = transaction;
    report[6..9].copy_from_slice(&[2, POWER_CLASS, command]);
    report[CHECKSUM_INDEX] = checksum(&report);
    report
}

fn matches_request(reply: &Report, request: &Report) -> bool {
    reply[0] == request[0]
        && reply[2..9] == request[2..9]
        && reply[CHECKSUM_INDEX] == checksum(reply)
}

fn query(file: &File, transaction: u8, command: u8) -> Option<u8> {
    let mut request = request(transaction, command);
    let mut send_request = true;
    for _ in 0..3 {
        if send_request
            && !unsafe { HidD_SetFeature(file.0, request.as_mut_ptr().cast(), REPORT_LEN as u32) }
        {
            return None;
        }
        thread::sleep(Duration::from_millis(15));
        let mut reply = [0; REPORT_LEN];
        send_request = true;
        if !unsafe { HidD_GetFeature(file.0, reply.as_mut_ptr().cast(), REPORT_LEN as u32) }
            || !matches_request(&reply, &request)
        {
            continue;
        }
        match reply[1] {
            0x01 => send_request = false, // Busy. Read again without replacing the pending query.
            0x02 => return Some(reply[10]),
            0x04 => {} // Receiver timed out. Retry in case the mouse is waking up.
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_request_uses_windows_report_id_and_payload_checksum() {
        let report = request(0x3f, BATTERY_LEVEL);
        assert_eq!(&report[..11], &[0, 0, 0x3f, 0, 0, 0, 2, 7, 0x80, 0, 0]);
        assert_eq!(report[89], 0x85);
    }

    #[test]
    fn rejects_corrupted_and_unrelated_replies() {
        let request = request(0x1f, BATTERY_LEVEL);
        let mut reply = request;
        reply[1] = 2;
        reply[10] = 200;
        reply[89] = 0x4d;
        assert!(matches_request(&reply, &request));
        reply[2] = 0xff;
        assert!(!matches_request(&reply, &request));
        reply[2] = 0x1f;
        reply[10] ^= 1;
        assert!(!matches_request(&reply, &request));
    }
}
