pub mod taskbar;
mod taskbar_surface;

use crate::{
    battery, fps,
    gpu::{GpuMetrics, GpuSampler},
    metrics::{self, SystemMetrics, SystemSampler},
    settings::{self, Corner, Settings},
    win::{last_error, wide},
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io,
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use taskbar::Area;
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, RECT, SIZE,
        WPARAM,
    },
    Graphics::Gdi::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
            SetProcessDpiAwarenessContext,
        },
        Shell::{
            NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::*,
    },
};

const WM_TRAY: u32 = WM_APP + 1;
const WINDOW_CLASS: &str = "StatBarWindow";
const REFRESH: usize = 1;
const CLOSE_SMOKE: usize = 2;
const CORNERS: [(Corner, &str); 5] = [
    (Corner::Hidden, "Hidden"),
    (Corner::TopLeft, "Top left"),
    (Corner::TopRight, "Top right"),
    (Corner::BottomLeft, "Bottom left"),
    (Corner::BottomRight, "Bottom right"),
];

thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

struct App {
    host: HWND,
    corner: Panel,
    taskbar_panels: BTreeMap<usize, Panel>,
    options: Arc<Mutex<Settings>>,
    snapshot: Arc<Mutex<Snapshot>>,
    save: bool,
    taskbar_created: u32,
    tray_added: bool,
    taskbar_ink: u8,
    last_tray_attempt: Instant,
}

#[derive(Default)]
struct Panel {
    window: HWND,
    area: Option<Area>,
    layout: Layout,
    measured: Option<MeasureKey>,
    parent: HWND,
}

