use super::super::{Kind, ReadingParts, StreamDevice};
use std::{
    sync::atomic::{AtomicU16, Ordering},
    time::Duration,
};

// USB battery command and event framing documented by the INZONE protocol projects.
// https://github.com/kinako19/inzone-buds-battery-tray
static TRANSACTION: AtomicU16 = AtomicU16::new(2);

pub(in crate::battery::hid::drivers) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let (name, buds) = match device.pid {
        0x0ec2 => ("Sony INZONE Buds", true),
        0x0ebf => ("Sony INZONE H5", false),
        0x0fa8 => ("Sony INZONE H9 II", false),
        _ => return None,
    };
    if device.usage().0 != 0xff04
        || device.caps.OutputReportByteLength < 64
        || device.input_len < if buds { 20 } else { 16 }
    {
        return None;
    }
    let tid = TRANSACTION
        .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| {
            Some(id.checked_add(1).unwrap_or(2))
        })
        .ok()?;
    let (percent, charging) =
        device
            .output()?
            .query(&request(tid), Duration::from_millis(1500), |reply| {
                battery_level(payload(reply, tid)?, buds)
            })?;
    Some((name, Kind::Headset, percent, charging))
}

fn request(tid: u16) -> [u8; 14] {
    let [lo, hi] = tid.to_le_bytes();
    let mut command = [2, 12, 1, 0, 0xfc, 8, 0x96, 0xc3, 0x41, 4, 1, lo, hi, 0];
    command[13] = sum(&command[6..13]);
    command
}

fn payload(reply: &[u8], tid: u16) -> Option<&[u8]> {
    let [
        2,
        len,
        4,
        0xff,
        _,
        0,
        0x96,
        0xc3,
        address,
        4,
        0x10 | 0xa0,
        lo,
        hi,
        ..,
    ] = reply
    else {
        return None;
    };
    let end = usize::from(*len) + 1;
    if !(13..=63).contains(&end)
        || *address >> 4 != 1
        || [*lo, *hi] != tid.to_le_bytes()
        || sum(reply.get(5..end)?) != *reply.get(end)?
    {
        return None;
    }
    reply.get(13..end)
}

fn sum(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0, u8::wrapping_add)
}

fn battery_level(payload: &[u8], buds: bool) -> Option<(u8, bool)> {
    if buds {
        let [_, left, _, right, _, _, ..] = payload else {
            return None;
        };
        let level = [*left, *right]
            .into_iter()
            .filter(|level| *level <= 100)
            .min()?;
        return Some((level, false));
    }
    let [status, level, ..] = payload else {
        return None;
    };
    (*level <= 100).then_some((*level, *status != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buds_uses_lower_active_level_and_ignores_the_case() {
        assert_eq!(
            battery_level(&[0, 80, 0, 72, 0, 10], true),
            Some((72, false))
        );
        assert_eq!(
            battery_level(&[0, 255, 0, 72, 0, 10], true),
            Some((72, false))
        );
        assert_eq!(battery_level(&[0, 255, 0, 255, 0, 90], true), None);
        assert_eq!(battery_level(&[1, 67], false), Some((67, true)));
    }

    #[test]
    fn rejects_unrelated_or_corrupted_battery_events() {
        let mut reply = [
            2, 18, 4, 0xff, 0, 0, 0x96, 0xc3, 0x14, 4, 0x10, 9, 0, 0, 80, 0, 72, 0, 10, 0,
        ];
        reply[19] = sum(&reply[5..19]);
        assert_eq!(payload(&reply, 9), Some(&reply[13..19]));
        assert_eq!(payload(&reply, 8), None);
        reply[19] ^= 1;
        assert_eq!(payload(&reply, 9), None);
    }
}
