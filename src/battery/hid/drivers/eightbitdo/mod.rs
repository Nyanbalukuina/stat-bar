use super::{Channel, Feature, Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let (name, feature_06) = match device.pid {
        0x310b | 0x6012 | 0x6013 => ("8BitDo Ultimate 2 Wireless", false),
        0x202f | 0x202e => ("8BitDo Ultimate 3-mode", false),
        0x301b | 0x301a | 0x310a => ("8BitDo Ultimate 2C Wireless", false),
        0x3012 | 0x3013 | 0x3109 => ("8BitDo Ultimate 2.4G", false),
        0x6007 => ("8BitDo Ultimate Bluetooth", false),
        0x6009 => ("8BitDo Pro 3", true),
        0x6003 | 0x6006 => ("8BitDo Pro 2", true),
        0x6001 | 0x6101 => ("8BitDo SN30 Pro", true),
        0x6000 | 0x6100 => ("8BitDo SF30 Pro", true),
        _ => return None,
    };
    let decode = |byte| {
        let level = byte & 0x7f;
        (level <= 100).then_some((level, byte & 0x80 != 0 && level < 100))
    };
    let (level, charging) = match device.usage() {
        (0xff7a | 0xffa0, 1)
            if device.input_len >= 64 && device.caps.OutputReportByteLength >= 64 =>
        {
            let channel = device.output()?;
            let get = |command: &[u8]| {
                channel.query(command, STREAM_TIMEOUT, |reply| {
                    (reply.len() >= 19 && reply[..2] == [2, 4] && reply[4..6] == command[2..4])
                        .then(|| reply[18])
                })
            };
            if get(&[0x81, 4, 0x20, 1]) == Some(0) {
                return None;
            }
            let result = decode(get(&[0x81, 4, 0x21, 1, 0, 0, 6])?)?;
            if result.0 == 0 {
                return None;
            }
            result
        }
        (1, 4 | 5) if device.input_len >= 15 => {
            let channel = Channel::open(device.path, false)?;
            if feature_06
                && let Some(feature) =
                    Feature::new(&channel.file, device.caps.FeatureReportByteLength.into())
            {
                let _ = feature.get(6);
            }
            let min_len = if device.pid == 0x6012 { 34 } else { 15 };
            channel.read_reply(device.input_len, STREAM_TIMEOUT, |reply| {
                if reply.len() < min_len || !matches!(reply[0], 1 | 4) {
                    return None;
                }
                decode(reply[14])
            })?
        }
        _ => return None,
    };
    Some((name, Kind::Controller, level, charging))
}
