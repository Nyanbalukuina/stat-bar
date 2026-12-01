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
        0xa856 => ("WLMouse Beast X V2", false),
        0xa868 => ("WLMouse Beast X Mini Pro", false),
        0xa870 => ("WLMouse Beast X Pro", false),
        0xa880 => ("WLMouse Beast MAX", false),
        0xa885 => ("WLMouse Beast X Mini", false),
        0xa878 | 0xa879 => ("WLMouse Sword X 8K", pid == 0xa879),
        0xa883 | 0xa884 => ("WLMouse Beast X 8K", pid == 0xa884),
        _ => return None,
    };
    let (percent, charging) = protocols::aurora(channel, wired)?;
    Some((name, percent, charging))
}
