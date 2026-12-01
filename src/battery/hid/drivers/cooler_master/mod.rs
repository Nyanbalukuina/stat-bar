use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let expected_len = match device.pid {
        0x01b7 => 33,
        0x0167 | 0x0169 => 65,
        _ => return None,
    };
    if device.usage().0 != 0xff0a
        || !device.path_text.contains("&mi_03")
        || device.input_len != expected_len
        || usize::from(device.caps.OutputReportByteLength) != expected_len
    {
        return None;
    }
    let (model, level, charging) =
        device
            .output()?
            .query(&[0, 0x46, 0x81, 0], STREAM_TIMEOUT, |reply| {
                let [0, 0x47, 0x81, model, ..] = reply else {
                    return None;
                };
                let level = *reply.get(11)?;
                ((1..=100).contains(&level)).then_some((*model, level, *reply.get(12)? != 0))
            })?;
    let name = match (device.pid, model) {
        (0x0169, _) | (0x01b7, 0x50) => "Cooler Master MM712",
        (0x0167, _) | (0x01b7, 0x70) => "Cooler Master MM731",
        _ => return None,
    };
    Some((name, Kind::Mouse, level, charging))
}
