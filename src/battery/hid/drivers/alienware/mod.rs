use super::{Kind, ReadingParts, StreamDevice};
use std::{thread, time::Duration};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_GetInputReport, HidD_SetOutputReport,
};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0xa515
        || device.usage() != (0xff13, 1)
        || !device.path_text.contains("&mi_05")
        || device.input_len != 62
        || device.caps.OutputReportByteLength != 62
    {
        return None;
    }
    let channel = super::Channel::open(device.path, true)?;
    for _ in 0..2 {
        let mut request = [0; 62];
        request[..3].copy_from_slice(&[0x06, 0xc0, 0x0a]);
        if !unsafe { HidD_SetOutputReport(channel.file.0, request.as_mut_ptr().cast(), 62) } {
            return None;
        }
        for _ in 0..12 {
            thread::sleep(Duration::from_millis(15));
            let mut reply = [0; 62];
            reply[0] = 7;
            if unsafe { HidD_GetInputReport(channel.file.0, reply.as_mut_ptr().cast(), 62) }
                && let Some((level, charging)) = decode(&reply)
            {
                return Some(("Alienware AW920H", Kind::Headset, level, charging));
            }
        }
    }
    None
}

fn decode(reply: &[u8; 62]) -> Option<(u8, bool)> {
    let checksum = reply[3..13].iter().fold(0, |sum, value| sum ^ value);
    if reply[..4] != [7, 0xc0, 0x0a, 9] || reply[13] != checksum || reply[5] == 0 || reply[6] == 0 {
        return None;
    }
    let level = if reply[8] == 1 { reply[11] } else { reply[6] };
    (level <= 100).then_some((level, reply[7] == 1))
}
