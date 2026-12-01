use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice, protocols};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let pid = device.pid;
    let page = device.usage().0;
    if pid == 0x2b2a && device.usage() == (0xff02, 2) {
        return protocols::oem_mouse_battery(device, "Corsair Sabre V2 Pro Ultralight Wireless");
    }
    if matches!(
        pid,
        0x1b1c
            | 0x1b27
            | 0x0a14
            | 0x0a16
            | 0x0a17
            | 0x0a1d
            | 0x0a1a
            | 0x1b2a
            | 0x1b23
            | 0x1b29
            | 0x0a55
            | 0x0a51
            | 0x0a52
            | 0x0a38
            | 0x0a4f
            | 0x0a2b
            | 0x0a75
            | 0x0a56
    ) && matches!(page, 0xffc5 | 0xff00)
    {
        let (level, charging) = device
            .output()?
            .query(&[0xc9, 0x64], STREAM_TIMEOUT, |reply| legacy_reply(reply))?;
        return Some(("Corsair wireless headset", Kind::Headset, level, charging));
    }

    let (name, kind) = match pid {
        0x1bdc => ("Corsair Dark Core RGB Pro SE", Kind::Mouse),
        0x2b00 => ("Corsair Scimitar Elite SE Wireless", Kind::Mouse),
        0x0a97 => ("Corsair HS80 MAX Wireless", Kind::Headset),
        _ => return None,
    };
    let output_len = device.caps.OutputReportByteLength;
    if !matches!(output_len, 64 | 65)
        || !matches!(device.input_len, 64 | 65)
        || !(page == 0xff42 || (pid == 0x2b00 && page >= 0xff00))
    {
        return None;
    }
    let output = device.output()?;
    let get = |target, property, plain| {
        let prefixed = [0, 2, target, 2, property];
        let short = [0, target, 2, property];
        let (command, offset) = if plain {
            (&short[..], 1)
        } else if output_len == 64 {
            (&prefixed[1..], 1)
        } else {
            (&prefixed[..], 2)
        };
        output.query(command, STREAM_TIMEOUT, |reply| {
            let [source, 2, 0, a, b, c, d, ..] = reply.get(offset..)? else {
                return None;
            };
            if *source != if target == 8 { 0 } else { 1 } {
                return None;
            }
            Some(u32::from_le_bytes([*a, *b, *c, *d]))
        })
    };
    let targets: &[u8] = if kind == Kind::Headset {
        &[9, 10, 11, 8]
    } else {
        &[9, 10, 11]
    };
    for &target in targets {
        for plain in [false, true] {
            if pid == 0x1bdc && get(target, 0x12, plain) != Some(0x1b7e) {
                continue;
            }
            if let Some(level @ 1..=1000) = get(target, 0x0f, plain) {
                let charging = matches!(get(target, 0x10, plain), Some(1 | 3));
                return Some((name, kind, ((level + 5) / 10) as u8, charging));
            }
        }
    }
    None
}

fn legacy_reply(reply: &[u8]) -> Option<(u8, bool)> {
    let [0x64, _, level, _, status, ..] = reply else {
        return None;
    };
    let level = level & 0x7f;
    (level <= 100 && matches!(*status, 1 | 2 | 4 | 5)).then_some((level, matches!(*status, 4 | 5)))
}

#[cfg(test)]
mod tests {
    use super::legacy_reply;

    #[test]
    fn distinguishes_void_response_from_the_request_and_an_offline_headset() {
        assert_eq!(
            legacy_reply(&[0x64, 0, 0x80 | 76, 0xb1, 5]),
            Some((76, true))
        );
        assert_eq!(legacy_reply(&[0x64, 0, 76, 0xb1, 0]), None);
        assert_eq!(legacy_reply(&[0xc9, 0x64, 76, 0xb1, 5]), None);
    }
}
