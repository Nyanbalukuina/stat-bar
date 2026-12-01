mod inzone;

use super::{Channel, Kind, ReadingParts, STREAM_TIMEOUT};

pub(super) use inzone::battery as headset_battery;

pub(super) fn battery(path: *const u16, pid: u16, input_len: usize) -> Option<ReadingParts> {
    let name = match pid {
        0x05c4 | 0x09cc | 0x0ba0 => "DualShock 4",
        0x0ce6 => "DualSense",
        0x0df2 => "DualSense Edge",
        _ => return None,
    };
    let channel = Channel::open(path, false)?;
    let (percent, charging) = channel.read_reply(input_len, STREAM_TIMEOUT, |reply| {
        playstation_usb(pid, reply)
    })?;
    Some((name, Kind::Controller, percent, charging))
}

// USB report layouts from Linux's hid-playstation driver.
fn playstation_usb(pid: u16, report: &[u8]) -> Option<(u8, bool)> {
    if report.first() != Some(&1) {
        return None;
    }
    if matches!(pid, 0x05c4 | 0x09cc | 0x0ba0) {
        let power = *report.get(30)?;
        if pid == 0x0ba0 && power == 0 {
            return None;
        }
        let level = power & 0x0f;
        let wired = power & 0x10 != 0;
        return Some((
            (level * 10 + if wired { 0 } else { 5 }).min(100),
            wired && level <= 10,
        ));
    }
    let power = *report.get(53)?;
    let level = power & 0x0f;
    match power >> 4 {
        0 | 1 if level <= 10 => Some(((level * 10 + 5).min(100), power >> 4 == 1)),
        2 => Some((100, false)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_usb_filters_empty_adapters_and_reads_charging() {
        let mut frame = [0; 64];
        frame[0] = 1;
        assert_eq!(playstation_usb(0x0ba0, &frame), None);
        frame[30] = 0x14;
        assert_eq!(playstation_usb(0x09cc, &frame), Some((40, true)));
        frame[53] = 0x12;
        assert_eq!(playstation_usb(0x0ce6, &frame), Some((25, true)));
        frame[53] = 0xf2;
        assert_eq!(playstation_usb(0x0ce6, &frame), None);
    }
}
