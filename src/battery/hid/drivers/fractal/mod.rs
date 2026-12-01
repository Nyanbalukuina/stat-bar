use super::{Kind, ReadingParts, StreamDevice};
use std::time::Duration;

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(device.pid, 0x0001 | 0x2001)
        || device.usage() != (0xff00, 1)
        || device.input_len < 24
        || device.caps.OutputReportByteLength < 4
    {
        return None;
    }
    let output = device.output()?;
    let state = |target, offset| {
        output.query(&[2, target, 0x21], Duration::from_secs(1), |reply| {
            if reply.len() < 24 || reply[..3] != [2, target, 0x21] {
                return None;
            }
            Some((reply[offset], reply[23] == 1))
        })
    };
    if device.pid == 1 && state(0x11, 4)?.0 != 1 {
        return None;
    }
    let (level, charging) = state(0xf1, 15)?;
    (level <= 100).then_some(("Fractal Design Scape", Kind::Headset, level, charging))
}
