use super::{Channel, Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};
use std::{thread, time::Duration};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HidD_GetInputReport, HidD_GetProductString,
};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(
        device.pid,
        0x4b18 | 0x4b19 | 0x4b1a | 0x4b1e | 0x4b28 | 0x4b29
    ) || device.usage() != (0xff13, 1)
        || device.input_len != 62
        || device.caps.OutputReportByteLength != 62
    {
        return None;
    }
    let channel = Channel::open(device.path, true)?;
    let wired = matches!(device.pid, 0x4b1a | 0x4b1e);
    if !wired {
        let mut name = [0_u16; 128];
        if !unsafe {
            HidD_GetProductString(
                channel.file.0,
                name.as_mut_ptr().cast(),
                size_of_val(&name) as u32,
            )
        } {
            return None;
        }
        let name = String::from_utf16_lossy(name.split(|&unit| unit == 0).next()?);
        if name.is_empty() || name.to_ascii_lowercase().trim_end().ends_with("dongle") {
            return None;
        }
    }
    let mut command = [0; 62];
    command[..9].copy_from_slice(&[6, 7, 0x80, 5, 0x5a, 3, 0, 0xd6, 0x0c]);
    if channel.transfer(&mut command, true, STREAM_TIMEOUT)? != command.len() {
        return None;
    }
    let mut level = None;
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(60));
        let mut reply = [0; 62];
        reply[0] = 7;
        if unsafe { HidD_GetInputReport(channel.file.0, reply.as_mut_ptr().cast(), 62) }
            && reply[0] == 7
            && let Some(reading) = reply
                .windows(5)
                .find(|frame| frame[..4] == [0xd6, 0x0c, 0, 0] && frame[4] <= 100)
        {
            level = Some(reading[4]);
        }
    }
    Some(("Audeze Maxwell", Kind::Headset, level?, wired))
}
