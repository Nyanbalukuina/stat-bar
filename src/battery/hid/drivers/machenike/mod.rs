use super::{Feature, File};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HIDP_CAPS, HidD_GetProductString};

pub(super) fn battery(
    file: &File,
    pid: u16,
    caps: &HIDP_CAPS,
    path: &str,
) -> Option<(&'static str, u8, bool)> {
    let (interface, wired) = match pid {
        0xff4c => ("&mi_01", false),
        0xff4e => ("&mi_02", true),
        _ => return None,
    };
    if !path.contains(interface)
        || (caps.UsagePage, caps.Usage) != (0x008c, 1)
        || caps.InputReportByteLength != 33
        || caps.OutputReportByteLength != 33
        || caps.FeatureReportByteLength != 1001
    {
        return None;
    }
    let mut name = [0_u16; 128];
    if !unsafe {
        HidD_GetProductString(file.0, name.as_mut_ptr().cast(), size_of_val(&name) as u32)
    } || !name
        .split(|&unit| unit == 0)
        .next()?
        .iter()
        .copied()
        .eq("L7 Mix".encode_utf16())
    {
        return None;
    }
    // Report 0x51 is shorter than the collection's largest feature report.
    let channel = Feature::new(file, 21)?;
    let mut request = channel.request(&[0x51, 6]);
    let (level, charging) = channel.exchange(&mut request, 10, 20, |reply| {
        if reply[..2] != [0x51, 6]
            || reply[4..8] != [0x8a, 0x24, 0x4e, 0xff]
            || reply[10] & 7 != u8::from(!wired)
            || (!wired && reply[10] & 8 == 0)
            || reply[11] > 100
            || reply[12] > 1
        {
            return None;
        }
        Some((reply[11], reply[12] == 1))
    })?;
    Some(("Machenike L7 Arctic / L7 Mix", level, charging))
}
