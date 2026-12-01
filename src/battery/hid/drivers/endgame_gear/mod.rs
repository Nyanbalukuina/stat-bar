use super::Feature;

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    usage: (u16, u16),
) -> Option<(&'static str, u8, bool)> {
    if pid != 0x1970 || usage != (0xff01, 2) || channel.len() < 64 {
        return None;
    }
    let query = |command, target| {
        let mut request = channel.request(&[0xa1, command, target, 0]);
        channel.exchange(&mut request, 150, 3, |reply| {
            (reply[0] == 0xa1 && reply[1] != 3)
                .then_some((reply[1], [reply[16], reply[17], reply[18], reply[19]]))
        })
    };
    let result = query(0xb4, 0);
    let (status, [level, _, _, _]) = match result {
        Some((1 | 8 | 0x11, _)) => result?,
        _ => {
            let _ = query(0x0f, 1);
            let _ = query(0x0f, 0x0f);
            query(0xb4, 0)?
        }
    };
    if status != 1 || level > 100 {
        return None;
    }
    let name = match query(0x0e, 0) {
        Some((1, [0x67, 0x33, 0x72, 0x19])) => "Endgame Gear OP1w 4K",
        Some((1, [0x67, 0x33, 0x84, 0x19])) => "Endgame Gear OP1w 4K v2",
        Some((1, [0x67, 0x33, 0x68, 0x19])) => "Endgame Gear XM2w 4K",
        Some((1, [0x67, 0x33, 0x82, 0x19])) => "Endgame Gear XM2w 4K v2",
        _ => "Endgame Gear 4K wireless mouse",
    };
    Some((name, level, false))
}
