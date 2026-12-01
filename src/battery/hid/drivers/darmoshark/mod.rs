use super::Feature;
use windows_sys::Win32::Devices::HumanInterfaceDevice::HIDP_CAPS;

pub(super) fn battery(
    channel: &Feature<'_>,
    pid: u16,
    caps: &HIDP_CAPS,
    path: &str,
) -> Option<(&'static str, u8, bool)> {
    if pid != 0xff30
        || (caps.UsagePage, caps.Usage) != (0x008c, 1)
        || caps.InputReportByteLength != 33
        || caps.OutputReportByteLength != 33
        || channel.len() != 1001
        || !path.contains("&mi_01")
    {
        return None;
    }
    let mut pairing = channel.request(&[0x51, 3]);
    channel.exchange(&mut pairing, 20, 12, |reply| {
        (reply[..2] == [0x51, 3] && reply[3..7] == [0x8a, 0x24, 0x12, 0xff] && reply[7] != 0)
            .then_some(())
    })?;
    let mut status = channel.request(&[0x51, 6]);
    let level = channel.exchange(&mut status, 20, 12, |reply| {
        (reply[..3] == [0x51, 6, 1] && reply[4..8] == [0x8a, 0x24, 0x12, 0xff] && reply[11] <= 100)
            .then_some(reply[11])
    })?;
    Some(("Darmoshark M3", level, false))
}
