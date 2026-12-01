use super::{Feature, Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn crc16_xmodem(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |mut crc, byte| {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
        crc
    })
}

// Aurora WebHID battery status, shared by LAMZU and WLMouse.
pub(super) fn aurora(channel: &Feature<'_>, wired: bool) -> Option<(u8, bool)> {
    aurora_after(channel, wired, 100)
}

pub(super) fn aurora_after(
    channel: &Feature<'_>,
    wired: bool,
    interval_ms: u64,
) -> Option<(u8, bool)> {
    if channel.len() != 65 {
        return None;
    }
    let mut request = channel.request(&[0, 0, 0, 2, 2, 0, 0x83]);
    channel.exchange(&mut request, interval_ms, 3, |reply| {
        aurora_reply(reply, wired)
    })
}

// The 17-byte report-ID 8 protocol documented by Linux's hid-kysona driver.
pub(super) fn oem_mouse_battery(
    device: &StreamDevice<'_>,
    name: &'static str,
) -> Option<ReadingParts> {
    let output_len = usize::from(device.caps.OutputReportByteLength);
    let usage = device.usage();
    if output_len < 17
        || device.input_len < 17
        || (usage != (0xff02, 2)
            && !(usage.0 >= 0xff00 && output_len == 17 && device.input_len == 17))
    {
        return None;
    }
    let output = device.output()?;
    let query = |opcode| {
        let mut frame = [0; 17];
        frame[0] = 8;
        frame[1] = opcode;
        frame[16] = oem_checksum(&frame[..16]);
        output.query(&frame, STREAM_TIMEOUT, |reply| {
            oem_mouse_reply(opcode, reply)
        })
    };
    if query(3).is_some_and(|(linked, _)| linked == 0) {
        return None;
    }
    let (level, charging) = query(4)?;
    (level <= 100).then_some((name, Kind::Mouse, level, charging))
}

fn oem_checksum(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0x55_u8, |sum, &value| sum.wrapping_sub(value))
}

fn oem_mouse_reply(opcode: u8, reply: &[u8]) -> Option<(u8, bool)> {
    if reply.len() < 17 || reply[..2] != [8, opcode] || reply[16] != oem_checksum(&reply[..16]) {
        return None;
    }
    Some((reply[6], reply[7] != 0))
}

pub(super) fn semico_keyboard(
    device: &StreamDevice<'_>,
    name: &'static str,
) -> Option<ReadingParts> {
    if device.usage() != (0xff02, 2)
        || !device.path_text.contains("&mi_00")
        || device.input_len != 65
        || device.caps.OutputReportByteLength != 65
    {
        return None;
    }
    let command = [0, 0xaa, 0x55, 0xcc, 0x33, 0x0e];
    let level = device.output()?.query(&command, STREAM_TIMEOUT, |reply| {
        let [0, 0xaa, 0x55, 0xcc, 0x33, 0x0e, level, online, ..] = reply else {
            return None;
        };
        (*level <= 100 && (1..=3).contains(online)).then_some(*level)
    })?;
    Some((name, Kind::Keyboard, level, false))
}

fn aurora_reply(reply: &[u8], wired: bool) -> Option<(u8, bool)> {
    let frame = match reply {
        [0, 0xa1 | 0xa2, ..] => &reply[1..],
        [0xa1, ..] => reply,
        _ => return None,
    };
    if frame
        .get(3..6)
        .is_none_or(|header| header[0] != 2 || header[2] != 0x83)
    {
        return None;
    }
    let (&charging, &percent) = (frame.get(6)?, frame.get(7)?);
    (percent <= 100 && (wired || percent > 0)).then_some((percent, charging == 1))
}

// OEM status frame shared by the Sprime and Ninjutso web drivers.
pub(super) fn oem_status(
    channel: &Feature<'_>,
    wired: bool,
    is_full: impl Fn(&[u8]) -> bool,
) -> Option<(u8, bool)> {
    if channel.len() < 32 {
        return None;
    }
    let mut request = channel.request(&[0x05, 0x15, 0, 0, 1]);
    channel.exchange(&mut request, 25, 4, |reply| {
        if reply[..2] != [5, 0x15] || reply[9] > 100 || (!wired && reply[12] == 0) {
            return None;
        }
        let full = is_full(reply);
        Some((if full { 100 } else { reply[9] }, !full && reply[10] == 1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_oem_report_id_command_and_checksum() {
        let mut frame = [0; 17];
        frame[..2].copy_from_slice(&[8, 4]);
        frame[6] = 75;
        frame[7] = 1;
        frame[16] = 0xfd;
        assert_eq!(oem_mouse_reply(4, &frame), Some((75, true)));
        assert_eq!(oem_mouse_reply(3, &frame), None);
        frame[6] = 90;
        assert_eq!(oem_mouse_reply(4, &frame), None);
        assert_eq!(oem_mouse_reply(4, &frame[..16]), None);
    }

    #[test]
    fn aurora_distinguishes_a_flat_wired_device_from_an_unlinked_dongle() {
        let reply = [0, 0xa1, 0, 2, 2, 0, 0x83, 1, 0];
        assert_eq!(aurora_reply(&reply, false), None);
        assert_eq!(aurora_reply(&reply, true), Some((0, true)));
        assert_eq!(aurora_reply(&[0, 0xa0], true), None);
        assert_eq!(aurora_reply(&[0, 0xa1], true), None);
    }
}
