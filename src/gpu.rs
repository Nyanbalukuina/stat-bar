use crate::win::Library;
use std::{
    ffi::{CStr, c_char, c_void},
    ptr::null_mut,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuMetrics {
    pub usage: Option<u32>,
    pub temperature: Option<u32>,
}

pub struct GpuSampler {
    nvidia: Option<Nvml>,
    amd: Option<Adlx>,
}

impl GpuSampler {
    pub fn new() -> Self {
        Self {
            nvidia: Nvml::open(),
            amd: Adlx::open(),
        }
    }

    pub fn names(&self) -> Vec<(String, String)> {
        let mut names = Vec::new();
        if let Some(nvidia) = &self.nvidia {
            names.extend(
                nvidia
                    .adapters
                    .iter()
                    .map(|(id, name, _)| (id.clone(), name.clone())),
            );
        }
        if let Some(amd) = &self.amd {
            names.extend(
                amd.adapters
                    .iter()
                    .map(|(id, name, _)| (id.clone(), name.clone())),
            );
        }
        names
    }

    pub fn read(&self, selection: Option<&str>) -> GpuMetrics {
        let nv = self
            .nvidia
            .as_ref()
            .into_iter()
            .flat_map(|library| &library.adapters);
        let amd = self
            .amd
            .as_ref()
            .into_iter()
            .flat_map(|library| &library.adapters);
        let mut available = nv.chain(amd);
        let selected = match selection {
            Some(id) => available.find(|(key, _, _)| key == id),
            None => available.next().filter(|_| available.next().is_none()),
        };
        let Some((id, _, handle)) = selected else {
            return GpuMetrics::default();
        };
        if id.starts_with("nv:") {
            self.nvidia.as_ref().unwrap().read(*handle)
        } else {
            self.amd.as_ref().unwrap().read(*handle)
        }
    }
}

type Handle = *mut c_void;
type Shutdown = unsafe extern "system" fn() -> i32;
type NvString = unsafe extern "system" fn(Handle, *mut c_char, u32) -> i32;
type NvUsage = unsafe extern "system" fn(Handle, *mut Utilization) -> i32;
type NvTemperature = unsafe extern "system" fn(Handle, u32, *mut u32) -> i32;
#[repr(C)]
struct Utilization {
    gpu: u32,
    _memory: u32,
}

struct Nvml {
    _library: Library,
    shutdown: Shutdown,
    usage: Option<NvUsage>,
    temperature: Option<NvTemperature>,
    adapters: Vec<(String, String, Handle)>,
}

impl Nvml {
    fn open() -> Option<Self> {
        let library = Library::system("nvml.dll").or_else(|| {
            let program_files = std::env::var_os("ProgramFiles")?;
            Library::absolute(
                &std::path::PathBuf::from(program_files).join(r"NVIDIA Corporation\NVSMI\nvml.dll"),
            )
        })?;
        unsafe {
            let init: Shutdown = library.symbol(c"nvmlInit_v2")?;
            let shutdown = library.symbol(c"nvmlShutdown")?;
            let count: unsafe extern "system" fn(*mut u32) -> i32 =
                library.symbol(c"nvmlDeviceGetCount_v2")?;
            let handle: unsafe extern "system" fn(u32, *mut Handle) -> i32 =
                library.symbol(c"nvmlDeviceGetHandleByIndex_v2")?;
            let name: NvString = library.symbol(c"nvmlDeviceGetName")?;
            let uuid: Option<NvString> = library.symbol(c"nvmlDeviceGetUUID");
            let usage = library.symbol(c"nvmlDeviceGetUtilizationRates");
            let temperature = library.symbol(c"nvmlDeviceGetTemperature");
            if init() != 0 {
                return None;
            }
            let mut nvml = Self {
                _library: library,
                shutdown,
                usage,
                temperature,
                adapters: Vec::new(),
            };
            let mut total = 0;
            if count(&mut total) == 0 {
                for index in 0..total.min(64) {
                    let mut device = null_mut();
                    if handle(index, &mut device) != 0 || device.is_null() {
                        continue;
                    }
                    let name = nv_string(name, device)
                        .unwrap_or_else(|| format!("NVIDIA GPU {}", index + 1));
                    let key = uuid
                        .and_then(|function| nv_string(function, device))
                        .unwrap_or_else(|| index.to_string());
                    nvml.adapters.push((format!("nv:{key}"), name, device));
                }
            }
            (!nvml.adapters.is_empty()).then_some(nvml)
        }
    }

    fn read(&self, device: Handle) -> GpuMetrics {
        let mut usage = Utilization { gpu: 0, _memory: 0 };
        let mut temperature = 0;
        GpuMetrics {
            usage: self.usage.and_then(|function| {
                (unsafe { function(device, &mut usage) } == 0 && usage.gpu <= 100)
                    .then_some(usage.gpu)
            }),
            temperature: self.temperature.and_then(|function| {
                (unsafe { function(device, 0, &mut temperature) } == 0 && temperature <= 200)
                    .then_some(temperature)
            }),
        }
    }
}

fn nv_string(function: NvString, device: Handle) -> Option<String> {
    let mut buffer = [0_u8; 128];
    if unsafe { function(device, buffer.as_mut_ptr().cast(), buffer.len() as u32) } != 0 {
        return None;
    }
    Some(
        CStr::from_bytes_until_nul(&buffer)
            .ok()?
            .to_string_lossy()
            .into_owned(),
    )
}

impl Drop for Nvml {
    fn drop(&mut self) {
        unsafe { (self.shutdown)() };
    }
}

// AMD ADLX C interface slots follow the SDK headers (System, GPUMetrics,
// PerformanceMonitoring). IADLXSystem does not inherit IADLXInterface.
const SYSTEM_GPUS: usize = 1;
const SYSTEM_MONITORING: usize = 9;
const LIST_SIZE: usize = 3;
const GPU_LIST_AT: usize = 11;
const GPU_NAME: usize = 7;
const GPU_UNIQUE_ID: usize = 18;
const CURRENT_GPU_METRICS: usize = 18;
const GPU_USAGE: usize = 4;
const GPU_TEMPERATURE: usize = 7;

struct Adlx {
    _library: Library,
    shutdown: Shutdown,
    monitoring: Handle,
    adapters: Vec<(String, String, Handle)>,
}

impl Adlx {
    fn open() -> Option<Self> {
        let library = Library::system("amdadlx64.dll")?;
        unsafe {
            let version: unsafe extern "system" fn(*mut u64) -> i32 =
                library.symbol(c"ADLXQueryFullVersion")?;
            let init: unsafe extern "system" fn(u64, *mut Handle) -> i32 =
                library.symbol(c"ADLXInitialize")?;
            let shutdown = library.symbol(c"ADLXTerminate")?;
            let mut api_version = 0;
            let mut system = null_mut();
            if version(&mut api_version) != 0 || init(api_version, &mut system) != 0 {
                return None;
            }
            let mut adlx = Self {
                _library: library,
                shutdown,
                monitoring: null_mut(),
                adapters: Vec::new(),
            };
            if system.is_null() {
                return None;
            }
            adlx.monitoring = adlx_out(system, SYSTEM_MONITORING)?;
            let list = adlx_out(system, SYSTEM_GPUS)?;
            let count: unsafe extern "system" fn(Handle) -> u32 = method(list, LIST_SIZE);
            let at: unsafe extern "system" fn(Handle, u32, *mut Handle) -> i32 =
                method(list, GPU_LIST_AT);
            for index in 0..count(list).min(64) {
                let mut handle = null_mut();
                if at(list, index, &mut handle) != 0 || handle.is_null() {
                    continue;
                }
                let name = adlx_name(handle).unwrap_or_else(|| format!("AMD GPU {}", index + 1));
                let get_id: unsafe extern "system" fn(Handle, *mut i32) -> i32 =
                    method(handle, GPU_UNIQUE_ID);
                let mut hardware_id = 0;
                let key = if get_id(handle, &mut hardware_id) == 0 {
                    format!("amd:{name}:{hardware_id}")
                } else {
                    format!("amd:{name}:index:{index}")
                };
                adlx.adapters.push((key, name, handle));
            }
            release(list);
            (!adlx.adapters.is_empty()).then_some(adlx)
        }
    }

    fn read(&self, device: Handle) -> GpuMetrics {
        unsafe {
            let current: unsafe extern "system" fn(Handle, Handle, *mut Handle) -> i32 =
                method(self.monitoring, CURRENT_GPU_METRICS);
            let mut sample = null_mut();
            if current(self.monitoring, device, &mut sample) != 0 || sample.is_null() {
                return GpuMetrics::default();
            }
            let metrics = GpuMetrics {
                usage: adlx_value(sample, GPU_USAGE, 100.0),
                temperature: adlx_value(sample, GPU_TEMPERATURE, 200.0),
            };
            release(sample);
            metrics
        }
    }
}

impl Drop for Adlx {
    fn drop(&mut self) {
        unsafe {
            for (_, _, adapter) in &self.adapters {
                release(*adapter);
            }
            if !self.monitoring.is_null() {
                release(self.monitoring);
            }
            (self.shutdown)();
        }
    }
}

unsafe fn method<T: Copy>(object: Handle, index: usize) -> T {
    let table = unsafe { *object.cast::<*const Handle>() };
    assert_eq!(size_of::<T>(), size_of::<Handle>());
    unsafe { std::mem::transmute_copy(&*table.add(index)) }
}

unsafe fn adlx_out(object: Handle, index: usize) -> Option<Handle> {
    let function: unsafe extern "system" fn(Handle, *mut Handle) -> i32 =
        unsafe { method(object, index) };
    let mut output = null_mut();
    (unsafe { function(object, &mut output) } == 0 && !output.is_null()).then_some(output)
}

unsafe fn adlx_name(object: Handle) -> Option<String> {
    let function: unsafe extern "system" fn(Handle, *mut *const c_char) -> i32 =
        unsafe { method(object, GPU_NAME) };
    let mut output = std::ptr::null();
    if unsafe { function(object, &mut output) } != 0 || output.is_null() {
        return None;
    }
    Some(
        unsafe { CStr::from_ptr(output) }
            .to_string_lossy()
            .into_owned(),
    )
}

unsafe fn release(object: Handle) {
    let function: unsafe extern "system" fn(Handle) -> i64 = unsafe { method(object, 1) };
    unsafe { function(object) };
}

unsafe fn adlx_value(object: Handle, index: usize, maximum: f64) -> Option<u32> {
    let function: unsafe extern "system" fn(Handle, *mut f64) -> i32 =
        unsafe { method(object, index) };
    let mut reading = 0.0;
    (unsafe { function(object, &mut reading) } == 0 && (0.0..=maximum).contains(&reading))
        .then(|| reading.round() as u32)
}
