use super::super::{Kind, ReadingParts};
use crate::battery::hid::io::Output;
use std::time::Duration;
use windows_sys::Win32::Devices::HumanInterfaceDevice::HIDP_CAPS;

#[derive(Clone, Copy)]
pub(super) enum Model {
    Arctis9,
    ArctisProWireless,
    Nova7(bool),
    NovaPro,
    NovaElite,
    GameBuds,
}

const TIMEOUT: Duration = Duration::from_millis(850);

pub(super) fn model(pid: u16, usage: (u16, u16), path: &str) -> Option<Model> {
    match pid {
        0x12c2 if path.contains("&mi_00") => Some(Model::Arctis9),
        0x1290 if path.contains("&mi_00") => Some(Model::ArctisProWireless),
        0x12e0 | 0x225d if path.contains("&mi_04") => Some(Model::NovaPro),
        0x2244 if path.contains("&mi_03") && usage.0 >= 0xff00 => Some(Model::NovaElite),
        0x230a if usage == (0xffc0, 1) => Some(Model::GameBuds),
        0x2202 | 0x2206 | 0x220a | 0x223a | 0x227a | 0x22a4 if usage == (0xffc0, 1) => {
            Some(Model::Nova7(true))
        }
        0x22a1 | 0x227e | 0x2258 | 0x229e | 0x22ad | 0x22a9 | 0x22a5 | 0x22a7
            if usage == (0xffc0, 1) =>
        {
            Some(Model::Nova7(false))
        }
        _ => None,
    }
}

pub(super) fn battery(
    path: *const u16,
    caps: &HIDP_CAPS,
    input_len: usize,
    model: Model,
) -> Option<ReadingParts> {
    let output = Output::open(path, input_len, caps.OutputReportByteLength.into())?;
    if matches!(model, Model::ArctisProWireless) {
        let get = |command| {
            let parser = |reply: &[u8]| reply.strip_prefix(&[0]).unwrap_or(reply).first().copied();
            output
                .query(&[0, command, 0xaa], TIMEOUT, parser)
                .or_else(|| output.query(&[command, 0xaa], TIMEOUT, parser))
        };
        if get(0x41)? != 4 {
            return None;
        }
        let level = get(0x40)?;
        return (level <= 4).then(|| {
            (
                "SteelSeries Arctis Pro Wireless",
                Kind::Headset,
                level * 25,
                false,
            )
        });
    }
    let (name, command) = match model {
        Model::Arctis9 => ("SteelSeries Arctis 9", [0, 0x20]),
        Model::Nova7(_) => ("SteelSeries Arctis Nova 7", [0, 0xb0]),
        Model::NovaPro => ("SteelSeries Arctis Nova Pro Wireless", [6, 0xb0]),
        Model::NovaElite => ("SteelSeries Arctis Nova Elite", [1, 0xb0]),
        Model::GameBuds => ("SteelSeries Arctis GameBuds", [0, 0xb0]),
        Model::ArctisProWireless => return None,
    };
    let (level, charging) = output.query(&command, TIMEOUT, |reply| decode(model, reply))?;
    Some((name, Kind::Headset, level, charging))
}

fn decode(model: Model, reply: &[u8]) -> Option<(u8, bool)> {
    match model {
        Model::Arctis9 => {
            let reply = reply.strip_prefix(&[0])?;
            let raw = *reply.get(3)?;
            let charging = *reply.get(4)? == 1;
            (raw != 0).then(|| {
                (
                    ((u16::from(raw.clamp(0x64, 0x9a)) - 0x64) * 100 / 54) as u8,
                    charging,
                )
            })
        }
        Model::Nova7(discrete) => {
            let [0, _, _, level, state, ..] = reply else {
                return None;
            };
            let max_level = if discrete { 4 } else { 100 };
            (*state != 0 && *level <= max_level).then(|| {
                (
                    if discrete { level * 25 } else { *level },
                    matches!(state, 1 | 2),
                )
            })
        }
        Model::NovaPro => {
            if reply.first() != Some(&6) {
                return None;
            }
            let (&level, &status) = (reply.get(6)?, reply.get(15)?);
            (status != 1 && level <= 8)
                .then(|| (((u16::from(level) * 100 + 4) / 8) as u8, status == 2))
        }
        Model::NovaElite => {
            if reply.len() < 16 || reply[..2] != [1, 0xb0] || reply[14] == 1 {
                return None;
            }
            (reply[6] <= 100).then_some((reply[6], reply[15] == 2 || reply[14] == 2))
        }
        Model::GameBuds => {
            let [0, _, _, _, left, right, left_level, right_level, ..] = reply else {
                return None;
            };
            let level = [(*left, *left_level), (*right, *right_level)]
                .into_iter()
                .filter_map(|(state, level)| (state == 3 && level <= 100).then_some(level))
                .min()?;
            Some((level, false))
        }
        Model::ArctisProWireless => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_nova_7_scales_and_out_of_case_gamebuds() {
        assert_eq!(
            decode(Model::Nova7(true), &[0, 0, 0, 3, 1]),
            Some((75, true))
        );
        assert_eq!(decode(Model::Nova7(false), &[0, 0, 0, 75, 0]), None);
        assert_eq!(
            decode(Model::Nova7(false), &[0, 0, 0, 75, 3]),
            Some((75, false))
        );
        assert_eq!(
            decode(Model::GameBuds, &[0, 0, 0, 0, 3, 0, 80, 20]),
            Some((80, false))
        );
    }
}
