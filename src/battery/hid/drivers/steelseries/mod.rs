mod headset;

use super::{Channel, Kind, ReadingParts, STREAM_TIMEOUT};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HIDP_CAPS, HidD_FlushQueue};

pub(super) fn battery(
    path: *const u16,
    path_text: &str,
    caps: &HIDP_CAPS,
    pid: u16,
    input_len: usize,
) -> Option<ReadingParts> {
    if !(2..=1024).contains(&caps.OutputReportByteLength) {
        return None;
    }
    let usage = (caps.UsagePage, caps.Usage);
    if let Some(model) = headset::model(pid, usage, path_text) {
        return headset::battery(path, caps, input_len, model);
    }
    let (name, kind, command) = match pid {
        0x12b3 | 0x12b6 | 0x12d7 if usage == (0xff43, 0x0202) => (
            "SteelSeries Arctis 1/7X Wireless",
            Kind::Headset,
            [0x06, 0x12],
        ),
        0x1260 | 0x12ad if usage == (0xff43, 0x0202) => {
            ("SteelSeries Arctis 7", Kind::Headset, [0x06, 0x18])
        }
        0x1252 if usage == (0xff43, 0x0202) => {
            ("SteelSeries Arctis Pro", Kind::Headset, [0x06, 0x18])
        }
        0x220e | 0x2212 | 0x2216 | 0x2236 if usage == (0xffc0, 1) => {
            ("SteelSeries Arctis 7+", Kind::Headset, [0x00, 0xb0])
        }
        0x2232 | 0x2253 if usage == (0xffc0, 1) => {
            ("SteelSeries Arctis Nova 5", Kind::Headset, [0x00, 0xb0])
        }
        0x2269 | 0x226d if usage == (0xffc0, 1) => (
            "SteelSeries Arctis Nova 3P Wireless",
            Kind::Headset,
            [0x00, 0xb0],
        ),
        0x1838 | 0x183a | 0x1852 | 0x1854 | 0x1858 | 0x185a | 0x1840 | 0x1842
            if path_text.contains("&mi_03") =>
        {
            let name = match pid {
                0x1838 | 0x183a => "SteelSeries Aerox 3 Wireless",
                0x1852 | 0x1854 => "SteelSeries Aerox 5 Wireless",
                0x1858 | 0x185a => "SteelSeries Aerox 9 Wireless",
                _ => "SteelSeries Prime Wireless",
            };
            let wired = matches!(pid, 0x183a | 0x1854 | 0x185a | 0x1842);
            (name, Kind::Mouse, [0x00, if wired { 0x92 } else { 0xd2 }])
        }
        _ => return None,
    };
    let channel = Channel::open(path, true)?;
    unsafe { HidD_FlushQueue(channel.file.0) };
    let mut request = vec![0; usize::from(caps.OutputReportByteLength)];
    request[..2].copy_from_slice(&command);
    if channel.transfer(&mut request, true, STREAM_TIMEOUT)? != request.len() {
        return None;
    }
    let (percent, charging) = channel.read_reply(input_len, STREAM_TIMEOUT, |reply| {
        steelseries_reply(command, pid, reply)
    })?;
    Some((name, kind, percent, charging))
}

fn steelseries_reply(command: [u8; 2], pid: u16, reply: &[u8]) -> Option<(u8, bool)> {
    let (percent, charging) = match (command, reply) {
        ([0x06, 0x12], [0x06, _, connected, level, ..]) if *connected != 1 => (*level, false),
        ([0x06, 0x18], [0x06, _, level, ..]) if *level != 0 => (*level, false),
        ([0, 0xb0], [0, _, state, level, charging, ..])
            if matches!(pid, 0x220e | 0x2212 | 0x2216 | 0x2236) && *state != 1 && *level <= 4 =>
        {
            (*level * 25, *charging == 1)
        }
        ([0, 0xb0], [0, _, state, _, level, charging, ..])
            if !matches!(pid, 0x220e | 0x2212 | 0x2216 | 0x2236) && *state != 2 =>
        {
            (*level, *charging == 1)
        }
        ([0, 0x92 | 0xd2], [0, _, value, ..]) if (1..=21).contains(&(value & 0x7f)) => {
            (((value & 0x7f) - 1) * 5, value & 0x80 != 0)
        }
        _ => return None,
    };
    (percent <= 100).then_some((percent, charging))
}
