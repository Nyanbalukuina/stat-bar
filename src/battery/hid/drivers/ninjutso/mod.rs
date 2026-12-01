use super::{Feature, protocols};

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage: (u16, u16),
) -> Option<(&'static str, u8, bool)> {
    if !matches!(pid, 0xae11 | 0xae1c) || usage != (0xffa0, 1) {
        return None;
    }
    let wired = pid == 0xae11;
    let (percent, charging) = protocols::oem_status(channel, wired, |reply| reply[9] == 0)?;
    Some(("Ninjutso Sora V2", percent, charging))
}
