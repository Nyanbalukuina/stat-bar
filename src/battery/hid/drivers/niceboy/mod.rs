use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0xfa02
        || device.usage() != (1, 0)
        || !device.path_text.contains("&mi_00")
        || device.input_len != 33
        || device.caps.OutputReportByteLength != 33
    {
        return None;
    }
    let (level, charging) =
        device
            .output()?
            .query(&[5, 0x24, 0xfa, 0x48], STREAM_TIMEOUT, |reply| {
                let [5, _, 0xfa, 0x48, low, high, charging, ..] = reply else {
                    return None;
                };
                let raw = u32::from(u16::from_le_bytes([*low, *high]));
                let mv = raw * 990 / 240;
                if !(2500..=4500).contains(&mv) {
                    return None;
                }
                let level = [4200, 4100, 4000, 3900, 3800, 3700, 3500, 3400, 3200]
                    .iter()
                    .position(|&minimum| mv >= minimum)
                    .map_or(10, |index| 100 - index as u8 * 10);
                Some((level, *charging != 0))
            })?;
    Some(("Niceboy MW400", Kind::Mouse, level, charging))
}
