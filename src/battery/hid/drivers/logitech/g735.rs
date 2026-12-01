use super::super::{Kind, ReadingParts, StreamDevice};
use std::time::Duration;

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x0ad8
        || device.usage() != (0xff03, 1)
        || device.input_len != 271
        || device.caps.OutputReportByteLength != 271
    {
        return None;
    }
    let output = device.output()?;
    let query = |index, software_id, request_payload: &[u8]| {
        let mut command = [0; 20];
        command[..16].copy_from_slice(&[
            0xf2, 1, 5, 0x1e, 0xfa, 0x82, 0x40, 0xce, 0, 0, 0, 0x20, 0, 0, 0, 0,
        ]);
        command[16..18].copy_from_slice(&[index, software_id]);
        command[18..18 + request_payload.len()].copy_from_slice(request_payload);
        output.query(&command, Duration::from_secs(1), |reply| {
            if reply.len() < 21 || reply[..2] != [0xf2, 0] || reply[16..18] != [index, software_id]
            {
                return None;
            }
            Some([reply[18], reply[19], reply[20]])
        })
    };
    let [index, _, _] = query(0, 0x0b, &[1, 4])?;
    if index == 0 {
        return None;
    }
    let [level, _, state] = query(index, 0x0c, &[])?;
    ((1..=100).contains(&level)).then_some((
        "Logitech G735 LIGHTSPEED",
        Kind::Headset,
        level,
        matches!(state, 1 | 2),
    ))
}
