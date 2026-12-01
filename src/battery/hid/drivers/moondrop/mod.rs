use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x0133
        || device.usage().0 != 0x000c
        || !device.path_text.contains("&mi_03&col")
        || device.input_len < 10
    {
        return None;
    }
    let level = device
        .output()?
        .query(&[0x4b, 0x80, 0x27, 0], STREAM_TIMEOUT, |reply| {
            let [0x4b, 0x80, 0x27, payload_size, _, _, _, _, 1, level, ..] = reply else {
                return None;
            };
            (*payload_size >= 6 && *level <= 100).then_some(*level)
        })?;
    Some(("MOONDROP GM01 Pro", Kind::Headset, level, false))
}
