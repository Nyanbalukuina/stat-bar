use super::File;
use std::{
    ptr::{null, null_mut},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Devices::HumanInterfaceDevice::{HidD_FlushQueue, HidD_GetFeature, HidD_SetFeature},
    Foundation::{
        ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{
        CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        ReadFile, WriteFile,
    },
    System::{
        IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
        Threading::CreateEventW,
    },
};

pub(super) struct Channel {
    pub(super) file: File,
    event: File,
}

impl Channel {
    pub(super) fn open(path: *const u16, writable: bool) -> Option<Self> {
        let access = GENERIC_READ | if writable { GENERIC_WRITE } else { 0 };
        let handle = unsafe {
            CreateFileW(
                path,
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let file = File(handle);
        let event = unsafe { CreateEventW(null(), 1, 0, null()) };
        if event.is_null() {
            return None;
        }
        Some(Self {
            file,
            event: File(event),
        })
    }

    pub(super) fn transfer(
        &self,
        frame: &mut [u8],
        write: bool,
        timeout: Duration,
    ) -> Option<usize> {
        let mut overlapped = OVERLAPPED {
            hEvent: self.event.0,
            ..Default::default()
        };
        let mut count = 0;
        let ok = unsafe {
            if write {
                WriteFile(
                    self.file.0,
                    frame.as_ptr(),
                    frame.len() as u32,
                    &mut count,
                    &mut overlapped,
                )
            } else {
                ReadFile(
                    self.file.0,
                    frame.as_mut_ptr(),
                    frame.len() as u32,
                    &mut count,
                    &mut overlapped,
                )
            }
        };
        if ok != 0 {
            return Some(count as usize);
        }
        if unsafe { GetLastError() } != ERROR_IO_PENDING {
            return None;
        }
        if unsafe {
            GetOverlappedResultEx(
                self.file.0,
                &overlapped,
                &mut count,
                timeout.as_millis().max(1) as u32,
                0,
            )
        } != 0
        {
            return Some(count as usize);
        }
        unsafe {
            CancelIoEx(self.file.0, &overlapped);
            // The buffer and OVERLAPPED must remain alive until cancellation completes.
            GetOverlappedResult(self.file.0, &overlapped, &mut count, 1);
        }
        None
    }

    pub(super) fn read_reply<T>(
        &self,
        input_len: usize,
        timeout: Duration,
        mut decode: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let mut input = vec![0; input_len];
        let deadline = Instant::now() + timeout;
        while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
            let received = self.transfer(&mut input, false, remaining)?;
            if let Some(reading) = input.get(..received).and_then(&mut decode) {
                return Some(reading);
            }
        }
        None
    }
}

pub(super) struct Output {
    channel: Channel,
    input_len: usize,
    output_len: usize,
}

impl Output {
    pub(super) fn open(path: *const u16, input_len: usize, output_len: usize) -> Option<Self> {
        if !(2..=1024).contains(&output_len) {
            return None;
        }
        Some(Self {
            channel: Channel::open(path, true)?,
            input_len,
            output_len,
        })
    }

    pub(super) fn send(&self, command: &[u8], timeout: Duration) -> Option<()> {
        if command.is_empty() || command.len() > self.output_len {
            return None;
        }
        let mut frame = vec![0; self.output_len];
        frame[..command.len()].copy_from_slice(command);
        if self.channel.transfer(&mut frame, true, timeout)? != frame.len() {
            return None;
        }
        Some(())
    }

    pub(super) fn read<T>(
        &self,
        timeout: Duration,
        decode: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        self.channel.read_reply(self.input_len, timeout, decode)
    }

    pub(super) fn query<T>(
        &self,
        command: &[u8],
        timeout: Duration,
        decode: impl FnMut(&[u8]) -> Option<T>,
    ) -> Option<T> {
        unsafe { HidD_FlushQueue(self.channel.file.0) };
        self.send(command, timeout)?;
        self.read(timeout, decode)
    }
}

pub(super) struct Feature<'a> {
    file: &'a File,
    len: usize,
}

impl<'a> Feature<'a> {
    pub(super) fn new(file: &'a File, len: usize) -> Option<Self> {
        (2..=1024).contains(&len).then_some(Self { file, len })
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    pub(super) fn request(&self, command: &[u8]) -> Vec<u8> {
        let mut request = vec![0; self.len];
        request[..command.len()].copy_from_slice(command);
        request
    }

    pub(super) fn get(&self, report_id: u8) -> Option<Vec<u8>> {
        let mut reply = self.request(&[report_id]);
        unsafe { HidD_GetFeature(self.file.0, reply.as_mut_ptr().cast(), self.len as u32) }
            .then_some(reply)
    }

    pub(super) fn exchange<T>(
        &self,
        request: &mut [u8],
        interval_ms: u64,
        attempts: u8,
        decode: impl Fn(&[u8]) -> Option<T>,
    ) -> Option<T> {
        let report_id = request[0];
        if !unsafe { HidD_SetFeature(self.file.0, request.as_mut_ptr().cast(), self.len as u32) } {
            return None;
        }
        for _ in 0..attempts {
            thread::sleep(Duration::from_millis(interval_ms));
            if let Some(decoded) = self.get(report_id).as_deref().and_then(&decode) {
                return Some(decoded);
            }
        }
        None
    }
}
