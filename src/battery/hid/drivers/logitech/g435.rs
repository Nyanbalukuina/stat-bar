use super::super::{Kind, ReadingParts, StreamDevice, protocols::crc16_xmodem};
use crate::battery::hid::io::Output;
use std::time::Duration;

// Logitech's 0ADF-radio transport, documented by g435-battery-percentage.
const INIT: &[u8] = &[
    0x50, 0x41, 6, 1, 0x0d, 0, 0x25, 0x34, 0x12, 0x5a, 0x5a, 1, 0, 0, 0, 0xf0, 0, 0, 0,
];
const SEND_TIMEOUT: Duration = Duration::from_millis(150);

pub(in crate::battery::hid::drivers) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x0adf
        || device.usage() != (0xff00, 1)
        || device.input_len != 65
        || device.caps.OutputReportByteLength != 65
    {
        return None;
    }
    let output = device.output()?;
    let mv = millivolts(&output)?;
    Some((
        "Logitech G435 LIGHTSPEED",
        Kind::Headset,
        voltage_percent(mv),
        false,
    ))
}

fn millivolts(output: &Output) -> Option<u16> {
    let setup = |opcode, body: &[u8], wait| {
        output.send(&frame(opcode, body), SEND_TIMEOUT)?;
        // Drain acknowledgments while allowing the prescribed time for each stage.
        let _ = output.read::<()>(Duration::from_millis(wait), |_| None);
        Some(())
    };
    setup(0x84, &[1], 50)?;
    let result = (|| {
        setup(0x85, &[1], 50)?;
        setup(0x80, INIT, 450)?;
        setup(0x80, &[0x50, 0x41, 0x0e, 2, 1, 0xe0], 120)?;
        setup(0x80, &[0x50, 0x41, 0x0e, 3, 2, 0xe1, 1], 120)?;
        setup(0x80, &[0x50, 0x41, 0x0e, 4, 1, 0xe0], 120)?;
        let command = frame(0x80, &[0x50, 0x41, 6, 5, 1, 0, 0x31]);
        output.query(&command, Duration::from_millis(250), parse_voltage)
    })();
    // Release the receiver session on success, a timeout, or an intermediate I/O failure.
    let _ = output.send(&frame(0x85, &[2]), SEND_TIMEOUT);
    result
}

fn frame(opcode: u8, body: &[u8]) -> [u8; 65] {
    let mut frame = [0; 65];
    frame[1] = opcode;
    frame[2] = body.len() as u8;
    frame[5..5 + body.len()].copy_from_slice(body);
    let checksum = crc16_xmodem(&frame[1..]).to_le_bytes();
    frame[3..5].copy_from_slice(&checksum);
    frame
}

fn parse_voltage(reply: &[u8]) -> Option<u16> {
    reply.windows(8).find_map(|bytes| {
        if bytes[..4] != [0, 7, 0, 6] || bytes[5] != 0 {
            return None;
        }
        let mv = u16::from_le_bytes([bytes[6], bytes[7]]);
        (2500..=4500).contains(&mv).then_some(mv)
    })
}

fn voltage_percent(mv: u16) -> u8 {
    const POINTS: [(i32, i32); 16] = [
        (3400, 0),
        (3500, 5),
        (3550, 10),
        (3600, 15),
        (3650, 25),
        (3700, 35),
        (3750, 45),
        (3800, 55),
        (3850, 62),
        (3900, 70),
        (3950, 75),
        (4000, 80),
        (4050, 85),
        (4100, 90),
        (4150, 95),
        (4200, 100),
    ];
    let mv = i32::from(mv);
    if mv <= 3400 {
        return 0;
    }
    for &[(lower, base), (upper, top)] in POINTS.array_windows() {
        if mv <= upper {
            let width = upper - lower;
            return (base + ((mv - lower) * (top - base) + width / 2) / width) as u8;
        }
    }
    100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_crc_and_battery_voltage() {
        assert_eq!(crc16_xmodem(b"123456789"), 0x31c3);
        assert_eq!(parse_voltage(&[0, 7, 0, 6, 5, 0, 0x10, 0x0f]), Some(3856));
        assert_eq!(parse_voltage(&[0, 7, 0, 6, 5, 0, 8, 0]), None);
        assert_eq!(voltage_percent(4000), 80);
    }
}
