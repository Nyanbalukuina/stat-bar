use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let (name, usage) = match device.pid {
        0x9e22 => ("MSI VERSA 300 ELITE WIRELESS", (0xff0d, 0x00b0)),
        0x0d3b | 0x0d3c => ("MSI Clutch GM31 Lightweight Wireless", (0xff00, 1)),
        _ => return None,
    };
    if device.usage() != usage || device.input_len != 65 || device.caps.OutputReportByteLength != 65
    {
        return None;
    }
    let (level, charging) = device
        .output()?
        .query(&[0, 0x0f, 0x20], STREAM_TIMEOUT, |reply| {
            if reply.len() < 16 || reply[..3] != [0, 0x0f, 0x20] {
                return None;
            }
            let level = reply[15] & 0x7f;
            let charging = reply[15] & 0x80 != 0;
            (level <= 100 && (level != 0 || charging)).then_some((level, charging))
        })?;
    Some((name, Kind::Mouse, level, charging))
}
