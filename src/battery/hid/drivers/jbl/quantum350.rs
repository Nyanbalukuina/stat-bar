use super::super::{Feature, Kind, ReadingParts};

pub(in crate::battery::hid::drivers) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage: (u16, u16),
    path: &str,
) -> Option<ReadingParts> {
    if pid != 0x206b || usage != (1, 0) || !path.contains("&mi_03") || channel.get(0x68)?[1] != 1 {
        return None;
    }
    let percent = channel.get(0x49)?[1];
    (percent <= 100).then_some(("JBL Quantum 350 Wireless", Kind::Headset, percent, false))
}