#[derive(Clone, PartialEq, Eq)]
struct MeasureKey {
    area: Area,
    dpi: u32,
    ribbon: Option<(Corner, bool)>,
    labels: Option<[String; 4]>,
    batteries: Vec<battery::Reading>,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Layout {
    lines: Vec<Draw>,
    font_height: i32,
}

#[derive(Clone, PartialEq, Eq)]
struct Draw {
    text: String,
    x: i32,
    y: i32,
    icon: bool,
}

#[derive(Clone, Default)]
struct Snapshot {
    system: SystemMetrics,
    temperature: Option<i32>,
    gpu: GpuMetrics,
    gpu_options: Vec<(String, String)>,
    fps: Option<u32>,
    fps_status: String,
    batteries: Vec<battery::Reading>,
    taskbars: Vec<taskbar::Placement>,
}

impl Snapshot {
    fn labels(&self) -> [String; 4] {
        let value = |value: Option<u32>| value.map_or("--".into(), |value| value.to_string());
        let cpu_temperature = self
            .temperature
            .map_or(String::new(), |value| format!(",{value}℃"));
        [
            format!("■FPS {}", value(self.fps)),
            format!(
                "■GPU {}%,{}℃",
                value(self.gpu.usage),
                value(self.gpu.temperature)
            ),
            format!("■CPU {}%{cpu_temperature}", value(self.system.cpu)),
            format!("■RAM {}%", value(self.system.ram)),
        ]
    }
}

pub fn run(demo: bool, smoke: bool) -> io::Result<()> {
    let _instance = if demo || smoke {
        None
    } else {
        // Keep the same mutex as the previous Rust releases across upgrades.
        let handle = unsafe { CreateMutexW(null(), 0, wide("Local\\RustPerfRibbon").as_ptr()) };
        if handle.is_null() {
            return Err(last_error());
        }
        let already_open = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let guard = Instance(handle);
        if already_open {
            return Ok(());
        }
        Some(guard)
    };
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let class_name = wide(WINDOW_CLASS);
    let module = unsafe { GetModuleHandleW(null()) };
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: module,
        lpszClassName: class_name.as_ptr(),
        hIcon: unsafe { LoadIconW(null_mut(), IDI_APPLICATION) },
        ..Default::default()
    };
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err(last_error());
    }
    let create = |title: &str, style| {
        let window = unsafe {
            CreateWindowExW(
                style,
                class_name.as_ptr(),
                wide(title).as_ptr(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        if window.is_null() {
            Err(last_error())
        } else {
            Ok(window)
        }
    };
    let host = create("StatBar", WS_EX_TOOLWINDOW)?;
    let overlay =
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT;
    let corner = create("StatBar corner", overlay)?;
    if unsafe { SetLayeredWindowAttributes(corner, 0, 255, LWA_ALPHA) } == 0 {
        return Err(last_error());
    }

    let mut options = if demo || smoke {
        Settings::default()
    } else {
        settings::load()
    };
    if demo || smoke {
        options.taskbar_performance = true;
        options.taskbar_battery = true;
    }
    let initial = if demo || smoke {
        Snapshot {
            system: SystemMetrics {
                cpu: Some(24),
                ram: Some(53),
            },
            temperature: Some(65),
            gpu: GpuMetrics {
                usage: Some(68),
                temperature: Some(62),
            },
            fps: Some(144),
            fps_status: "Demo data".into(),
            batteries: battery::demo(),
            ..Default::default()
        }
    } else {
        Snapshot::default()
    };
    let options = Arc::new(Mutex::new(options));
    let snapshot = Arc::new(Mutex::new(initial));
    let stop = Arc::new(AtomicBool::new(false));
    let fps_worker = if demo || smoke {
        None
    } else {
        Some(start_workers(&stop, &options, &snapshot))
    };
    periodic(&stop, &snapshot, Duration::from_millis(850), {
        let options = options.clone();
        move |snapshot| {
            if options.lock().unwrap().shows_taskbar() {
                let previous = snapshot.lock().unwrap().taskbars.clone();
                let taskbars = taskbar::refresh(&previous);
                snapshot.lock().unwrap().taskbars = taskbars;
            } else {
                snapshot.lock().unwrap().taskbars.clear();
            }
        }
    });
    let taskbar_created = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) };
    APP.with(|state| {
        let mut app = App {
            host,
            corner: Panel {
                window: corner,
                ..Default::default()
            },
            taskbar_panels: BTreeMap::new(),
            taskbar_ink: taskbar_surface::foreground(),
            options,
            snapshot,
            save: !demo && !smoke,
            taskbar_created,
            tray_added: false,
            last_tray_attempt: Instant::now() - Duration::from_secs(10),
        };
        if !smoke {
            app.add_tray();
        }
        app.refresh();
        state.replace(Some(app));
    });
    let timer = unsafe { SetTimer(host, REFRESH, 250, None) };
    if smoke {
        unsafe {
            SetTimer(host, CLOSE_SMOKE, 1800, None);
        }
    }
    let result = if timer == 0 {
        Err(last_error())
    } else {
        let mut message = MSG::default();
        loop {
            match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
                -1 => break Err(last_error()),
                0 => break Ok(()),
                _ => unsafe {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                },
            }
        }
    };
    stop.store(true, Ordering::Release);
    if let Some(worker) = fps_worker {
        worker.thread().unpark();
        let _ = worker.join();
    }
    APP.with(|state| {
        if let Some(mut app) = state.take() {
            for panel in app.taskbar_panels.values_mut() {
                panel.detach();
            }
            if app.tray_added {
                let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &app.tray_data()) };
            }
        }
    });
    unsafe {
        DestroyWindow(corner);
        DestroyWindow(host);
    }
    result
}

struct Instance(windows_sys::Win32::Foundation::HANDLE);

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn periodic<F>(
    stop: &Arc<AtomicBool>,
    snapshot: &Arc<Mutex<Snapshot>>,
    every: Duration,
    mut work: F,
) where
    F: FnMut(&Mutex<Snapshot>) + Send + 'static,
{
    let stop = stop.clone();
    let snapshot = snapshot.clone();
    thread::spawn(move || {
        while !stop.load(Ordering::Acquire) {
            work(&snapshot);
            thread::sleep(every);
        }
    });
}

