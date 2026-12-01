use super::{ReadingParts, StreamDevice, protocols};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(device.pid, 0xf55d | 0xf55e) {
        return None;
    }
    protocols::oem_mouse_battery(device, "Redragon wireless mouse")
}
