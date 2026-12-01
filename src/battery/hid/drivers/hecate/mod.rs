use super::{ReadingParts, StreamDevice, protocols};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(device.pid, 0xd3fa..=0xd3fd) {
        return None;
    }
    protocols::oem_mouse_battery(device, "HECATE wireless mouse")
}