fn start_workers(
    stop: &Arc<AtomicBool>,
    options: &Arc<Mutex<Settings>>,
    snapshot: &Arc<Mutex<Snapshot>>,
) -> thread::JoinHandle<()> {
    let mut system = SystemSampler::default();
    periodic(stop, snapshot, Duration::from_secs(1), move |snapshot| {
        snapshot.lock().unwrap().system = system.read();
    });
    periodic(stop, snapshot, Duration::from_secs(5), |snapshot| {
        let temperature = metrics::cpu_temperature();
        snapshot.lock().unwrap().temperature = temperature;
    });
    {
        let options = options.clone();
        let stop = stop.clone();
        let snapshot = snapshot.clone();
        thread::spawn(move || {
            let gpu = GpuSampler::new();
            snapshot.lock().unwrap().gpu_options = gpu.names();
            while !stop.load(Ordering::Acquire) {
                let selected = options.lock().unwrap().gpu.clone();
                let metrics = gpu.read(selected.as_deref());
                snapshot.lock().unwrap().gpu = metrics;
                thread::sleep(Duration::from_secs(1));
            }
        });
    }
    {
        let stop = stop.clone();
        let snapshot = snapshot.clone();
        thread::spawn(move || {
            let battery = battery::Sampler::new();
            while !stop.load(Ordering::Acquire) {
                let readings = battery.read();
                snapshot.lock().unwrap().batteries = readings;
                thread::sleep(Duration::from_secs(15));
            }
        });
    }
    let stop = stop.clone();
    let options = options.clone();
    let snapshot = snapshot.clone();
    thread::spawn(move || {
        let mut capture = fps::Capture::default();
        while !stop.load(Ordering::Acquire) {
            let enabled = options.lock().unwrap().fps;
            capture.set_enabled(enabled);
            let (fps, status) = capture.read();
            {
                let mut snapshot = snapshot.lock().unwrap();
                snapshot.fps = fps;
                snapshot.fps_status = status;
            }
            thread::park_timeout(Duration::from_millis(750));
        }
    })
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    if message == WM_NCHITTEST {
        return HTTRANSPARENT as LRESULT;
    }
    if message == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    if message == WM_ERASEBKGND {
        return 1;
    }
    if message == WM_PAINT {
        let mut paint = PAINTSTRUCT::default();
        let dc = unsafe { BeginPaint(window, &mut paint) };
        APP.with(|state| {
            if let Ok(state) = state.try_borrow()
                && let Some(app) = state.as_ref()
                && window == app.corner.window
            {
                app.corner.paint(dc);
            }
        });
        unsafe {
            EndPaint(window, &paint);
        }
        return 0;
    }
    if message == WM_TRAY && matches!(long as u32, WM_RBUTTONUP | WM_LBUTTONUP | WM_CONTEXTMENU) {
        menu();
        return 0;
    }
    let handled = APP.with(|state| {
        let Ok(mut state) = state.try_borrow_mut() else {
            return false;
        };
        let Some(app) = state.as_mut() else {
            return false;
        };
        if window != app.host {
            return false;
        }
        if message == app.taskbar_created && message != 0 {
            app.tray_added = false;
            app.add_tray();
            return true;
        }
        match message {
            WM_TIMER if word == REFRESH => app.refresh(),
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                let ink = taskbar_surface::foreground();
                if app.taskbar_ink != ink {
                    app.taskbar_ink = ink;
                    for panel in app.taskbar_panels.values_mut() {
                        panel.measured = None;
                    }
                    app.refresh();
                }
            }
            WM_TIMER if word == CLOSE_SMOKE => unsafe {
                PostQuitMessage(0);
            },
            WM_CLOSE => unsafe {
                PostQuitMessage(0);
            },
            WM_ENDSESSION if word != 0 => unsafe {
                PostQuitMessage(0);
            },
            _ => return false,
        }
        true
    });
    if handled {
        0
    } else {
        unsafe { DefWindowProcW(window, message, word, long) }
    }
}

