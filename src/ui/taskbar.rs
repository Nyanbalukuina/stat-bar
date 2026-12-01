use crate::win::ComApartment;
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::HWND as ComWindow,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            Variant::VARIANT,
        },
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationElement, TreeScope_Descendants,
            UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_PROPERTY_ID,
        },
    },
    core::{BSTR, w},
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow},
    UI::WindowsAndMessaging::{FindWindowExW, GetWindowRect, IsWindowVisible},
};

const RETAIN_FOR: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub fn width(self) -> i32 {
        self.right - self.left
    }

    pub fn height(self) -> i32 {
        self.bottom - self.top
    }

    fn contains(self, child: Self) -> bool {
        child.width() > 0
            && child.height() > 0
            && self.left <= child.left
            && child.right <= self.right
            && child.top < self.bottom
            && child.bottom > self.top
    }
}

impl From<RECT> for Area {
    fn from(value: RECT) -> Self {
        Self {
            left: value.left,
            top: value.top,
            right: value.right,
            bottom: value.bottom,
        }
    }
}

fn rectangle(window: HWND) -> Option<Area> {
    let mut rect = RECT::default();
    (!window.is_null()
        && unsafe { IsWindowVisible(window) != 0 && GetWindowRect(window, &mut rect) != 0 })
    .then(|| rect.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    window: usize,
    bounds: Area,
    tray: Option<Area>,
    primary: bool,
}

#[derive(Clone, Copy)]
pub struct Placement {
    frame: Frame,
    pub area: Area,
    observed: Instant,
}

impl Placement {
    pub fn parent_if_current(self) -> Option<HWND> {
        let parent = self.frame.window as HWND;
        (self.observed.elapsed() <= RETAIN_FOR
            && frame(parent, self.frame.primary) == Some(self.frame))
        .then_some(parent)
    }
}

fn frame(bar: HWND, primary: bool) -> Option<Frame> {
    let bounds = rectangle(bar)?;
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let display = unsafe { MonitorFromWindow(bar, MONITOR_DEFAULTTONULL) };
    if display.is_null() || unsafe { GetMonitorInfoW(display, &mut monitor) } == 0 {
        return None;
    }
    if bounds.top < monitor.rcMonitor.top
        || bounds.bottom > monitor.rcMonitor.bottom
        || bounds.width() <= bounds.height()
        || bounds.height() < 24
    {
        return None;
    }
    let class = if primary {
        w!("TrayNotifyWnd")
    } else {
        w!("ClockButton")
    };
    let tray = unsafe { FindWindowExW(bar, null_mut(), class.as_ptr(), null()) };
    let tray = rectangle(tray).filter(|tray| bounds.contains(*tray) && tray.left > bounds.left);
    if primary && tray.is_none() {
        return None;
    }
    Some(Frame {
        window: bar as usize,
        bounds,
        tray,
        primary,
    })
}

pub fn refresh(previous: &[Placement]) -> Vec<Placement> {
    // All calls to the UI Automation provider happen on the background sampler.
    let apartment = ComApartment::start().ok();
    let automation: Option<IUIAutomation> = apartment
        .as_ref()
        .and_then(|_| unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok());
    let mut placements = Vec::new();
    for (primary, class) in [
        (true, w!("Shell_TrayWnd")),
        (false, w!("Shell_SecondaryTrayWnd")),
    ] {
        let mut bar = null_mut();
        loop {
            bar = unsafe { FindWindowExW(null_mut(), bar, class.as_ptr(), null()) };
            if bar.is_null() {
                break;
            }
            let Some(frame) = frame(bar, primary) else {
                continue;
            };
            let measured = automation
                .as_ref()
                .and_then(|automation| measure(automation, frame));
            placements.extend(update_placement(frame, measured, previous, Instant::now()));
        }
    }
    placements
}

fn update_placement(
    frame: Frame,
    measured: Option<Option<Area>>,
    previous: &[Placement],
    now: Instant,
) -> Option<Placement> {
    match measured {
        Some(Some(area)) => Some(Placement {
            frame,
            area,
            observed: now,
        }),
        Some(None) => None,
        None => previous
            .iter()
            .copied()
            .find(|old| old.frame == frame && now.duration_since(old.observed) <= RETAIN_FOR),
    }
}

pub fn find() -> Vec<Area> {
    refresh(&[])
        .into_iter()
        .map(|placement| placement.area)
        .collect()
}

fn control_bounds(
    automation: &IUIAutomation,
    root: &IUIAutomationElement,
    property: UIA_PROPERTY_ID,
    name: &str,
    bar: Area,
) -> Option<Vec<Area>> {
    let value = VARIANT::from(BSTR::from(name));
    let condition = unsafe { automation.CreatePropertyCondition(property, &value) }.ok()?;
    let elements = unsafe { root.FindAll(TreeScope_Descendants, &condition) }.ok()?;
    let mut result = Vec::new();
    for index in 0..unsafe { elements.Length() }.ok()?.min(256) {
        let element = unsafe { elements.GetElement(index) }.ok()?;
        if !unsafe { element.CurrentIsOffscreen() }.ok()?.as_bool() {
            let rect = unsafe { element.CurrentBoundingRectangle() }.ok()?;
            let area = Area {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            };
            if bar.contains(area) {
                result.push(area);
            }
        }
    }
    Some(result)
}

fn measure(automation: &IUIAutomation, frame: Frame) -> Option<Option<Area>> {
    let Frame {
        window,
        bounds,
        tray,
        primary,
    } = frame;
    let root = unsafe { automation.ElementFromHandle(ComWindow(window as HWND)) }.ok()?;
    let mut left = bounds.left;
    let mut right = tray.map_or(bounds.right, |clock| clock.left);
    if !primary {
        // The Windows 11 secondary clock is a XAML element, often with no HWND.
        for element in control_bounds(
            automation,
            &root,
            UIA_AutomationIdPropertyId,
            "SystemTrayIcon",
            bounds,
        )? {
            if element.left > bounds.left {
                right = right.min(element.left);
            }
        }
    }

    let mut saw_taskbar_controls = false;
    for (name, task_button) in [
        ("Taskbar.TaskListButtonAutomationPeer", true),
        ("Taskbar.TaskListLabeledButtonAutomationPeer", true),
        ("Taskbar.ExperienceToggleButtonAutomationPeer", false),
        ("Taskbar.SearchBoxAutomationPeer", false),
    ] {
        for control in control_bounds(automation, &root, UIA_ClassNamePropertyId, name, bounds)? {
            saw_taskbar_controls = true;
            let center = control.left + control.width() / 2;
            if !task_button && center >= bounds.left + bounds.width() * 3 / 4 {
                right = right.min(control.left);
            } else if control.left < right {
                left = left.max(control.right);
            }
        }
    }
    // Hold a recent result only when the automation tree is temporarily empty.
    if !saw_taskbar_controls {
        return None;
    }
    let area = Area {
        left: left + 4,
        right: right - 4,
        ..bounds
    };
    Some((area.width() > 0).then_some(area))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporary_measurement_is_retained_for_the_same_display_only() {
        let bounds = Area {
            left: -1920,
            top: 1032,
            right: 0,
            bottom: 1080,
        };
        let second_bar = Frame {
            window: 2,
            bounds,
            tray: None,
            primary: false,
        };
        let main_bar = Frame {
            window: 1,
            bounds,
            tray: None,
            primary: true,
        };
        let gap = Area {
            left: -600,
            right: -90,
            ..bounds
        };
        let now = Instant::now();
        let previous = [update_placement(second_bar, Some(Some(gap)), &[], now).unwrap()];
        assert_eq!(
            update_placement(second_bar, None, &previous, now)
                .unwrap()
                .area,
            gap
        );
        assert!(update_placement(main_bar, None, &previous, now).is_none());
        assert!(update_placement(second_bar, Some(None), &previous, now).is_none());
        assert!(
            update_placement(second_bar, None, &previous, now + Duration::from_secs(4)).is_none()
        );
    }
}
