use super::Feature;

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage: (u16, u16),
) -> Option<(&'static str, u8, bool)> {
    if usage != (0xff05, 1) || channel.len() != 64 {
        return None;
    }
    let name = match pid {
        0x1011 => "VAXEE ZYGEN NP-01S V2",
        0x2002 => "VAXEE 8K wireless mouse",
        0x1002 => "VAXEE 4K wireless mouse",
        _ => return None,
    };
    let read = |command| {
        let mut request = channel.request(&[0x0e, 0xa5, command, 1, 1]);
        channel.exchange(&mut request, 100, 2, |reply| {
            (reply[..3] == [0x0e, 0xa5, command] && reply[4] == 1).then_some(reply[5])
        })
    };
    let level = read(0x0b)?;
    if level > 20 {
        return None;
    }
    Some((name, level * 5, read(0x10) == Some(1)))
}
