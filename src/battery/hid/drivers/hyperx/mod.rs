use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

#[derive(Clone, Copy)]
enum Protocol {
    Cloud2,
    Cloud2Kingston,
    Cloud3,
    Cloud3S,
    Alpha,
    Link,
}

pub(super) fn battery(device: &StreamDevice<'_>, hp: bool) -> Option<ReadingParts> {
    use Protocol::*;
    let input_len = device.input_len;
    let output_len = usize::from(device.caps.OutputReportByteLength);
    let vendor_page = device.usage().0 >= 0xff00;
    let (name, kind, protocol) = match (hp, device.pid) {
        (true, 0x05b7 | 0x0c9d) if vendor_page && input_len == 62 && output_len == 62 => {
            ("HyperX Cloud III Wireless", Kind::Headset, Cloud3)
        }
        (true, 0x069f | 0x0995) if vendor_page && input_len >= 62 && output_len >= 62 => {
            ("HyperX Cloud II Core Wireless", Kind::Headset, Cloud3)
        }
        (true, 0x06be | 0x02cc) if vendor_page && input_len == 64 && output_len == 64 => {
            ("HyperX Cloud III S Wireless", Kind::Headset, Cloud3S)
        }
        (true, 0x0696 | 0x018b | 0x0d93) if device.usage() == (0xff90, 0x0303) => {
            ("HyperX Cloud II Wireless", Kind::Headset, Cloud2)
        }
        (false, 0x1718) if vendor_page && output_len == 62 => {
            ("HyperX Cloud II Wireless", Kind::Headset, Cloud2Kingston)
        }
        (true, 0x098d) if vendor_page => ("HyperX Cloud Alpha Wireless", Kind::Headset, Alpha),
        (true, 0x08be) if device.usage() == (0xff13, 0xff00) => {
            ("HyperX Cloud Alpha 2 Wireless", Kind::Headset, Link)
        }
        (true, 0x0ab5 | 0x0d97 | 0x0f98) if vendor_page && input_len >= 8 => {
            let name = if device.pid == 0x0ab5 {
                "HyperX Pulsefire Haste 2 Core Wireless"
            } else {
                "HyperX Pulsefire Haste 2 Wireless"
            };
            (name, Kind::Mouse, Link)
        }
        _ => return None,
    };
    let output = device.output()?;
    let (level, charging) = match protocol {
        Cloud3 => {
            let query = |cmd, offset| {
                output.query(&[0x66, cmd], STREAM_TIMEOUT, |reply| {
                    (reply.len() >= 5 && reply[..2] == [0x66, cmd]).then(|| reply[offset])
                })
            };
            if query(0x82, 2)? == 0 {
                return None;
            }
            (query(0x89, 4)?, query(0x8a, 2) == Some(1))
        }
        Cloud3S => {
            let query = |cmd| {
                output.query(&[0x0c, 2, 3, 1, 0, cmd], STREAM_TIMEOUT, |reply| {
                    (reply.len() >= 7 && reply[0] == 0x0c && reply[5] == cmd && reply[6] != 0xff)
                        .then(|| reply[6])
                })
            };
            if query(2)? != 2 {
                return None;
            }
            (query(6)?, matches!(query(0x48), Some(1 | 2)))
        }
        Cloud2 | Cloud2Kingston => {
            let query = |cmd, offset| {
                let modern = [6, 0xff, 0xbb, cmd];
                let kingston = [
                    6, 0, 2, 0, 0x9a, 0, 0, 0x68, 0x4a, 0x8e, 0x0a, 0, 0, 0, 0xbb, cmd, 0,
                ];
                let (command, expected): (&[u8], [u8; 4]) = if matches!(protocol, Cloud2Kingston) {
                    (&kingston, [0x0b, 0, 0xbb, cmd])
                } else {
                    (&modern, modern)
                };
                output.query(command, STREAM_TIMEOUT, |reply| {
                    (reply.len() >= 8 && reply[..4] == expected).then(|| reply[offset])
                })
            };
            (query(2, 7)?, query(3, 4) == Some(1))
        }
        Alpha => {
            let query = |cmd| {
                output.query(&[0x21, 0xbb, cmd], STREAM_TIMEOUT, |reply| {
                    (reply.len() >= 4 && reply[0] == 0x21 && reply[2] == cmd).then(|| reply[3])
                })
            };
            if query(3)? == 1 {
                return None;
            }
            (query(0x0b)?, query(0x0c) == Some(1))
        }
        Link => {
            let query = |cmd, sub| {
                output.query(&[cmd, sub], STREAM_TIMEOUT, |reply| {
                    (reply.len() >= 8 && reply[..2] == [cmd + 1, sub]).then(|| (reply[2], reply[3]))
                })
            };
            let status = query(0x52, 1);
            if status.is_some_and(|(linked, _)| linked == 0)
                || (status.is_none() && kind == Kind::Headset)
            {
                return None;
            }
            let (level, state) = query(0x50, 2)?;
            (level, state == 1 || (kind == Kind::Mouse && state == 2))
        }
    };
    (level <= 100).then_some((name, kind, level, charging))
}
mod stinger;

pub(super) use stinger::battery as feature_battery;
