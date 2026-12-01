use super::{Kind, ReadingParts, StreamDevice};
use std::{
    sync::atomic::{AtomicU8, Ordering},
    time::Duration,
};

static SEQUENCE: AtomicU8 = AtomicU8::new(0x20);

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    let name = match device.pid {
        0x24c7 | 0x24c8 | 0x24c9 | 0x24ca | 0x24e9 => "Jabra headset (Link 380)",
        0x2e50 | 0x2e51 | 0x2e56 | 0x2e57 => "Jabra headset (Link 390)",
        _ => return None,
    };
    if device.usage().0 != 0xff00
        || device.input_len < 64
        || device.caps.OutputReportByteLength < 64
    {
        return None;
    }
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let (level, charging) = device.output()?.query(
        &[5, 4, 0, sequence, 0x46, 0x12, 2],
        Duration::from_millis(700),
        |reply| decode(reply, sequence),
    )?;
    Some((name, Kind::Headset, level, charging))
}

fn decode(reply: &[u8], sequence: u8) -> Option<(u8, bool)> {
    let [5, 0, 4, seq, length, 0x12, 2, flags, level, ..] = reply else {
        return None;
    };
    let bytes = usize::from(length & 0x3f);
    if *seq != sequence || length & 0xc0 != 0xc0 || !(8..reply.len()).contains(&bytes) {
        return None;
    }
    (*level <= 100).then_some((*level, flags & 1 != 0))
}
