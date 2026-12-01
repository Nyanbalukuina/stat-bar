use std::{
    collections::{BTreeMap, VecDeque},
    io::{BufRead, BufReader},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    System::Threading::CREATE_NO_WINDOW,
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

const WINDOW: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Capture {
    process: Option<Child>,
    executable: Option<PathBuf>,
    session: String,
    frame_window: Arc<Mutex<FrameWindow>>,
    error: Arc<Mutex<String>>,
    state: String,
}

impl Capture {
    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled && self.state.is_empty() {
            self.start();
        }
        if !enabled && self.state != "FPS capture is off" {
            self.stop();
            self.state = "FPS capture is off".into();
        } else if enabled && self.state == "FPS capture is off" {
            self.state.clear();
            self.start();
        }
    }

    fn start(&mut self) {
        let Some(path) = executable() else {
            self.state = "PresentMon.exe is missing".into();
            return;
        };
        self.session = format!("StatBar-{}", std::process::id());
        self.error.lock().unwrap().clear();
        *self.frame_window.lock().unwrap() = FrameWindow::default();
        let child = Command::new(&path)
            .args([
                "--output_stdout",
                "--no_console_stats",
                "--no_track_input",
                "--no_track_gpu",
                "--track_frame_type",
                "--session_name",
                &self.session,
                "--exclude",
                "dwm.exe",
                "--exclude",
                "explorer.exe",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        let mut child = match child {
            Ok(child) => child,
            Err(error) => {
                self.state = format!("PresentMon start failed: {error}");
                return;
            }
        };
        if let Some(output) = child.stdout.take() {
            let frame_window = self.frame_window.clone();
            thread::spawn(move || {
                let mut parser = Parser::default();
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    if let Some(frame) = parser.parse(&line) {
                        frame_window.lock().unwrap().add(frame, Instant::now());
                    }
                }
            });
        }
        if let Some(output) = child.stderr.take() {
            let error = self.error.clone();
            thread::spawn(move || {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    let line = line.trim();
                    let mut message = error.lock().unwrap();
                    if line.contains("failed to start trace session: access denied") {
                        *message =
                            "FPS: needs administrator rights or Performance Log Users membership"
                                .into();
                    } else if message.is_empty()
                        || (line.starts_with("error:") && !message.starts_with("FPS:"))
                    {
                        *message = line.chars().take(140).collect();
                    }
                }
            });
        }
        self.executable = Some(path);
        self.process = Some(child);
        self.state = "Waiting for foreground frames".into();
    }

    pub fn read(&mut self) -> (Option<u32>, String) {
        let Some(child) = self.process.as_mut() else {
            return (None, self.state.clone());
        };
        if let Ok(Some(exit)) = child.try_wait() {
            self.process.take();
            let error = self.error.lock().unwrap();
            self.state = if error.is_empty() {
                format!("PresentMon exited ({exit})")
            } else {
                error.clone()
            };
            return (None, self.state.clone());
        }
        let pid = foreground();
        let mut frames = self.frame_window.lock().unwrap();
        frames.select(pid);
        let fps = frames.read(Instant::now());
        let status = if fps.is_some() {
            format!("Capturing process {pid}")
        } else {
            self.state.clone()
        };
        (fps, status)
    }

    fn stop(&mut self) {
        let Some(mut child) = self.process.take() else {
            return;
        };
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        if let Some(executable) = &self.executable {
            let stopper = Command::new(executable)
                .args(["--session_name", &self.session, "--stop_existing_session"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            if let Ok(mut stopper) = stopper {
                let until = Instant::now() + Duration::from_millis(700);
                while Instant::now() < until && matches!(stopper.try_wait(), Ok(None)) {
                    thread::sleep(Duration::from_millis(20));
                }
                let _ = stopper.kill();
                let _ = stopper.wait();
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.stop();
    }
}

fn executable() -> Option<PathBuf> {
    let base = std::env::current_exe().ok()?;
    let folder = base.parent()?;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tools");
    [
        folder.join("PresentMon.exe"),
        source.join("PresentMon-2.6.0-x64.exe"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

fn foreground() -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    if pid == std::process::id() { 0 } else { pid }
}

struct Frame {
    pid: u32,
    chain: String,
    timestamp: f64,
    ms: f64,
}

#[derive(Default)]
struct Parser {
    fields: Option<[usize; 5]>,
    timestamp_ms: bool,
}

impl Parser {
    fn parse(&mut self, line: &str) -> Option<Frame> {
        let line = line.trim_start_matches('\u{feff}');
        let fields = csv(line)?;
        if fields.iter().any(|field| field == "ProcessID") {
            let find = |name| fields.iter().position(|field| field == name);
            self.fields = None;
            self.timestamp_ms = find("TimeInMs").is_some();
            self.fields = Some([
                find("ProcessID")?,
                find("SwapChainAddress")?,
                find("TimeInSeconds").or_else(|| find("TimeInMs"))?,
                find("MsBetweenPresents")?,
                find("FrameType")?,
            ]);
            return None;
        }
        let [pid, chain, timestamp, ms, kind] = self.fields?;
        if !matches!(fields.get(kind)?.as_str(), "Application" | "NotSet") {
            return None;
        }
        let ms: f64 = fields.get(ms)?.parse().ok()?;
        let mut timestamp: f64 = fields.get(timestamp)?.parse().ok()?;
        if self.timestamp_ms {
            timestamp /= 1000.0;
        }
        if !ms.is_finite() || ms <= 0.0 || !timestamp.is_finite() || timestamp < 0.0 {
            return None;
        }
        Some(Frame {
            pid: fields.get(pid)?.parse().ok()?,
            chain: fields.get(chain)?.clone(),
            timestamp,
            ms,
        })
    }
}

fn csv(line: &str) -> Option<Vec<String>> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(character) = chars.next() {
        match character {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                fields.last_mut()?.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => fields.push(String::new()),
            value => fields.last_mut()?.push(value),
        }
    }
    (!quoted).then_some(fields)
}

#[derive(Default)]
struct FrameWindow {
    pid: u32,
    chains: BTreeMap<String, VecDeque<(Instant, f64, f64)>>,
}

impl FrameWindow {
    fn select(&mut self, pid: u32) {
        if self.pid != pid {
            self.pid = pid;
            self.chains.clear();
        }
    }

    fn add(&mut self, frame: Frame, now: Instant) {
        if self.pid == 0 || frame.pid != self.pid {
            return;
        }
        if self.chains.len() >= 64 && !self.chains.contains_key(&frame.chain) {
            return;
        }
        let chain = self.chains.entry(frame.chain).or_default();
        if chain
            .back()
            .is_some_and(|sample| sample.1 >= frame.timestamp)
        {
            return;
        }
        chain.push_back((now, frame.timestamp, frame.ms));
        while chain
            .front()
            .is_some_and(|row| row.1 < frame.timestamp - 1.0)
            || chain.len() > 4096
        {
            chain.pop_front();
        }
    }

    fn read(&mut self, now: Instant) -> Option<u32> {
        self.chains.retain(|_, samples| {
            while samples
                .front()
                .is_some_and(|sample| now.duration_since(sample.0) >= WINDOW)
            {
                samples.pop_front();
            }
            !samples.is_empty()
        });
        let samples = self.chains.values().max_by_key(|samples| samples.len())?;
        let rate = samples.len() as f64 * 1000.0 / samples.iter().map(|row| row.2).sum::<f64>();
        (rate.is_finite() && rate <= f64::from(u32::MAX)).then(|| rate.round() as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_and_duplicate_frames_do_not_change_rate() {
        let mut parser = Parser::default();
        parser.parse(
            "Application,ProcessID,SwapChainAddress,TimeInSeconds,MsBetweenPresents,FrameType",
        );
        let mut window = FrameWindow::default();
        let now = Instant::now();
        window.select(7);
        for row in [
            "\"game, test\",7,a,0.1,10,Application",
            "game,7,a,0.1,1,Application",
            "game,7,a,0.2,10,NotSet",
            "game,7,a,0.3,1,AMD_AFMF",
            "game,8,b,0.2,1,Application",
            "game,7,b,0.2,1,Application",
        ] {
            if let Some(frame) = parser.parse(row) {
                window.add(frame, now);
            }
        }
        assert_eq!(window.read(now), Some(100));
        assert_eq!(window.read(now + WINDOW), None);
        window.select(8);
        assert_eq!(window.read(now), None);
    }
}