impl App {
    fn tray_data(&self) -> NOTIFYICONDATAW {
        let mut info = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.host,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: unsafe { LoadIconW(null_mut(), IDI_APPLICATION) },
            ..Default::default()
        };
        let text = wide("StatBar");
        info.szTip[..text.len()].copy_from_slice(&text);
        info
    }

    fn add_tray(&mut self) {
        self.last_tray_attempt = Instant::now();
        self.tray_added = unsafe { Shell_NotifyIconW(NIM_ADD, &self.tray_data()) } != 0;
    }

    fn refresh(&mut self) {
        if self.save
            && !self.tray_added
            && self.last_tray_attempt.elapsed() >= Duration::from_secs(5)
        {
            self.add_tray();
        }
        let options = self.options.lock().unwrap().clone();
        let snapshot = self.snapshot.lock().unwrap().clone();
        let labels = snapshot.labels();
        let batteries: Vec<_> = snapshot
            .batteries
            .iter()
            .filter(|item| !options.hidden_devices.contains(&item.id))
            .collect();
        if options.corner == Corner::Hidden {
            self.corner.hide();
        } else {
            self.corner.update_corner(
                options.corner,
                options.ribbon_single_line,
                &labels,
                &batteries,
            );
        }
        let shows_taskbar = options.shows_taskbar();
        let placements: Vec<_> = if shows_taskbar {
            snapshot
                .taskbars
                .into_iter()
                .filter_map(|placement| Some((placement.parent_if_current()?, placement.area)))
                .collect()
        } else {
            Vec::new()
        };
        self.taskbar_panels.retain(|&key, panel| {
            if !shows_taskbar || unsafe { IsWindow(panel.parent) } == 0 {
                panel.detach();
                return false;
            }
            if !placements.iter().any(|(parent, _)| *parent as usize == key) {
                panel.hide();
            }
            true
        });
        let labels = options.taskbar_performance.then_some(&labels);
        let batteries = if options.taskbar_battery {
            &batteries[..]
        } else {
            &[]
        };
        for (parent, area) in placements {
            let panel = self.taskbar_panels.entry(parent as usize).or_default();
            if panel.attach(parent) {
                panel.update_taskbar(area, labels, batteries, self.taskbar_ink);
            }
        }
    }
}

enum Action {
    Corner(Corner),
    RibbonSingleLine,
    TaskbarPerformance,
    TaskbarBattery,
    Fps,
    Gpu(Option<String>),
    Device(String),
    Exit,
}

struct Menu {
    popup: HMENU,
    actions: Vec<Action>,
}

impl Menu {
    fn new() -> Option<Self> {
        let popup = unsafe { CreatePopupMenu() };
        (!popup.is_null()).then(|| Self {
            popup,
            actions: Vec::new(),
        })
    }

    fn item(&mut self, label: &str, checked: Option<bool>, action: Action) {
        self.actions.push(action);
        let flags = if checked == Some(true) {
            MF_CHECKED
        } else {
            MF_UNCHECKED
        };
        unsafe {
            AppendMenuW(
                self.popup,
                MF_STRING | flags,
                self.actions.len(),
                wide(label).as_ptr(),
            );
        }
    }

    fn caption(&self, label: &str) {
        unsafe {
            AppendMenuW(self.popup, MF_STRING | MF_GRAYED, 0, wide(label).as_ptr());
        }
    }

    fn separator(&self) {
        unsafe {
            AppendMenuW(self.popup, MF_SEPARATOR, 0, null());
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.popup);
        }
    }
}

fn menu() {
    let state = APP.with(|state| {
        let state = state.borrow();
        let app = state.as_ref()?;
        Some((
            app.host,
            app.options.lock().unwrap().clone(),
            app.snapshot.lock().unwrap().clone(),
        ))
    });
    let Some((host, options, snapshot)) = state else {
        return;
    };
    let Some(mut menu) = Menu::new() else {
        return;
    };
    menu.caption("Corner ribbon");
    for (corner, label) in CORNERS {
        menu.item(
            label,
            Some(options.corner == corner),
            Action::Corner(corner),
        );
    }
    menu.item(
        "Single line",
        Some(options.ribbon_single_line),
        Action::RibbonSingleLine,
    );
    menu.separator();
    menu.caption("Taskbar");
    menu.item(
        "Performance",
        Some(options.taskbar_performance),
        Action::TaskbarPerformance,
    );
    menu.item(
        "Battery",
        Some(options.taskbar_battery),
        Action::TaskbarBattery,
    );
    menu.separator();
    menu.item("FPS capture", Some(options.fps), Action::Fps);
    menu.caption(&snapshot.fps_status.replace('&', "&&"));
    if !snapshot.gpu_options.is_empty() {
        menu.separator();
        menu.item(
            "GPU: Automatic",
            Some(options.gpu.is_none()),
            Action::Gpu(None),
        );
        for (key, name) in snapshot.gpu_options {
            menu.item(
                &format!("GPU: {}", name.replace('&', "&&")),
                Some(options.gpu.as_ref() == Some(&key)),
                Action::Gpu(Some(key)),
            );
        }
    }
    menu.separator();
    menu.caption("Peripheral batteries");
    if snapshot.batteries.is_empty() {
        menu.caption("No battery readings");
    }
    for device in snapshot.batteries {
        menu.item(
            &format!("{}   {}", device.name.replace('&', "&&"), device.text()),
            Some(!options.hidden_devices.contains(&device.id)),
            Action::Device(device.id),
        );
    }
    menu.separator();
    menu.item("Exit", None, Action::Exit);
    let mut cursor = POINT::default();
    let command = unsafe {
        GetCursorPos(&mut cursor);
        SetForegroundWindow(host);
        let result = TrackPopupMenu(
            menu.popup,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            cursor.x,
            cursor.y,
            0,
            host,
            null(),
        );
        PostMessageW(host, WM_NULL, 0, 0);
        result
    };
    if command > 0
        && let Some(action) = menu.take_action((command - 1) as usize)
    {
        apply(action);
    }
}

