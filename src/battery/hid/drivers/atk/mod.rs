use super::{ReadingParts, StreamDevice, protocols};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(
        device.pid,
        0xf505 | 0xf506 | 0xf58a | 0xf58c | 0xf58e | 0xf58f
    ) {
        return None;
    }
    protocols::oem_mouse_battery(device, "VXE Dragonfly R1")
}
