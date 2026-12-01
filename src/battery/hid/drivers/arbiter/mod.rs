use super::{Feature, protocols};

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage_page: u16,
) -> Option<(&'static str, u8, bool)> {
    if usage_page != 0xffff {
        return None;
    }
    let (name, wired) = match pid {
        0x0009 | 0x000a => ("Arbiter Studio Akitsu", pid == 0x0009),
        0x0038 | 0x0039 => ("Arbiter Studio Akitsu 3950", pid == 0x0038),
        0x0066 | 0x0067 => ("Arbiter Studio Akitsu Medium", pid == 0x0066),
        _ => return None,
    };
    let (level, charging) = protocols::aurora(channel, wired)?;
    Some((name, level, charging))
}