impl Menu {
    fn take_action(&mut self, index: usize) -> Option<Action> {
        (index < self.actions.len()).then(|| self.actions.swap_remove(index))
    }
}

fn apply(action: Action) {
    if matches!(action, Action::Exit) {
        unsafe {
            PostQuitMessage(0);
        }
        return;
    }
    let error = APP.with(|state| {
        let mut state = state.borrow_mut();
        let app = state.as_mut()?;
        let settings = {
            let mut settings = app.options.lock().unwrap();
            match action {
                Action::Corner(corner) => settings.corner = corner,
                Action::RibbonSingleLine => {
                    settings.ribbon_single_line = !settings.ribbon_single_line
                }
                Action::TaskbarPerformance => {
                    settings.taskbar_performance = !settings.taskbar_performance
                }
                Action::TaskbarBattery => settings.taskbar_battery = !settings.taskbar_battery,
                Action::Fps => settings.fps = !settings.fps,
                Action::Gpu(value) => settings.gpu = value,
                Action::Device(id) => {
                    if !settings.hidden_devices.remove(&id) {
                        settings.hidden_devices.insert(id);
                    }
                }
                Action::Exit => unreachable!(),
            }
            settings.clone()
        };
        app.refresh();
        if app.save {
            settings::save(&settings).err()
        } else {
            None
        }
    });
    if let Some(error) = error {
        crate::win::show_error(&format!("Settings could not be saved: {error}"));
    }
}

struct Canvas {
    window: HWND,
    dc: HDC,
    normal: HFONT,
    icon: HFONT,
}

