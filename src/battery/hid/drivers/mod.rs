mod ajazz;
mod alienware;
mod arbiter;
mod asus;
mod atk;
mod attack_shark;
mod audeze;
mod beitong;
mod cherry;
mod cooler_master;
mod corsair;
mod darmoshark;
mod eightbitdo;
mod endgame_gear;
mod finalmouse;
mod flydigi;
mod fractal;
mod gamesir;
mod glorious;
mod gwolves;
mod hecate;
mod hitscan;
mod hyperx;
mod jabra;
mod jbl;
mod keychron;
mod lamzu;
mod logitech;
mod machenike;
mod mchose;
mod moondrop;
mod msi;
mod niceboy;
mod ninjutso;
mod nzxt;
mod plantronics;
mod protocols;
mod pulsar;
mod razer;
mod redragon;
mod royal_kludge;
mod sony;
mod sprime;
mod steelseries;
mod vaxee;
mod wlmouse;
mod zowie;

use super::{
    File, Kind,
    io::{Channel, Feature},
};
use std::time::Duration;
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HidD_GetAttributes,
};

pub(super) use logitech::read as read_logitech;

type ReadingParts = (&'static str, Kind, u8, bool);
const STREAM_TIMEOUT: Duration = Duration::from_millis(450);

pub(super) fn battery(
    file: &File,
    path: *const u16,
    path_text: &str,
    id: &str,
    caps: &HIDP_CAPS,
) -> Option<ReadingParts> {
    if let Some(reading) = stream_battery(path, path_text, id, caps) {
        return Some(reading);
    }
    if let Some((name, level, charging)) = razer::battery(file, caps) {
        return Some((name, Kind::Mouse, level, charging));
    }

    let channel = Feature::new(file, usize::from(caps.FeatureReportByteLength))?;
    let mut attributes = HIDD_ATTRIBUTES {
        Size: size_of::<HIDD_ATTRIBUTES>() as u32,
        ..Default::default()
    };
    if !unsafe { HidD_GetAttributes(file.0, &mut attributes) } {
        return None;
    }
    let pid = attributes.ProductID;
    let usage = (caps.UsagePage, caps.Usage);
    let (name, level, charging) = match attributes.VendorID {
        vendor @ (0x03f0 | 0x0951) => {
            return hyperx::feature_battery(&channel, vendor, pid, usage, path_text);
        }
        0x0ecb => return jbl::feature_battery(&channel, pid, usage, path_text),
        0x1532 => return razer::headset_feature_battery(&channel, pid, usage, path_text, id),
        0x1915 => ninjutso::battery(&channel, pid, usage)
            .or_else(|| sprime::battery(&channel, pid, usage)),
        0x3057 => vaxee::battery(&channel, pid, usage),
        0x248a if matches!(pid, 0xff4c | 0xff4e) => machenike::battery(file, pid, caps, path_text),
        0x248a => darmoshark::battery(&channel, pid, caps, path_text),
        0x258a => glorious::battery(&channel, pid),
        0x33e4 => gwolves::battery(&channel, pid),
        0x3367 => endgame_gear::battery(&channel, pid, usage),
        0x3434 => keychron::battery(&channel, pid, usage.0),
        0x36a7 => wlmouse::battery(&channel, pid, usage.0),
        0x3710 => pulsar::battery(&channel, pid, usage),
        0x373e => arbiter::battery(&channel, pid, usage.0)
            .or_else(|| lamzu::battery(&channel, (0x373e, pid))),
        0x37b0 => lamzu::battery(&channel, (0x37b0, pid)),
        0x3770 => hitscan::feature_battery(&channel, pid),
        _ => None,
    }?;
    Some((name, Kind::Mouse, level, charging))
}

fn stream_battery(
    path: *const u16,
    path_text: &str,
    id: &str,
    caps: &HIDP_CAPS,
) -> Option<ReadingParts> {
    let (vendor, product) = path_text.split_once("vid_")?.1.split_once("&pid_")?;
    let pid = u16::from_str_radix(product.get(..4)?, 16).ok()?;
    let input_len = usize::from(caps.InputReportByteLength);
    if !(3..=1024).contains(&input_len) {
        return None;
    }
    let device = StreamDevice {
        path,
        path_text,
        caps,
        pid,
        input_len,
    };
    match vendor {
        "03f0" | "0951" => hyperx::battery(&device, vendor == "03f0"),
        "046a" => cherry::battery(&device),
        "046d" => logitech::headset_battery(&device),
        "047f" => plantronics::battery(&device),
        "04a5" => zowie::battery(&device),
        "0ecb" => jbl::stream_battery(path, caps, pid, input_len),
        "054c" if (caps.UsagePage, caps.Usage) == (1, 5) => sony::battery(path, pid, input_len),
        "054c" => sony::headset_battery(&device),
        "0b05" => asus::battery(&device),
        "0b0e" => jabra::battery(&device),
        "0db0" => msi::battery(&device),
        "1038" => steelseries::battery(path, path_text, caps, pid, input_len),
        "1532" => razer::headset_battery(&device, id),
        "1a2c" => match pid {
            0xa034 => attack_shark::battery(&device),
            0xa036 => ajazz::battery(&device),
            0x8fff => protocols::semico_keyboard(&device, "Attack Shark / AJAZZ wireless keyboard"),
            _ => None,
        },
        "1b1c" => corsair::battery(&device),
        "1e71" => nzxt::battery(&device),
        "20bc" => beitong::battery(&device),
        "248a" => niceboy::battery(&device),
        "2516" => cooler_master::battery(&device),
        "2e3c" => royal_kludge::battery(&device),
        "2dc8" => eightbitdo::battery(&device),
        "3329" => audeze::battery(&device),
        "3537" => gamesir::battery(&device),
        "3554" => atk::battery(&device).or_else(|| redragon::battery(&device)),
        "35bb" => hecate::battery(&device),
        "35d8" => moondrop::battery(&device),
        "361d" => finalmouse::battery(&device),
        "36bc" => fractal::battery(&device),
        "3770" => hitscan::stream_battery(&device),
        "37d7" => flydigi::battery(&device),
        "3837" => mchose::battery(&device),
        "413c" => alienware::battery(&device),
        _ => None,
    }
}

struct StreamDevice<'a> {
    path: *const u16,
    path_text: &'a str,
    caps: &'a HIDP_CAPS,
    pid: u16,
    input_len: usize,
}

impl StreamDevice<'_> {
    fn usage(&self) -> (u16, u16) {
        (self.caps.UsagePage, self.caps.Usage)
    }

    fn output(&self) -> Option<super::io::Output> {
        super::io::Output::open(
            self.path,
            self.input_len,
            self.caps.OutputReportByteLength.into(),
        )
    }
}
