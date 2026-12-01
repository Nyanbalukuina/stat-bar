use super::{Kind, ReadingParts, STREAM_TIMEOUT, StreamDevice};
use std::time::Duration;

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let (name, out_id, in_id, first) = match device.pid {
        0x0100 if device.usage() == (0xff00, 1) => ("Finalmouse UltralightX", 4, 5, 21),
        0x0300 | 0x0301 if device.usage().0 == 0xff00 => ("Finalmouse Starlight X", 1, 2, 57),
        _ => return None,
    };
    let output = device.output()?;
    output.send(&[out_id, 2, 0x80 | first, 0], STREAM_TIMEOUT)?;
    output.send(&[out_id, 2, 0x80 | 96, 0], STREAM_TIMEOUT)?;
    let mut status = Status::default();
    output.read(Duration::from_millis(850), |reply| {
        status.observe(in_id, reply);
        (status.percent.is_some() && status.charging.is_some()).then_some(())
    });
    if status.linked == Some(false) {
        return None;
    }
    let level = status
        .percent
        .or_else(|| status.millivolts.map(voltage_percent))?;
    Some((name, Kind::Mouse, level, status.charging == Some(true)))
}

#[derive(Default)]
struct Status {
    percent: Option<u8>,
    millivolts: Option<u16>,
    charging: Option<bool>,
    linked: Option<bool>,
}

impl Status {
    fn observe(&mut self, id: u8, reply: &[u8]) {
        let [report_id, bytes, command, len, payload @ ..] = reply else {
            return;
        };
        let len = usize::from(*len);
        if *report_id != id || usize::from(*bytes) < len + 2 || payload.len() < len {
            return;
        }
        match (*command, &payload[..len]) {
            (5, [low, high, ..]) => {
                let mv = u16::from_le_bytes([*low, *high]);
                if (2500..=4500).contains(&mv) {
                    self.millivolts = Some(mv);
                }
            }
            (38, [level, _, _, ..]) if *level <= 100 => self.percent = Some(*level),
            (37, [charging @ (0 | 1), ..]) => self.charging = Some(*charging == 1),
            (36, [linked, ..]) => self.linked = Some(*linked != 0),
            _ => {}
        }
    }
}

fn voltage_percent(millivolts: u16) -> u8 {
    const POINTS: [(u16, u16); 7] = [
        (3000, 0),
        (3620, 5),
        (3660, 10),
        (3740, 25),
        (3880, 50),
        (4170, 75),
        (4380, 100),
    ];
    if millivolts <= POINTS[0].0 {
        return 0;
    }
    for &[(lower, start), (upper, end)] in POINTS.array_windows() {
        if millivolts <= upper {
            let range = upper - lower;
            return (start + ((millivolts - lower) * (end - start) + range / 2) / range) as u8;
        }
    }
    100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_battery_and_link_state_across_separate_frames() {
        let mut state = Status::default();
        state.observe(5, &[2, 5, 38, 3, 72, 0, 0]);
        state.observe(5, &[5, 4, 38, 3, 72, 0, 0]);
        assert_eq!(state.percent, None);
        state.observe(5, &[5, 5, 38, 3, 72, 0, 0]);
        state.observe(5, &[5, 3, 37, 1, 1]);
        state.observe(5, &[5, 3, 36, 1, 0]);
        assert_eq!(
            (state.percent, state.charging, state.linked),
            (Some(72), Some(true), Some(false))
        );
        assert_eq!(voltage_percent(3810), 38);
    }
}