impl Canvas {
    fn new(window: HWND, height: i32, quality: u8) -> Option<Self> {
        let dc = unsafe { GetDC(window) };
        if dc.is_null() {
            return None;
        }
        let font = |face: &str| unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                quality.into(),
                0,
                wide(face).as_ptr(),
            )
        };
        Some(Self {
            window,
            dc,
            normal: font("Segoe UI"),
            icon: font("Segoe MDL2 Assets"),
        })
    }

    fn draw_lines(&self, dc: HDC, lines: &[Draw]) {
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x00ffffff);
        }
        for line in lines {
            let text: Vec<_> = line.text.encode_utf16().collect();
            unsafe {
                let previous = SelectObject(dc, if line.icon { self.icon } else { self.normal });
                TextOutW(dc, line.x, line.y, text.as_ptr(), text.len() as i32);
                SelectObject(dc, previous);
            }
        }
    }

    fn width(&self, text: &str, icon: bool) -> i32 {
        let text: Vec<_> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let previous = SelectObject(self.dc, if icon { self.icon } else { self.normal });
            GetTextExtentPoint32W(self.dc, text.as_ptr(), text.len() as i32, &mut size);
            SelectObject(self.dc, previous);
        }
        size.cx
    }

    fn digit_width(&self) -> i32 {
        ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"]
            .iter()
            .map(|digit| self.width(digit, false))
            .max()
            .unwrap_or_default()
    }

    fn number_width(&self, text: &str, digit_width: i32) -> i32 {
        let suffix = text.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '-');
        let width = self.width(text, false);
        if suffix == text {
            return width;
        }
        let sign_width = if text.starts_with('-') && !text.starts_with("--") {
            self.width("-", false)
        } else {
            0
        };
        width.max(2 * digit_width + sign_width + self.width(suffix, false))
    }

    fn push_metric(
        &self,
        lines: &mut Vec<Draw>,
        label: &str,
        mut x: i32,
        y: i32,
        digit: i32,
    ) -> i32 {
        let mut parts = label.split_inclusive(' ');
        if let Some(prefix) = parts.next() {
            lines.push(Draw {
                text: prefix.into(),
                x,
                y,
                icon: false,
            });
            x += self.width(prefix, false);
        }
        // Usage and temperature occupy separate slots in the same metric.
        for value in parts.flat_map(|part| part.split_inclusive(',')) {
            x += self.number_width(value, digit);
            lines.push(Draw {
                text: value.into(),
                x: x - self.width(value, false),
                y,
                icon: false,
            });
        }
        x
    }

    fn glyph_center_twice(&self, text: &str, icon: bool) -> Option<i32> {
        let transform = MAT2 {
            eM11: FIXED { fract: 0, value: 1 },
            eM22: FIXED { fract: 0, value: 1 },
            ..Default::default()
        };
        let mut metrics = TEXTMETRICW::default();
        let previous = unsafe { SelectObject(self.dc, if icon { self.icon } else { self.normal }) };
        let measured = unsafe { GetTextMetricsW(self.dc, &mut metrics) } != 0;
        let mut top = i32::MAX;
        let mut bottom = i32::MIN;
        if measured {
            for character in text.encode_utf16() {
                let mut glyph = GLYPHMETRICS::default();
                let result = unsafe {
                    GetGlyphOutlineW(
                        self.dc,
                        character.into(),
                        GGO_METRICS,
                        &mut glyph,
                        0,
                        null_mut(),
                        &transform,
                    )
                };
                if result != GDI_ERROR as u32 && glyph.gmBlackBoxY > 0 {
                    let glyph_top = metrics.tmAscent - glyph.gmptGlyphOrigin.y;
                    top = top.min(glyph_top);
                    bottom = bottom.max(glyph_top + glyph.gmBlackBoxY as i32);
                }
            }
        }
        unsafe { SelectObject(self.dc, previous) };
        (top < bottom).then(|| top + bottom)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.normal);
            DeleteObject(self.icon);
            ReleaseDC(self.window, self.dc);
        }
    }
}

