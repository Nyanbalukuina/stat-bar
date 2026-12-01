use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let page = device.usage().0;
    if !matches!(device.pid, 0x8005 | 0x8006)
        || (page < 0xff00 && page != 0x00ff)
        || device.caps.OutputReportByteLength != 65
        || device.input_len < 4
    {
        return None;
    }
    let level = device
        .output()?
        .query(&[0, 0xa5, 3], STREAM_TIMEOUT, |reply| {
            let [0, lo, hi, level, ..] = reply else {
                return None;
            };
            let mv = u16::from_le_bytes([*lo, *hi]);
            if !(3000..=4500).contains(&mv) {
                return None;
            }
            Some(if (1..=100).contains(level) {
                *level
            } else {
                estimate(mv)
            })
        })?;
    Some(("ZOWIE EC-CW", Kind::Mouse, level, device.pid == 0x8005))
}

fn estimate(millivolts: u16) -> u8 {
    const POINTS: [(u16, u16); 6] = [
        (3500, 0),
        (3680, 10),
        (3760, 25),
        (3890, 50),
        (4000, 75),
        (4200, 100),
    ];
    if millivolts <= 3500 {
        return 0;
    }
    for &[(lower, start), (upper, end)] in POINTS.array_windows() {
        if millivolts <= upper {
            let width = upper - lower;
            return (start + ((millivolts - lower) * (end - start) + width / 2) / width) as u8;
        }
    }
    100
}
