use super::{Feature, ReadingParts, StreamDevice, protocols};

pub(super) fn feature_battery(channel: &Feature<'_>, pid: u16) -> Option<(&'static str, u8, bool)> {
    let name = match pid {
        0x0136 => "Hitscan Hyperlight X",
        0x0194 => "Hitscan Hyperlight N",
        _ => return None,
    };
    let (level, charging) = protocols::aurora_after(channel, true, 200)?;
    Some((name, level, charging))
}

pub(super) fn stream_battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x0200 {
        return None;
    }
    protocols::oem_mouse_battery(device, "Hitscan Hyperlight")
}
