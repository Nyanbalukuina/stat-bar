use super::{ReadingParts, StreamDevice, protocols};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0xa036 {
        return None;
    }
    protocols::semico_keyboard(device, "AJAZZ AK820 Max Plus")
}
