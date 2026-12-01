use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};
use std::time::Duration;

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if matches!(device.pid, 0x1b84 | 0x1afa) {
        return headset(device);
    }
    if device.usage().0 < 0xff00 || device.input_len < 12 || device.caps.OutputReportByteLength < 12
    {
        return None;
    }
    let (name, kind, offset, scale, interface) = match device.pid {
        0x1a85 | 0x1a83 => ("ASUS ROG Azoth", Kind::Keyboard, 6, 1, 1),
        0x1b3f => ("ASUS ROG Azoth Extreme", Kind::Keyboard, 6, 1, 1),
        0x1cef => ("ASUS ROG Azoth Extreme SE", Kind::Keyboard, 6, 1, 1),
        0x1c25 | 0x1c24 => ("ASUS ROG Azoth X", Kind::Keyboard, 6, 1, 1),
        0x193e | 0x193c => ("ASUS ROG Falchion", Kind::Keyboard, 11, 1, 1),
        0x1aae => ("ASUS ROG Strix Scope II 96", Kind::Keyboard, 6, 1, 1),
        0x1b78 => ("ASUS ROG Strix Scope II 96 RX", Kind::Keyboard, 6, 1, 1),
        0x18e5 | 0x18e3 => ("ASUS ROG Chakram", Kind::Mouse, 5, 25, 0),
        0x1a1a | 0x1a18 => ("ASUS ROG Chakram X", Kind::Mouse, 5, 1, 0),
        0x18a0 => ("ASUS ROG Gladius II Wireless", Kind::Mouse, 5, 25, 2),
        0x197f | 0x197d => ("ASUS ROG Gladius III Wireless", Kind::Mouse, 5, 1, 0),
        0x1a72 | 0x1a70 => ("ASUS ROG Gladius III Aimpoint", Kind::Mouse, 5, 1, 0),
        0x1a94 | 0x1a92 => ("ASUS ROG Harpe Ace Aim Lab Edition", Kind::Mouse, 5, 1, 0),
        0x1b67 => ("ASUS ROG Harpe Ace Extreme", Kind::Mouse, 5, 1, 0),
        0x1b63 => ("ASUS ROG Harpe Ace Mini", Kind::Mouse, 5, 1, 0),
        0x1c69 => ("ASUS ROG Harpe II Ace", Kind::Mouse, 5, 1, 0),
        0x1960 | 0x195e => ("ASUS ROG Keris Wireless", Kind::Mouse, 5, 25, 0),
        0x1a68 | 0x1a66 => ("ASUS ROG Keris Wireless Aimpoint", Kind::Mouse, 5, 1, 0),
        0x1b16 => ("ASUS ROG Keris II Ace", Kind::Mouse, 5, 1, 0),
        0x1c0c => ("ASUS ROG Keris II Origin", Kind::Mouse, 5, 1, 0),
        0x1908 | 0x1906 => ("ASUS ROG Pugio II", Kind::Mouse, 5, 25, 0),
        0x1979 | 0x1977 => ("ASUS ROG Spatha X", Kind::Mouse, 5, 1, 0),
        0x18b4 => ("ASUS ROG Strix Carry", Kind::Mouse, 7, 25, 1),
        0x1949 | 0x1947 => ("ASUS ROG Strix Impact II Wireless", Kind::Mouse, 5, 25, 0),
        _ => return None,
    };
    if !device.path_text.contains(&format!("&mi_{interface:02x}")) {
        return None;
    }
    let command = if kind == Kind::Keyboard { 1 } else { 7 };
    let (level, charging) =
        device
            .output()?
            .query(&[0, 0x12, command], STREAM_TIMEOUT, |reply| {
                if reply.len() < 12 || reply[..3] != [0, 0x12, command] {
                    return None;
                }
                let level = reply[offset].checked_mul(scale)?;
                let charging = if kind == Kind::Keyboard {
                    reply[9] == 1
                } else {
                    reply[10] != 0
                };
                (level <= 100 && (kind == Kind::Keyboard || level > 0)).then_some((level, charging))
            })?;
    Some((name, kind, level, charging))
}

fn headset(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.usage() != (0xff00, 1) || !device.path_text.contains("&mi_03") || device.input_len < 8
    {
        return None;
    }
    let output = device.output()?;
    let get = |command, offset| {
        output.query(
            &[0xcc, 0x12, command],
            Duration::from_millis(1200),
            |reply| {
                if reply.len() < 8
                    || reply[..3] != [0xcc, 0x12, command]
                    || reply[5..7] == [0xff, 0xaa]
                {
                    return None;
                }
                reply.get(offset).copied()
            },
        )
    };
    let level = get(7, 6)?;
    if level > 100 {
        return None;
    }
    let name = if device.pid == 0x1b84 {
        "ASUS ROG Pelta"
    } else {
        "ASUS ROG Delta II"
    };
    Some((name, Kind::Headset, level, get(8, 5) == Some(1)))
}
