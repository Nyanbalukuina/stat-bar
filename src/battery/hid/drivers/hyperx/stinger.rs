use super::super::{Feature, Kind, ReadingParts};

pub(in crate::battery::hid::drivers) fn battery(
    channel: &Feature<'_>,
    vendor: u16,
    pid: u16,
    usage: (u16, u16),
    path: &str,
) -> Option<ReadingParts> {
    let name = match (vendor, pid) {
        (0x03f0, 0x0a93) | (0x0951, 0x170b | 0x1713) => "HyperX Cloud Stinger Core Wireless",
        (0x0951, 0x173f) => "HyperX Cloud Core Wireless DTS",
        _ => return None,
    };
    if usage != (0xff00, 1) || channel.len() < 32 || !path.contains("&mi_03") {
        return None;
    }
    let mut link_query = channel.request(&[
        0xff, 7, 0, 0xfd, 4, 0, 0, 2, 0x82, 3, 5, 0x29, 0x0f, 0, 0, 3, 0x68, 0x10, 0, 0,
    ]);
    let online = channel.exchange(&mut link_query, 20, 10, |reply| {
        (reply[0] == 0xff && reply[1..3] != [1, 0]).then_some(reply[11] == 1)
    })?;
    if !online {
        return None;
    }
    let mut query = channel.request(&[0xff, 7, 0, 0xfd, 4, 0x0c, 0xf1, 2, 1, 4, 0xf0, 0x0c]);
    let (level, charging) = channel.exchange(&mut query, 20, 10, decode)?;
    Some((name, Kind::Headset, level, charging))
}

fn decode(reply: &[u8]) -> Option<(u8, bool)> {
    if reply.len() < 13 || reply[..3] != [0xff, 0x12, 5] {
        return None;
    }
    let charging = match reply[9] {
        3 => false,
        5 => true,
        6 => return Some((100, false)),
        _ => return None,
    };
    let mv = u16::from_le_bytes([reply[11], reply[12]]);
    if !(2500..=4500).contains(&mv) {
        return None;
    }
    // The USB receiver reports cell voltage. Use its model-specific discharge and charge curves.
    let curve = if charging {
        [
            3400, 3831, 3871, 3916, 3930, 3946, 3967, 4000, 4050, 4090, 4130,
        ]
    } else {
        [
            3517, 3651, 3700, 3738, 3763, 3785, 3838, 3905, 3954, 4042, 4121,
        ]
    };
    let level = if mv <= curve[0] {
        0
    } else if let Some((index, &[low, high])) = curve
        .array_windows()
        .enumerate()
        .find(|(_, range)| mv <= range[1])
    {
        (index * 10 + usize::from((mv - low) * 10 / (high - low))) as u8
    } else {
        100
    };
    Some((level, charging))
}