fn scaled(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

impl Panel {
    fn attach(&mut self, parent: HWND) -> bool {
        if self.parent == parent && !parent.is_null() && unsafe { IsWindow(self.window) } != 0 {
            return true;
        }
        self.detach();
        if parent.is_null() {
            return false;
        }
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                wide(WINDOW_CLASS).as_ptr(),
                wide("StatBar taskbar").as_ptr(),
                WS_CHILD | WS_CLIPSIBLINGS,
                0,
                0,
                1,
                1,
                parent,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        if window.is_null() {
            return false;
        }
        self.window = window;
        self.parent = parent;
        true
    }

    fn detach(&mut self) {
        let mut owner = 0;
        if !self.window.is_null() {
            unsafe {
                GetWindowThreadProcessId(self.window, &mut owner);
            }
        }
        if owner == std::process::id() {
            unsafe {
                DestroyWindow(self.window);
            }
        }
        *self = Self::default();
    }

    fn needs_measure(
        &mut self,
        area: Area,
        dpi: u32,
        ribbon: Option<(Corner, bool)>,
        labels: Option<&[String; 4]>,
        batteries: &[&battery::Reading],
    ) -> bool {
        let key = MeasureKey {
            area,
            dpi,
            ribbon,
            labels: labels.cloned(),
            batteries: batteries.iter().map(|reading| (*reading).clone()).collect(),
        };
        if self.measured.as_ref() == Some(&key) {
            return false;
        }
        self.measured = Some(key);
        true
    }
    fn hide(&mut self) {
        self.measured = None;
        if self.area.take().is_some() {
            unsafe {
                ShowWindow(self.window, SW_HIDE);
            }
        }
    }

    fn replace(&mut self, area: Area, layout: Layout) {
        if self.area != Some(area) {
            unsafe {
                SetWindowPos(
                    self.window,
                    HWND_TOPMOST,
                    area.left,
                    area.top,
                    area.width(),
                    area.height(),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
                );
            }
            self.area = Some(area);
        }
        if self.layout != layout {
            self.layout = layout;
            unsafe {
                InvalidateRect(self.window, null(), 0);
            }
        }
    }

    fn update_corner(
        &mut self,
        corner: Corner,
        single_line: bool,
        labels: &[String; 4],
        batteries: &[&battery::Reading],
    ) {
        let mut screen = RECT::default();
        if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut screen).cast(), 0) } == 0 {
            self.hide();
            return;
        }
        let dpi = unsafe { GetDpiForSystem() }.max(96);
        if !self.needs_measure(
            screen.into(),
            dpi,
            Some((corner, single_line)),
            Some(labels),
            batteries,
        ) {
            return;
        }
        let height = scaled(13, dpi);
        let padding = scaled(4, dpi);
        let line = height + scaled(3, dpi);
        let Some(canvas) = Canvas::new(self.window, height, CLEARTYPE_QUALITY) else {
            self.measured = None;
            return;
        };
        let digit_width = canvas.digit_width();
        let mut lines = Vec::new();
        let mut performance_right = padding;
        for (index, label) in labels.iter().enumerate() {
            if index > 0 {
                performance_right += canvas.width(" ", false);
            }
            performance_right =
                canvas.push_metric(&mut lines, label, performance_right, padding, digit_width);
        }
        let performance_count = lines.len();
        let available_width = screen.right - screen.left;
        let (mut battery_right, battery_y) = if single_line {
            (performance_right, padding)
        } else {
            (padding, padding + line)
        };
        for item in batteries {
            let icon = item.kind.glyph();
            let text = item.text();
            let x = battery_right
                + if single_line || lines.len() > performance_count {
                    2 * padding
                } else {
                    0
                };
            let text_x = x + canvas.width(icon, true).max(height) + padding;
            let right = text_x + canvas.number_width(&text, digit_width);
            if right + padding > available_width {
                break;
            }
            let icon_offset = canvas
                .glyph_center_twice(&text, false)
                .zip(canvas.glyph_center_twice(icon, true))
                .map_or(0, |(text, icon)| (text - icon).div_euclid(2));
            lines.push(Draw {
                text: icon.into(),
                x,
                y: battery_y + icon_offset,
                icon: true,
            });
            lines.push(Draw {
                x: right - canvas.width(&text, false),
                text,
                y: battery_y,
                icon: false,
            });
            battery_right = right;
        }
        let width = (performance_right.max(battery_right) + padding).min(available_width);
        let rows = if !single_line && lines.len() > performance_count {
            2
        } else {
            1
        };
        let height_px = line * rows + 2 * padding;
        let x = if matches!(corner, Corner::TopRight | Corner::BottomRight) {
            screen.right - width
        } else {
            screen.left
        };
        let y = if matches!(corner, Corner::BottomLeft | Corner::BottomRight) {
            screen.bottom - height_px
        } else {
            screen.top
        };
        self.replace(
            Area {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height_px,
            },
            Layout {
                lines,
                font_height: height,
            },
        );
    }

    fn update_taskbar(
        &mut self,
        area: Area,
        labels: Option<&[String; 4]>,
        batteries: &[&battery::Reading],
        foreground: u8,
    ) {
        if labels.is_none() && batteries.is_empty() {
            self.hide();
            return;
        }
        let dpi = unsafe { GetDpiForWindow(self.parent) }.max(96);
        if !self.needs_measure(area, dpi, None, labels, batteries) {
            return;
        }
        let pad = scaled(5, dpi);
        let height = scaled(12, dpi).min((area.height() - 6) / 2);
        if height < 9 {
            self.hide();
            return;
        }
        let row = height + 2;
        let y = (area.height() - 2 * row) / 2;
        let Some(canvas) = Canvas::new(self.window, height, ANTIALIASED_QUALITY) else {
            self.measured = None;
            return;
        };
        let digit_width = canvas.digit_width();
        let mut lines = Vec::new();
        let mut width = 0;
        if let Some(labels) = labels {
            let [fps, gpu, cpu, ram] = labels;
            let left_right = canvas
                .push_metric(&mut lines, fps, pad, y, digit_width)
                .max(canvas.push_metric(&mut lines, ram, pad, y + row, digit_width))
                .max(pad + canvas.width("■FPS 999", false))
                .max(pad + canvas.width("■RAM 100%", false));
            let right_x = left_right + canvas.width(" ", false);
            width = canvas
                .push_metric(&mut lines, gpu, right_x, y, digit_width)
                .max(canvas.push_metric(&mut lines, cpu, right_x, y + row, digit_width))
                + pad;
            if width > area.width() {
                self.hide();
                return;
            }
        }
        for device in batteries {
            let icon = device.kind.glyph();
            let icon_width = canvas.width(icon, true).max(height);
            let text = device.text();
            let text_width = canvas.width(&text, false);
            let slot_width = canvas
                .number_width(&text, digit_width)
                .max(canvas.width("100%", false));
            let required = 3 * pad + icon_width + slot_width;
            if width + required > area.width() {
                break;
            }
            let x = width + pad;
            let line_y = (area.height() - row) / 2;
            lines.push(Draw {
                text: icon.into(),
                x,
                y: line_y,
                icon: true,
            });
            lines.push(Draw {
                text,
                x: x + icon_width + pad + slot_width - text_width,
                y: line_y,
                icon: false,
            });
            width += required;
        }
        if lines.is_empty() {
            self.hide();
            return;
        }
        let bounds = Area {
            left: area.right - width,
            ..area
        };
        let size = SIZE {
            cx: width,
            cy: area.height(),
        };
        if !taskbar_surface::draw(self.window, &canvas, size, &lines, foreground) {
            self.measured = None;
            return;
        }
        if self.area != Some(bounds) {
            let mut origin = POINT {
                x: bounds.left,
                y: bounds.top,
            };
            unsafe {
                MapWindowPoints(null_mut(), self.parent, &mut origin, 1);
            }
            if unsafe {
                SetWindowPos(
                    self.window,
                    HWND_TOP,
                    origin.x,
                    origin.y,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
                )
            } == 0
            {
                self.hide();
                return;
            }
            self.area = Some(bounds);
        }
    }

    fn paint(&self, dc: HDC) {
        if self.layout.lines.is_empty() {
            return;
        }
        let mut client = RECT::default();
        unsafe {
            GetClientRect(self.window, &mut client);
            FillRect(dc, &client, GetStockObject(BLACK_BRUSH) as HBRUSH);
        }
        if let Some(canvas) = Canvas::new(self.window, self.layout.font_height, CLEARTYPE_QUALITY) {
            canvas.draw_lines(dc, &self.layout.lines);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_reserve_the_same_width_for_single_and_double_digits() {
        let canvas = Canvas::new(null_mut(), 13, CLEARTYPE_QUALITY).unwrap();
        let digit = canvas.digit_width();
        assert!(digit > 0);
        for (single, double) in [
            ("9", "10"),
            ("9%,", "10%,"),
            ("9℃", "10℃"),
            ("9% ⚡", "10% ⚡"),
        ] {
            assert_eq!(
                canvas.number_width(single, digit),
                canvas.number_width(double, digit)
            );
        }
        assert!(canvas.number_width("100%", digit) >= canvas.width("100%", false));

        let taskbar = Canvas::new(null_mut(), 12, ANTIALIASED_QUALITY).unwrap();
        let digit = taskbar.digit_width();
        let width = |label| taskbar.push_metric(&mut Vec::new(), label, 0, 0, digit);
        assert_eq!(width("■GPU 9%,9℃"), width("■GPU 10%,10℃"));
    }

    #[test]
    fn missing_cpu_temperature_is_omitted() {
        let mut snapshot = Snapshot {
            system: SystemMetrics {
                cpu: Some(24),
                ram: Some(53),
            },
            ..Default::default()
        };
        assert_eq!(snapshot.labels()[2], "■CPU 24%");
        snapshot.temperature = Some(65);
        assert_eq!(snapshot.labels()[2], "■CPU 24%,65℃");
    }
}
