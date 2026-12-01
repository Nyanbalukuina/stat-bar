use super::Feature;

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage_page: u16,
) -> Option<(&'static str, u8, bool)> {
    if !matches!(pid, 0xd030 | 0xd031) || usage_page != 0x008c || channel.len() < 16 {
        return None;
    }
    let mut request = channel.request(&[0x51, 6]);
    let (product, percent, charging) = channel.exchange(&mut request, 40, 5, |reply| {
        (reply[..3] == [0x51, 6, 1] && reply[4..6] == [0x34, 0x34] && reply[11] <= 100).then_some((
            u16::from_le_bytes([reply[6], reply[7]]),
            reply[11],
            reply[12] == 1,
        ))
    })?;
    let name = match product {
        0xd032 | 0xd033 => "Keychron M3",
        0xd035 => "Keychron M1",
        0xd036 | 0xd03e => "Keychron M3 mini",
        0xd03b => "Keychron M2",
        0xd03d => "Keychron M2 mini",
        0xd03f => "Keychron M6",
        0xd044 => "Keychron M7",
        _ => return None,
    };
    Some((name, percent, charging))
}
