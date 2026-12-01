mod etw;

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
};
use windows_sys::Win32::{
    Foundation::ERROR_ACCESS_DENIED,
    UI::WindowsAndMessaging::{GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId},
};

#[derive(Default)]
pub struct Capture {
    trace: Option<etw::Trace>,
    frames: Arc<Mutex<FrameWindow>>,
    enabled: bool,
    status: String,
}

impl Capture {
    pub fn set_enabled(&mut self, enabled: bool) {
        if self.enabled == enabled && !self.status.is_empty() {
            return;
        }
        self.enabled = enabled;
        self.trace = None;
        if !enabled {
            self.status = "FPS capture is off".into();
            return;
        }

        *self.frames.lock().unwrap() = FrameWindow {
            pid: foreground(),
            ..Default::default()
        };
        match etw::Trace::start(self.frames.clone()) {
            Ok(trace) => {
                self.trace = Some(trace);
                self.status = "Waiting for foreground DirectX frames".into();
            }
            Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                self.status =
                    "FPS: needs administrator rights or Performance Log Users membership".into();
            }
            Err(error) => self.status = format!("FPS trace could not start: {error}"),
        }
    }

    pub fn read(&mut self) -> (Option<u32>, String) {
        let Some(trace) = &self.trace else {
            return (None, self.status.clone());
        };
        if trace.has_finished() {
            self.trace = None;
            self.status = "Windows FPS trace stopped; toggle FPS capture to retry".into();
            return (None, self.status.clone());
        }

        let pid = foreground();
        let mut frames = self.frames.lock().unwrap();
        frames.select(pid);
        let fps = frames.read(etw::counter(), trace.frequency);
        let status = if fps.is_some() {
            format!("Capturing process {pid}")
        } else {
            self.status.clone()
        };
        (fps, status)
    }
}

fn foreground() -> u32 {
    let mut pid = 0;
    let mut shell = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        GetWindowThreadProcessId(GetShellWindow(), &mut shell);
    }
    if pid == std::process::id() || pid == shell {
        0
    } else {
        pid
    }
}

#[derive(Default)]
struct FrameWindow {
    pid: u32,
    chains: BTreeMap<(etw::Api, u64), VecDeque<i64>>,
    pending: BTreeMap<(etw::Api, u16, u32), (u64, i64)>,
}

impl FrameWindow {
    fn select(&mut self, pid: u32) {
        if self.pid != pid {
            self.pid = pid;
            self.chains.clear();
            self.pending.clear();
        }
    }

    fn present(&mut self, api: etw::Api, chain: u64, stamp: i64) {
        let key = (api, chain);
        if self.chains.len() >= 64 && !self.chains.contains_key(&key) {
            return;
        }
        let samples = self.chains.entry(key).or_default();
        if samples.back().is_some_and(|last| *last >= stamp) {
            return;
        }
        samples.push_back(stamp);
        if samples.len() > 4096 {
            samples.pop_front();
        }
    }

    fn read(&mut self, now: i64, frequency: i64) -> Option<u32> {
        self.chains.retain(|_, samples| {
            let Some(&last) = samples.back() else {
                return false;
            };
            // ETW may deliver real-time events in one-second batches.
            if now.saturating_sub(last) >= 2 * frequency {
                return false;
            }
            while samples
                .front()
                .is_some_and(|first| last - first > frequency)
            {
                samples.pop_front();
            }
            true
        });
        let samples = self.chains.values().max_by_key(|samples| samples.len())?;
        let span = samples.back()? - samples.front()?;
        (span > 0)
            .then(|| ((samples.len() - 1) as f64 * frequency as f64 / span as f64).round() as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fps_uses_one_active_swap_chain_and_expires_after_focus_changes() {
        let mut frames = FrameWindow::default();
        frames.select(7);
        for stamp in [100, 110, 110, 120, 130] {
            frames.present(etw::Api::Dxgi, 1, stamp);
        }
        frames.present(etw::Api::Dxgi, 2, 128);
        frames.present(etw::Api::Dxgi, 2, 130);
        assert_eq!(frames.read(130, 1_000), Some(100));
        assert_eq!(frames.read(2_130, 1_000), None);
        frames.present(etw::Api::Dxgi, 1, 2_200);
        frames.select(8);
        assert_eq!(frames.read(2_200, 1_000), None);
    }
}
