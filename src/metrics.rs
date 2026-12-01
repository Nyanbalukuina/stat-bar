use crate::win::ComApartment;
use windows::Win32::System::{
    Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
    Wmi::{IWbemLocator, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WbemLocator},
};
use windows::core::{BSTR, w};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemMetrics {
    pub cpu: Option<u32>,
    pub ram: Option<u32>,
}

#[derive(Default)]
pub struct SystemSampler {
    previous: Option<[u64; 3]>,
}

impl SystemSampler {
    pub fn read(&mut self) -> SystemMetrics {
        let mut times = [FILETIME::default(); 3];
        let cpu =
            if unsafe { GetSystemTimes(&raw mut times[0], &raw mut times[1], &raw mut times[2]) }
                != 0
            {
                let current = times.map(|time| {
                    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
                });
                self.previous
                    .replace(current)
                    .and_then(|previous| cpu_load(previous, current))
            } else {
                None
            };

        let mut memory = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        let ram =
            (unsafe { GlobalMemoryStatusEx(&mut memory) } != 0).then_some(memory.dwMemoryLoad);
        SystemMetrics { cpu, ram }
    }
}

fn cpu_load(previous: [u64; 3], current: [u64; 3]) -> Option<u32> {
    let idle = current[0].checked_sub(previous[0])?;
    let kernel = current[1].checked_sub(previous[1])?;
    let user = current[2].checked_sub(previous[2])?;
    let total = kernel + user;
    (total > 0 && idle <= total)
        .then(|| ((total - idle) as f64 * 100.0 / total as f64).round() as u32)
}

pub fn cpu_temperature() -> Option<i32> {
    let _apartment = ComApartment::start().ok()?;
    let locator: IWbemLocator =
        unsafe { CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER) }.ok()?;
    let service = unsafe {
        locator.ConnectServer(
            &BSTR::from(r"ROOT\LibreHardwareMonitor"),
            &BSTR::new(),
            &BSTR::new(),
            &BSTR::new(),
            0,
            &BSTR::new(),
            None,
        )
    }
    .ok()?;
    let results = unsafe {
        service.ExecQuery(&BSTR::from("WQL"),
            &BSTR::from("SELECT Value FROM Sensor WHERE SensorType = 'Temperature' AND (Name = 'CPU Package' OR Name = 'Core (Tdie)')"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)
    }.ok()?;
    let mut hottest = None;
    loop {
        let mut objects = [None];
        let mut count = 0;
        unsafe { results.Next(300, &mut objects, &mut count) }
            .ok()
            .ok()?;
        let Some(object) = objects[0].take() else {
            break;
        };
        let mut value = windows::Win32::System::Variant::VARIANT::default();
        if unsafe { object.Get(w!("Value"), 0, &mut value, None, None) }.is_ok() {
            use windows::Win32::System::Variant::{VariantClear, VariantToDouble};
            let reading = unsafe { VariantToDouble(&value) };
            let _ = unsafe { VariantClear(&mut value) };
            if let Ok(reading) = reading
                && (0.0..=150.0).contains(&reading)
            {
                let reading = reading.round() as i32;
                hottest = Some(hottest.map_or(reading, |current: i32| current.max(reading)));
            }
        }
    }
    hottest
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_percent_uses_idle_in_kernel_time() {
        assert_eq!(cpu_load([10, 20, 30], [60, 90, 60]), Some(50));
        assert_eq!(cpu_load([1; 3], [1; 3]), None);
        assert_eq!(cpu_load([2; 3], [1; 3]), None);
    }
}
