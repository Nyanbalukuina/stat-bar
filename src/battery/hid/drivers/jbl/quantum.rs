use super::super::{Channel, Kind, ReadingParts, STREAM_TIMEOUT};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDP_CAPS, HidD_FlushQueue, HidD_SetFeature,
};

pub(in crate::battery::hid::drivers) fn battery(
    path: *const u16,
    caps: &HIDP_CAPS,
    pid: u16,
    input_len: usize,
) -> Option<ReadingParts> {
    if caps.UsagePage != 0xff12 || input_len < 16 {
        return None;
    }
    let name = match pid {
        0x2125 | 0x2126 => "JBL Quantum 650 Wireless",
        0x213b | 0x213d => "JBL Quantum 650X Wireless",
        0x2127 | 0x2128 => "JBL Quantum 950 Wireless",
        0x213e | 0x2140 => "JBL Quantum 950X Wireless",
        0x218d | 0x218e => "JBL Quantum 520 Wireless",
        0x21a7 | 0x21a9 => "JBL Quantum 520X Wireless",
        0x219a | 0x219b => "JBL Quantum 850 Wireless",
        _ => return None,
    };
    let len = usize::from(caps.FeatureReportByteLength);
    let command = [0x88, 0, 0xdd, 1, 0, 1, 0, 2, 0, 0x0d, 0];
    if !(command.len()..=1024).contains(&len) {
        return None;
    }
    let channel = Channel::open(path, true)?;
    unsafe { HidD_FlushQueue(channel.file.0) };
    let mut output = vec![0; len];
    output[..command.len()].copy_from_slice(&command);
    if !unsafe { HidD_SetFeature(channel.file.0, output.as_mut_ptr().cast(), len as u32) } {
        return None;
    }
    let (percent, charging) = channel.read_reply(input_len, STREAM_TIMEOUT, jbl_reply)?;
    Some((name, Kind::Headset, percent, charging))
}

fn jbl_reply(reply: &[u8]) -> Option<(u8, bool)> {
    let &[
        0x86,
        0,
        0xdd,
        1,
        0,
        1,
        _,
        _,
        _,
        _,
        status,
        0x0d,
        0,
        size_low,
        size_high,
        battery,
        ..,
    ] = reply
    else {
        return None;
    };
    let percent = battery & 0x7f;
    (status & 0x80 == 0 && (size_low != 0 || size_high != 0) && percent <= 100)
        .then_some((percent, battery & 0x80 != 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headset_reply_requires_successful_battery_feature_response() {
        let mut response = [
            0x86,
            0,
            0xdd,
            1,
            0,
            1,
            0,
            0,
            0,
            0,
            0,
            0x0d,
            0,
            1,
            0,
            0x80 | 75,
        ];
        assert_eq!(jbl_reply(&response), Some((75, true)));
        response[10] = 0x80;
        assert_eq!(jbl_reply(&response), None);
    }
}
