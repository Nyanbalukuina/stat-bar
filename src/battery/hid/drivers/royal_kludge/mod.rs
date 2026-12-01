use super::{Kind, ReadingParts, StreamDevice};
use std::time::Duration;

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let page = match device.pid {
        0x00a5 | 0x00e5 => 0xfff2,
        0x00a6 | 0x00e6 => 0xff00,
        _ => return None,
    };
    if device.usage() != (page, 1)
        || device.input_len != 65
        || device.caps.OutputReportByteLength != 65
    {
        return None;
    }
    let (level, charging) =
        device
            .output()?
            .query(&[0, 1, 1, 2, 1], Duration::from_millis(600), |frame| {
                let reply = frame.strip_prefix(&[0])?;
                if reply.len() < 11
                    || reply[0] & 0x1f != 1
                    || reply[1] & 0x0f != 1
                    || reply[2] != 2
                    || reply[3] & 0x10 == 0
                {
                    return None;
                }
                let level = u16::from_le_bytes([reply[6], reply[7]]);
                (level <= 100).then_some((level as u8, reply[10] != 0 || page == 0xfff2))
            })?;
    Some(("Royal Kludge MG6 Pro", Kind::Mouse, level, charging))
}
