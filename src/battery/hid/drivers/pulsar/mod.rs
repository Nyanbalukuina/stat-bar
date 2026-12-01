use super::Feature;

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage: (u16, u16),
) -> Option<(&'static str, u8, bool)> {
    if usage != (0xffff, 1) || channel.len() != 65 {
        return None;
    }
    let (name, wired) = match pid {
        0x3402 => ("Pulsar X2 V3", true),
        0x3406 => ("Pulsar X2 V3 eS", true),
        0x5402 | 0x5403 => ("Pulsar wireless mouse", false),
        _ => return None,
    };
    // PulsarBattery's Sonix64 protocol, with a little-endian request checksum.
    let mut request = channel.request(&[0, 0, 0x08, 0x81, 0x01]);
    let checksum: u16 = request[1..63].iter().copied().map(u16::from).sum();
    request[63..65].copy_from_slice(&checksum.to_le_bytes());
    let percent = channel.exchange(&mut request, 50, 6, |reply| {
        (reply[1..5] == [1, 0x08, 0x81, 1] && reply[7] <= 100).then_some(reply[7])
    })?;
    (percent > 0 || wired).then_some((name, percent, false))
}
