mod g435;
mod g735;

use super::super::{Kind, Level, Reading, classify, io::Channel};
use super::{ReadingParts, StreamDevice};
use std::time::{Duration, Instant};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HIDP_CAPS, HidD_GetProductString};

// Long HID++ 2.0 reports and the ROOT feature, per the Logitech specification.
// https://github.com/Logitech/cpg-docs/tree/master/hidpp20
const REPORT: u8 = 0x11;
const SIZE: usize = 20;
const TIMEOUT: Duration = Duration::from_millis(350);

pub(super) fn headset_battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    match device.pid {
        0x0ad8 => g735::battery(device),
        0x0adf => g435::battery(device),
        _ => None,
    }
}

pub(in crate::battery::hid) fn read(
    path: *const u16,
    path_text: &str,
    id: &str,
    caps: &HIDP_CAPS,
) -> Option<Vec<Reading>> {
    if !matches!(
        (caps.UsagePage, caps.Usage),
        (0xff00, 2) | (0xff43, 0x0202 | 0x0302)
    ) || caps.InputReportByteLength != SIZE as u16
        || caps.OutputReportByteLength != SIZE as u16
    {
        return None;
    }
    let channel = Channel::open(path, true)?;
    let mut product = [0_u16; 128];
    let product = if unsafe {
        HidD_GetProductString(
            channel.file.0,
            product.as_mut_ptr().cast(),
            size_of_val(&product) as u32,
        )
    } {
        String::from_utf16_lossy(product.split(|&unit| unit == 0).next().unwrap_or_default())
    } else {
        String::new()
    };
    let pid = path_text
        .split_once("pid_")
        .and_then(|(_, tail)| tail.get(..4))
        .and_then(|hex| u16::from_str_radix(hex, 16).ok());
    let headset = match pid {
        Some(0x0a66) => Some(("Logitech G533", [3330, 3680, 3750, 3790, 3850, 4200])),
        Some(0x0ac4) => Some(("Logitech G535", [3310, 3664, 3730, 3766, 3817, 4175])),
        _ => None,
    };
    let receiver = headset.is_none()
        && (product.to_ascii_lowercase().contains("receiver")
            || matches!(
                pid,
                Some(
                    0xc52b | 0xc532 | 0xc537 | 0xc539 | 0xc541 | 0xc547 | 0xc548 | 0xc549 | 0xc54f
                )
            ));
    let slots: &[u8] = if caps.Usage == 0x0302 {
        &[1]
    } else if receiver {
        &[1, 2, 3, 4, 5, 6]
    } else {
        &[0xff, 1]
    };
    let mut hid = Hidpp {
        channel,
        software_id: 1,
    };
    let mut readings = Vec::new();
    for &slot in slots {
        let Some(pong) = hid.call(slot, 0, 1, &[0, 0, 0x5a]) else {
            continue;
        };
        if pong[4] < 2 || pong[6] != 0x5a {
            continue;
        }
        let Some((level, charging)) = hid.battery(slot).or_else(|| {
            let (_, curve) = headset?;
            hid.adc_battery(slot, curve)
        }) else {
            continue;
        };
        let (name, kind) = if let Some((name, _)) = headset {
            (name.into(), Kind::Headset)
        } else {
            hid.name_and_kind(slot, &product, receiver)
        };
        let key = hid
            .feature(slot, 3)
            .and_then(|feature| hid.call(slot, feature, 0, &[]))
            .and_then(|reply| {
                let unit = u32::from_be_bytes(reply[5..9].try_into().ok()?);
                (unit != 0).then(|| format!("hidpp:unit:{unit:08x}"))
            })
            .unwrap_or_else(|| format!("{id}:hidpp:{slot:02x}"));
        readings.push(Reading {
            id: key,
            name,
            kind,
            level,
            charging,
        });
        if !receiver {
            break;
        }
    }
    Some(readings)
}

struct Hidpp {
    channel: Channel,
    software_id: u8,
}

