use super::{Feature, protocols};

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage: (u16, u16),
) -> Option<(&'static str, u8, bool)> {
    if !matches!(pid, 0xac11 | 0xac12 | 0xac13 | 0xac1c | 0xad8c) || usage != (0xffa0, 1) {
        return None;
    }
    let wired = matches!(pid, 0xac11 | 0xac12 | 0xac13);
    let (percent, charging) = protocols::oem_status(channel, wired, |reply| reply[11] != 0)?;
    Some(("Sprime PM1", percent, charging))
}
