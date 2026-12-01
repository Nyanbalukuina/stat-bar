use super::super::{Feature, Kind, ReadingParts, StreamDevice};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::atomic::{AtomicU8, Ordering},
    thread,
    time::{Duration, Instant},
};

const V3_POLL_INTERVAL: Duration = Duration::from_secs(300);

type Poll = (Instant, Option<ReadingParts>);
thread_local! {
    static V3_POLLS: RefCell<BTreeMap<String, Poll>> = RefCell::new(BTreeMap::new());
}

static SEQUENCE: AtomicU8 = AtomicU8::new(0x40);

pub(in crate::battery::hid::drivers) fn feature_battery(
    channel: &Feature<'_>,
    pid: u16,
    usage: (u16, u16),
    path: &str,
    id: &str,
) -> Option<ReadingParts> {
    if channel.len() != 64 {
        return None;
    }
    match pid {
        0x0528 if usage == (0xff00, 1) && path.contains("&mi_03") => {
            let mut query = channel.request(&[0xff, 0x0a, 0, 0xfd, 4, 0x12, 0xf1, 2, 5]);
            let level = channel.exchange(&mut query, 100, 5, blackshark_2020_reply)?;
            Some((
                "Razer BlackShark V2 Pro (2020)",
                Kind::Headset,
                level,
                false,
            ))
        }
        0x057c | 0x057d if path.contains("&mi_00") => v3_read(id, || {
            let query = |command| {
                let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
                let mut frame = channel.request(&[7, 0, sequence, 0, 0, 0, 2, 7, command]);
                frame[62] = xor(&frame[3..61]);
                channel.exchange(&mut frame, 60, 4, |reply| {
                    (reply[..3] == [7, 2, sequence] && reply[6] >= 2 && reply[7..9] == [7, command])
                        .then_some(reply[10])
                })
            };
            let level = query(0x80)?;
            if level > 100 {
                return None;
            }
            Some((
                "Razer BlackShark V3 X",
                Kind::Headset,
                level,
                query(0x84) == Some(1),
            ))
        }),
        _ => None,
    }
}

pub(in crate::battery::hid::drivers) fn stream_battery(
    device: &StreamDevice<'_>,
    id: &str,
) -> Option<ReadingParts> {
    if device.caps.OutputReportByteLength < 64 {
        return None;
    }
    match device.pid {
        0x0550 => super::barracuda::battery(device),
        0x0565 if matches!(device.usage(), (0xff14 | 0xff00, 1)) && device.input_len >= 64 => {
            let output = device.output()?;
            let get = |command| {
                let sequence = 0x60 | (SEQUENCE.fetch_add(1, Ordering::Relaxed) & 0x1f);
                output.query(
                    &packet(0x80, command, sequence),
                    Duration::from_millis(650),
                    |reply| {
                        (reply.len() >= 64
                            && reply[0] == 2
                            && reply[2] == sequence
                            && reply[10] == command
                            && reply[12] != 0
                            && xor(&reply[1..62]) == reply[62])
                            .then(|| reply[13])
                    },
                )
            };
            let level = get(0x21)?;
            if level > 100 {
                return None;
            }
            Some((
                "Razer BlackShark V2 HyperSpeed",
                Kind::Headset,
                level,
                get(0x2a).is_some_and(|state| state > 0),
            ))
        }
        0x0555 if device.usage().0 == 0xff00 && device.input_len >= 16 => {
            let output = device.output()?;
            let timeout = Duration::from_millis(180);
            let remote_on = [2, 0x80, 7, 0, 0, b'P', b'A', 0x0e, 0, 2, 0xe1, 1];
            output.send(&remote_on, timeout)?;
            let result = (|| {
                let get = |command| {
                    // The first packet may wake the link without being processed.
                    for _ in 0..3 {
                        thread::sleep(Duration::from_millis(35));
                        output.send(&remote_on, timeout)?;
                        thread::sleep(Duration::from_millis(35));
                        let query = [2, 0x80, 8, 0, 0, b'P', b'A', 8, 0, 3, command];
                        if let Some(value) = output.query(&query, timeout, |reply| {
                            (reply.len() >= 16
                                && reply[0] == 2
                                && reply[12] == command
                                && reply[13] == 1
                                && reply[14] >= 1)
                                .then(|| reply[15])
                        }) {
                            return Some(value);
                        }
                    }
                    None
                };
                let level = get(0x21)?;
                if level > 100 {
                    return None;
                }
                Some((
                    "Razer BlackShark V2 Pro (2023)",
                    Kind::Headset,
                    level,
                    get(0x2a).is_some_and(|state| state > 0),
                ))
            })();
            let mut remote_off = remote_on;
            remote_off[11] = 0;
            let _ = output.send(&remote_off, timeout);
            result
        }
        0x0576 | 0x0577 | 0x0579 | 0x057a
            if device.path_text.contains("&mi_05") && device.input_len >= 15 =>
        {
            v3_read(id, || {
                let output = device.output()?;
                let timeout = Duration::from_millis(600);
                output.send(&packet(0, 2, 0x60), timeout)?;
                output.send(&packet(0, 0x2a, 0x60), timeout)?;
                output.send(&packet(0x80, 0x2a, 0x60), timeout)?;
                thread::sleep(Duration::from_millis(250));
                let (level, charging) =
                    output.query(&packet(0x80, 0x21, 0x60), timeout, |reply| {
                        (reply.len() >= 15
                            && reply[0] == 2
                            && reply[2] == 0x60
                            && reply[10] == 0x21
                            && reply[13] <= 100)
                            .then(|| (reply[13], reply[14] != 0))
                    })?;
                let name = match device.pid {
                    0x0576 | 0x0577 => "Razer BlackShark V3 Pro",
                    _ => "Razer BlackShark V3",
                };
                Some((name, Kind::Headset, level, charging))
            })
        }
        _ => None,
    }
}

// Frequent requests have been observed to disrupt the BlackShark V3 radio link.
// Delay the next attempt even if the previous exchange yielded no battery data.
fn v3_read(id: &str, query: impl FnOnce() -> Option<ReadingParts>) -> Option<ReadingParts> {
    V3_POLLS.with(|polls| {
        let now = Instant::now();
        let mut polls = polls.borrow_mut();
        polls.retain(|_, (at, _)| now.duration_since(*at) < V3_POLL_INTERVAL);
        if let Some((_, result)) = polls.get(id) {
            return *result;
        }
        let result = query();
        polls.insert(id.to_owned(), (now, result));
        result
    })
}

fn packet(direction: u8, command: u8, sequence: u8) -> [u8; 64] {
    let mut packet = [0; 64];
    packet[0] = 2;
    packet[2] = sequence;
    packet[6] = 4;
    packet[9] = direction;
    packet[10] = command;
    packet[62] = xor(&packet[..62]);
    packet
}

fn xor(bytes: &[u8]) -> u8 {
    bytes.iter().copied().fold(0, |total, byte| total ^ byte)
}

fn blackshark_2020_reply(reply: &[u8]) -> Option<u8> {
    if reply.len() < 15
        || reply[..9] != [0xff, 0x0f, 5, 0xfe, 0x12, 4, 0x1f, 8, 5]
        || reply[12..14] == [0, 0]
        || reply[11] == 9
    // Some firmware reports a fixed, inaccurate percentage during charge.
    {
        return None;
    }
    (reply[14] <= 100).then_some(reply[14])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_timeout_limits_failed_attempts_as_well_as_successful_ones() {
        assert!(v3_read("failed", || None).is_none());
        assert!(v3_read("failed", || panic!("retry inside the cooldown")).is_none());
    }
}