impl Hidpp {
    fn call(&mut self, slot: u8, feature: u8, function: u8, args: &[u8]) -> Option<[u8; SIZE]> {
        self.software_id = self.software_id % 15 + 1;
        let code = function << 4 | self.software_id;
        let mut frame = [0; SIZE];
        frame[..4].copy_from_slice(&[REPORT, slot, feature, code]);
        frame[4..4 + args.len()].copy_from_slice(args);
        if self.channel.transfer(&mut frame, true, TIMEOUT)? != SIZE {
            return None;
        }
        let deadline = Instant::now() + TIMEOUT;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            if self.channel.transfer(&mut frame, false, remaining)? != SIZE
                || frame[..2] != [REPORT, slot]
            {
                continue;
            }
            if frame[2..4] == [feature, code] {
                return Some(frame);
            }
            if frame[2..5] == [0xff, feature, code] {
                return None;
            }
        }
        None
    }

    fn feature(&mut self, slot: u8, id: u16) -> Option<u8> {
        let index = self.call(slot, 0, 0, &id.to_be_bytes())?[4];
        (index != 0).then_some(index)
    }

    fn battery(&mut self, slot: u8) -> Option<(Level, bool)> {
        for (id, function) in [(0x1004, 1), (0x1000, 0)] {
            if let Some(index) = self.feature(slot, id)
                && let Some(reply) = self.call(slot, index, function, &[])
                && let Some(level) = decode_battery(id, reply[4], reply[5], reply[6])
            {
                return Some(level);
            }
        }
        None
    }

    fn adc_battery(&mut self, slot: u8, curve: [u16; 6]) -> Option<(Level, bool)> {
        let index = self.feature(slot, 0x1f20)?;
        let reply = self.call(slot, index, 0, &[])?;
        let mv = u16::from_be_bytes([reply[4], reply[5]]);
        if !matches!(reply[6], 1 | 3 | 7) || !(2500..=4500).contains(&mv) {
            return None;
        }
        let mut percent = 100;
        let levels = [0, 5, 20, 30, 50, 100];
        if reply[6] != 7 {
            for (index, &[low, high]) in curve.array_windows().enumerate() {
                if mv <= high {
                    let fraction = u32::from(mv.saturating_sub(low))
                        * u32::from(levels[index + 1] - levels[index]);
                    percent = levels[index] + (fraction / u32::from(high - low)) as u8;
                    break;
                }
            }
        }
        Some((Level::Percent(percent), reply[6] == 3))
    }

    fn name_and_kind(&mut self, slot: u8, product: &str, receiver: bool) -> (String, Kind) {
        let mut name = String::new();
        let mut kind = Kind::Other;
        if let Some(feature) = self.feature(slot, 5) {
            let count = self
                .call(slot, feature, 0, &[])
                .map_or(0, |response| response[4].min(64));
            let mut bytes = Vec::new();
            while bytes.len() < usize::from(count) {
                let Some(reply) = self.call(slot, feature, 1, &[bytes.len() as u8]) else {
                    break;
                };
                let remaining = usize::from(count) - bytes.len();
                bytes.extend_from_slice(&reply[4..4 + remaining.min(16)]);
            }
            name = String::from_utf8_lossy(&bytes)
                .trim_matches(char::from(0))
                .to_owned();
            kind = match self.call(slot, feature, 2, &[]).map(|response| response[4]) {
                Some(0 | 2) => Kind::Keyboard,
                Some(3..=5) => Kind::Mouse,
                Some(8) => Kind::Headset,
                Some(0x0b | 0x0c) => Kind::Controller,
                _ => Kind::Other,
            };
        }
        if name.is_empty() {
            name = if receiver || product.is_empty() {
                "Logitech wireless device"
            } else {
                product
            }
            .to_owned();
        }
        if kind == Kind::Other {
            kind = classify(&name);
        }
        (name, kind)
    }
}

fn decode_battery(id: u16, percent: u8, flags: u8, state: u8) -> Option<(Level, bool)> {
    if percent > 100 || state > 4 {
        return None;
    }
    let charging = matches!(state, 1 | 2 | 3) || (id == 0x1000 && state == 4);
    let level = if state == 3 {
        Level::Percent(100)
    } else if id == 0x1004 && percent == 0 {
        match flags & 0x0f {
            8..=15 => Level::Coarse("Full"),
            4..=7 => Level::Coarse("Good"),
            2..=3 => Level::Coarse("Low"),
            1 => Level::Coarse("Critical"),
            _ => Level::Percent(0),
        }
    } else {
        Level::Percent(percent)
    };
    Some((level, charging))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_percentage_coarse_level_and_charge_state() {
        assert_eq!(
            decode_battery(0x1004, 0, 4, 0),
            Some((Level::Coarse("Good"), false))
        );
        assert_eq!(
            decode_battery(0x1000, 78, 0, 1),
            Some((Level::Percent(78), true))
        );
        assert_eq!(
            decode_battery(0x1000, 0, 0, 3),
            Some((Level::Percent(100), true))
        );
        assert_eq!(decode_battery(0x1004, 255, 0, 0), None);
    }
}
