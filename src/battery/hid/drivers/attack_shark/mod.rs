use super::{ReadingParts, StreamDevice, protocols};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0xa034 {
        return None;
    }
    protocols::semico_keyboard(device, "Attack Shark X98")
}
