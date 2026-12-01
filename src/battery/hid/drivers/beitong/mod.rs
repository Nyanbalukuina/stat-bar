use super::{Kind, ReadingParts, StreamDevice};
use std::time::Duration;

const HIGH_NIBBLE: [u8; 16] = [0, 10, 6, 15, 1, 12, 2, 9, 14, 3, 7, 13, 4, 11, 5, 8];

fn decode(value: u8) -> Option<u8> {
    let high = HIGH_NIBBLE
        .iter()
        .position(|&nibble| nibble == value >> 4)? as u8;
    Some((high << 4) | ((value & 15) ^ 8))
}

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x5128 || device.usage() != (0x00ff, 3) || device.input_len < 5 {
        return None;
    }
    // The device info read command (0x15) encodes as 0xAD.
    let (level, charging) =
        device
            .output()?
            .query(&[2, 0xad], Duration::from_millis(800), |reply| {
                let [2, 0xad, level, _, charge, ..] = reply else {
                    return None;
                };
                let level = decode(*level)?;
                (level <= 100).then_some((level, decode(*charge)? == 1))
            })?;
    Some(("BEITONG KP20", Kind::Controller, level, charging))
}
