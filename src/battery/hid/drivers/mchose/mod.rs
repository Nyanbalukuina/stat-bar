use super::{Kind, ReadingParts, StreamDevice};
use std::time::Duration;

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x6011
        || device.usage() != (0xff07, 0x0222)
        || device.input_len < 64
        || device.caps.OutputReportByteLength < 64
    {
        return None;
    }
    let (level, charging) = device.output()?.query(
        &[0x55, 0xaa, 1, 0, 1, 0, 1, 0x0b, 0],
        Duration::from_secs(1),
        decode,
    )?;
    Some(("MCHOSE V9 Pro 2", Kind::Headset, level, charging))
}

fn decode(reply: &[u8]) -> Option<(u8, bool)> {
    let [
        0x55,
        0xaa,
        1,
        flags,
        len,
        0,
        message,
        command,
        online,
        battery,
        ..,
    ] = reply
    else {
        return None;
    };
    if !matches!((*message, *command), (1, 0x0b) | (4, 0x22)) || *online == 0 || *len < 3 {
        return None;
    }
    let check_index = 7 + usize::from(*len);
    let checksum = match *flags {
        0 => 0,
        1 => reply
            .get(3..check_index)?
            .iter()
            .fold(0, |value, byte| value ^ byte),
        _ => return None,
    };
    if *reply.get(check_index)? != checksum {
        return None;
    }
    let level = battery & 0x7f;
    (level <= 100).then_some((level, battery & 0x80 != 0))
}
