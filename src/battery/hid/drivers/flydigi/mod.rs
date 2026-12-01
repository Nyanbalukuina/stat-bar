use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x2401 || device.usage() != (0xffa0, 1) || device.input_len < 12 {
        return None;
    }
    let output = device.output()?;
    let get = |command, value, decode| {
        output.query(
            &[0, 0x5a, 0xa5, command, value, 0],
            STREAM_TIMEOUT,
            |reply| {
                let frame = match reply {
                    [0 | 4, 0x5a, 0xa5, ..] => &reply[1..],
                    _ => reply,
                };
                if frame.len() < 5 || frame[..3] != [0x5a, 0xa5, command] {
                    return None;
                }
                decode_flydigi(decode, frame)
            },
        )
    };
    let modern = get(7, 0, false).is_some_and(|(architecture, _)| architecture == 1);
    let (transport, battery) = get(1, 2, true)?;
    if !(if modern {
        transport <= 1
    } else {
        matches!(transport, 1 | 2)
    }) {
        return None;
    }
    let level = battery & 15;
    let state = battery >> 4;
    if level > 5 || state > 2 {
        return None;
    }
    Some((
        "Flydigi Vader 5 Pro",
        Kind::Controller,
        if state == 2 { 100 } else { level * 20 },
        state == 1,
    ))
}

fn decode_flydigi(is_battery: bool, frame: &[u8]) -> Option<(u8, u8)> {
    if !is_battery {
        return Some((u8::from(frame[3..5] == [1, 0]), 0));
    }
    if frame.len() < 12 || frame[5] != 130 {
        return None;
    }
    Some((frame[6], frame[11]))
}
