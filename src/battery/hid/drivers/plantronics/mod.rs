use super::{Kind, ReadingParts, StreamDevice};
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_millis(850);

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(device.pid, 0x02ee | 0x02f7)
        || device.usage() != (0xffa2, 3)
        || device.input_len < 14
        || device.caps.OutputReportByteLength != 64
    {
        return None;
    }
    let output = device.output()?;
    output.send(&[6, 1], TIMEOUT)?;
    let hello = |address, reply_address| {
        let command = [7, 1, 1, 0x10, 7, address, 0, 0, 1, 1, 2];
        output.query(&command, TIMEOUT, |reply| {
            matches_reply(reply, reply_address, 8, 1, 2).then_some(())
        })
    };
    let _ = hello(0, 0);
    hello(0x20, 2)?;
    let command = [7, 1, 1, 0x10, 6, 0x20, 0, 0, 2, 0x0a, 0x1a];
    let (level, charging) = output.query(&command, TIMEOUT, |reply| {
        if !matches_reply(reply, 2, 3, 0x0a, 0x1a) {
            return None;
        }
        let [level, count, charging, ..] = reply.get(11..)? else {
            return None;
        };
        if *count < 2 || level >= count {
            return None;
        }
        Some((
            (u16::from(*level) * 100 / u16::from(*count - 1)) as u8,
            *charging != 0,
        ))
    })?;
    Some((
        "Poly / Plantronics headset (BT600)",
        Kind::Headset,
        level,
        charging,
    ))
}

fn matches_reply(reply: &[u8], address: u8, op: u8, group: u8, item: u8) -> bool {
    reply.len() >= 11
        && reply[..4] == [7, 1, 1, 0x10]
        && reply[5] == address
        && reply[8..11] == [op, group, item]
}
