use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(device.pid, 0x00e3 | 0x00ea)
        || device.usage() != (0xff1c, 0x0092)
        || device.input_len != 64
        || device.caps.OutputReportByteLength != 64
    {
        return None;
    }
    let command = [4, 0x72, 0, 0x1a, 3, 0, 0, 0x55];
    let (level, charging) = device.output()?.query(&command, STREAM_TIMEOUT, |reply| {
        if reply.len() < 10 || reply[0] != 4 || reply[3] != 0x1a || reply[8] > 100 {
            return None;
        }
        Some((reply[8], reply[9] != 0))
    })?;
    Some(("CHERRY MX 3.0S Wireless", Kind::Keyboard, level, charging))
}
