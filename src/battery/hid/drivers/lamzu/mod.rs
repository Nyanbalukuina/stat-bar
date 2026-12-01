use super::{Feature, protocols};

pub(super) fn battery(channel: &Feature<'_>, id: (u16, u16)) -> Option<(&'static str, u8, bool)> {
    let (name, wired) = model(id)?;
    let (percent, charging) = protocols::aurora(channel, wired)?;
    Some((name, percent, charging))
}

fn model(id: (u16, u16)) -> Option<(&'static str, bool)> {
    let (name, wired, receivers) = match id {
        (0x373e, 0x0016) => return Some(("LAMZU Maya X V2", false)),
        (0x373e, _) => ("LAMZU Maya X", &[0x001c][..], &[0x001d, 0x001e][..]),
        (0x37b0, 0x001f) => return Some(("LAMZU Maya X V2", true)),
        (0x37b0, 0x0005 | 0x000b | 0x000c) => ("LAMZU Tachi", &[5][..], &[0xb, 0xc][..]),
        (0x37b0, 0x001c | 0x001e) => ("LAMZU Tachi Lite", &[0x1c][..], &[0x1e][..]),
        (0x37b0, 0x0009 | 0x000f | 0x0010) => ("LAMZU Inca", &[9][..], &[0xf, 0x10][..]),
        (0x37b0, 0x0011 | 0x0013 | 0x0015 | 0x003c | 0x0050) => {
            ("LAMZU Maya", &[0x11, 0x3c, 0x50][..], &[0x13, 0x15][..])
        }
        (0x37b0, 0x0007 | 0x000d | 0x000e) => ("LAMZU Paro", &[7][..], &[0xd, 0xe][..]),
        (0x37b0, 0x0017 | 0x0019 | 0x001b) => ("LAMZU Thorn", &[0x17][..], &[0x19, 0x1b][..]),
        (0x37b0, 0x0003 | 0x0021 | 0x0023 | 0x0030 | 0x0032 | 0x0040) => (
            "LAMZU Thorn V2",
            &[0x21, 0x30, 0x40][..],
            &[3, 0x23, 0x32][..],
        ),
        (0x37b0, 0x0025 | 0x0027) => ("LAMZU Atlantis OG Champion", &[0x25][..], &[0x27][..]),
        (0x37b0, 0x0028 | 0x002a | 0x002b | 0x003e | 0x003f) => (
            "LAMZU Atlantis Mini",
            &[0x28, 0x3e][..],
            &[0x2a, 0x2b, 0x3f][..],
        ),
        (0x37b0, 0x003a | 0x003b | 0x0044) => ("LAMZU Maya X", &[0x3a, 0x44][..], &[0x3b][..]),
        _ => return None,
    };
    if wired.contains(&id.1) {
        Some((name, true))
    } else {
        receivers.contains(&id.1).then_some((name, false))
    }
}
