use super::super::{Channel, Kind, ReadingParts, StreamDevice, protocols::crc16_xmodem};
use std::{thread, time::Duration};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{HidD_FlushQueue, HidD_GetInputReport};

pub(super) fn battery(device: &StreamDevice<'_>) -> Option<ReadingParts> {
    if device.pid != 0x0550
        || device.usage() != (0xff00, 1)
        || device.caps.OutputReportByteLength != 64
        || device.input_len != 64
    {
        return None;
    }
    let channel = Channel::open(device.path, true)?;
    unsafe { HidD_FlushQueue(channel.file.0) };
    let mut link = Link {
        channel,
        sequence: 0,
        pending: Vec::new(),
    };
    let result = (|| {
        link.set_remote(true)?;
        let level = link.get(0x21)?;
        if level > 100 {
            return None;
        }
        Some((
            "Razer Barracuda X (2022)",
            Kind::Headset,
            level,
            link.get(0x2a) == Some(1),
        ))
    })();
    // The receiver's forwarding mode is scoped to one poll, including timeouts.
    let _ = link.send(0x0e, &[2, 0xe1, 0]);
    result
}

struct Link {
    channel: Channel,
    sequence: u8,
    pending: Vec<u8>,
}

impl Link {
    fn set_remote(&mut self, enabled: bool) -> Option<()> {
        let sequence = self.send(0x0e, &[2, 0xe1, u8::from(enabled)])?;
        self.receive(|message| (message.get(10..13)? == [0x0e, 0x80 | sequence, 0]).then_some(()))
    }

    fn get(&mut self, command: u8) -> Option<u8> {
        self.send(8, &[3, command, 0, 0])?;
        self.receive(|message| {
            (message.len() >= 14
                && message[2] == 8
                && message[10..12] == [command, 1]
                && message[12] > 0)
                .then(|| message[13])
        })
    }

    fn send(&mut self, category: u8, body: &[u8]) -> Option<u8> {
        self.sequence = self.sequence % 127 + 1;
        let mut frame = [0; 64];
        frame[..3].copy_from_slice(&[2, 0x80, (body.len() + 4) as u8]);
        frame[5..9].copy_from_slice(&[0x50, 0x41, category, self.sequence]);
        frame[9..9 + body.len()].copy_from_slice(body);
        let crc = crc16_xmodem(&frame);
        frame[3..5].copy_from_slice(&crc.to_le_bytes());
        for _ in 0..5 {
            if self
                .channel
                .transfer(&mut frame, true, Duration::from_millis(150))?
                != frame.len()
            {
                return None;
            }
            let mut status = [0; 64];
            status[0] = 2;
            if !unsafe { HidD_GetInputReport(self.channel.file.0, status.as_mut_ptr().cast(), 64) }
            {
                return None;
            }
            match status[..2] {
                [2, b'O'] => return Some(self.sequence),
                [2, b'F'] => thread::sleep(Duration::from_millis(50)),
                _ => return None,
            }
        }
        None
    }

    fn receive<T>(&mut self, decode: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        if let Some(result) = drain_messages(&mut self.pending, &decode) {
            return Some(result);
        }
        self.channel
            .read_reply(64, Duration::from_secs(1), |report| {
                let [2, length, bytes @ ..] = report else {
                    return None;
                };
                let size = usize::from(*length);
                if self.pending.len() + size > 512 {
                    self.pending.clear();
                }
                self.pending.extend_from_slice(bytes.get(..size)?);
                drain_messages(&mut self.pending, &decode)
            })
    }
}

fn drain_messages<T>(pending: &mut Vec<u8>, decode: &impl Fn(&[u8]) -> Option<T>) -> Option<T> {
    loop {
        if let Some(start) = pending.windows(2).position(|bytes| bytes == [0x50, 0x49]) {
            pending.drain(..start);
        } else {
            let keep = usize::from(pending.last() == Some(&0x50));
            pending.drain(..pending.len() - keep);
            return None;
        }
        if pending.len() < 10 {
            return None;
        }
        let payload_len = u16::from_le_bytes([pending[8], pending[9]]) as usize;
        let size = payload_len + 10;
        if size > 512 {
            pending.drain(..2);
            continue;
        }
        let result = decode(pending.get(..size)?);
        pending.drain(..size);
        if result.is_some() {
            return result;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_a_response_split_across_reports() {
        let mut data = vec![0x70, 0x50];
        let parse = |frame: &[u8]| frame.get(13).copied();
        assert_eq!(drain_messages(&mut data, &parse), None);
        assert_eq!(data, [0x50]);
        data.extend_from_slice(&[0x49, 8, 0, 0, 0, 0, 0, 4, 0, 0x21, 1]);
        assert_eq!(drain_messages(&mut data, &parse), None);
        data.extend_from_slice(&[1, 67]);
        assert_eq!(drain_messages(&mut data, &parse), Some(67));
    }
}
