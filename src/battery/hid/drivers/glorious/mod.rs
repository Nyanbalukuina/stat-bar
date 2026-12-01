use super::{Feature, protocols};

pub(super) fn battery(channel: &Feature<'_>, pid: u16) -> Option<(&'static str, u8, bool)> {
    let name = match pid {
        0x2011 | 0x2022 => "Glorious Model O Wireless",
        0x2012 | 0x2023 => "Glorious Model D Wireless",
        0x2013 | 0x2024 => "Glorious Model O- Wireless",
        0x2014 | 0x2025 => "Glorious Model D- Wireless",
        0x2033 => "Glorious Model O 2 Wireless",
        0x201a | 0x2034 | 0x2036 => "Glorious Model D 2 PRO",
        _ => return None,
    };
    let wired = matches!(pid, 0x2011..=0x2014 | 0x201a);
    let (level, charging) = protocols::aurora_after(channel, wired, 50)?;
    Some((name, level, charging))
}
