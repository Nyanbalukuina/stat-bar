use super::{Kind, ReadingParts, StreamDevice};
use std::time::Duration;

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let (name, level, charging) = match device.pid {
        0x100b if device.usage() == (0xfff0, 0x0040) && device.input_len >= 37 => {
            let (level, charging) =
                device
                    .output()?
                    .query(&[0x0f, 3], Duration::from_millis(1200), |reply| {
                        (reply.len() >= 37 && reply[0] == 0x12 && reply[36] <= 100)
                            .then(|| (reply[36], reply[35] == 1))
                    })?;
            ("GameSir Cyclone 2", level, charging)
        }
        0x1098 | 0x100f | 0x1040 if device.usage().0 == 0xff7a && device.input_len >= 20 => {
            let level =
                device
                    .output()?
                    .query(&[0, 1, 1], Duration::from_millis(800), |reply| {
                        let frame = reply.strip_prefix(&[0]).unwrap_or(reply);
                        (frame.len() >= 19 && frame[0] == 1 && frame[18] <= 100).then(|| frame[18])
                    })?;
            ("GameSir Nova", level, false)
        }
        _ => return None,
    };
    Some((name, Kind::Controller, level, charging))
}
