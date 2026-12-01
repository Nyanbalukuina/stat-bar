use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if !matches!(device.pid, 0x2101 | 0x2129)
        || device.usage() != (0xffca, 1)
        || device.input_len < 27
    {
        return None;
    }
    let command: &[u8] = match device.caps.OutputReportByteLength {
        64 => &[0x4e, 2, 0x81, 0, 0xb0],
        65 => &[0, 0x4e, 2, 0x81, 0, 0xb0],
        _ => return None,
    };
    let (level, charging) = device.output()?.query(command, STREAM_TIMEOUT, decode)?;
    Some(("NZXT Lift Elite Wireless", Kind::Mouse, level, charging))
}

fn decode(reply: &[u8]) -> Option<(u8, bool)> {
    let reply = reply.strip_prefix(&[0]).unwrap_or(reply);
    if reply.len() < 27 || reply[..3] != [0x4e, 2, 0x97] {
        return None;
    }
    let level = u16::from_le_bytes([reply[17], reply[18]]);
    (level <= 100).then_some((level as u8, reply[22] & 1 != 0))
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn separates_telemetry_from_the_receiver_ack() {
        let mut reply = [0; 65];
        reply[1..4].copy_from_slice(&[0x4e, 2, 0x97]);
        reply[18] = 71;
        reply[23] = 1;
        assert_eq!(decode(&reply), Some((71, true)));
        assert_eq!(decode(&reply[1..]), Some((71, true)));
        reply[19] = 1;
        assert_eq!(decode(&reply), None);
        reply[19] = 0;
        reply[2] = 0xe5;
        assert_eq!(decode(&reply), None);
    }
}
