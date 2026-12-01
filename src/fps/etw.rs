use super::FrameWindow;
use std::{
    io,
    mem::{offset_of, size_of},
    ptr::null,
    slice,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};
use windows_sys::{
    Win32::System::{
        Diagnostics::Etw::{
            CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, ENABLE_TRACE_PARAMETERS,
            ENABLE_TRACE_PARAMETERS_VERSION_2, EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            EVENT_FILTER_DESCRIPTOR, EVENT_FILTER_TYPE_EVENT_ID, EVENT_HEADER_FLAG_32_BIT_HEADER,
            EVENT_RECORD, EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_LOGFILEW_0,
            EVENT_TRACE_LOGFILEW_1, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE,
            EnableTraceEx2, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD,
            PROCESS_TRACE_MODE_RAW_TIMESTAMP, PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE,
            ProcessTrace, StartTraceW, WNODE_FLAG_TRACED_GUID,
        },
        Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
    },
    core::GUID,
};

const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
const DXGI_IDS: [u16; 4] = [42, 43, 55, 56];
const D3D9_IDS: [u16; 2] = [1, 2];

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Api {
    Dxgi,
    D3d9,
}

#[repr(C)]
struct Properties {
    trace: EVENT_TRACE_PROPERTIES,
    name: [u16; 128],
}

impl Properties {
    fn new() -> Self {
        let mut trace = EVENT_TRACE_PROPERTIES::default();
        trace.Wnode.BufferSize = size_of::<Self>() as u32;
        trace.Wnode.ClientContext = 1; // QueryPerformanceCounter timestamps.
        trace.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        trace.BufferSize = 32;
        trace.FlushTimer = 1;
        trace.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        trace.LoggerNameOffset = offset_of!(Self, name) as u32;
        Self {
            trace,
            name: [0; 128],
        }
    }
}

pub(super) struct Trace {
    controller: CONTROLTRACE_HANDLE,
    consumer: Option<PROCESSTRACE_HANDLE>,
    worker: Option<JoinHandle<()>>,
    pub(super) frequency: i64,
}

impl Trace {
    pub(super) fn start(frames: Arc<Mutex<FrameWindow>>) -> io::Result<Self> {
        let mut frequency = 0;
        if unsafe { QueryPerformanceFrequency(&mut frequency) } == 0 || frequency <= 0 {
            return Err(io::Error::other("Windows performance clock is unavailable"));
        }
        let mut name: Vec<u16> = format!("StatBar-FPS-{}", std::process::id())
            .encode_utf16()
            .chain([0])
            .collect();
        let mut properties = Properties::new();
        let mut controller = CONTROLTRACE_HANDLE::default();
        check(unsafe { StartTraceW(&mut controller, name.as_ptr(), &mut properties.trace) })?;
        let mut trace = Self {
            controller,
            consumer: None,
            worker: None,
            frequency,
        };

        let mut log = EVENT_TRACE_LOGFILEW {
            LoggerName: name.as_mut_ptr(),
            Anonymous1: EVENT_TRACE_LOGFILEW_0 {
                ProcessTraceMode: PROCESS_TRACE_MODE_REAL_TIME
                    | PROCESS_TRACE_MODE_EVENT_RECORD
                    | PROCESS_TRACE_MODE_RAW_TIMESTAMP,
            },
            Anonymous2: EVENT_TRACE_LOGFILEW_1 {
                EventRecordCallback: Some(on_event),
            },
            Context: Arc::as_ptr(&frames).cast_mut().cast(),
            ..Default::default()
        };
        let consumer = unsafe { OpenTraceW(&mut log) };
        if consumer.Value == u64::MAX {
            return Err(io::Error::last_os_error());
        }
        trace.consumer = Some(consumer);
        enable(controller, &DXGI, DXGI_IDS)?;
        enable(controller, &D3D9, D3D9_IDS)?;
        trace.worker = Some(thread::Builder::new().name("statbar-etw".into()).spawn(
            move || {
                // Keep the callback context alive until ProcessTrace has returned.
                unsafe { ProcessTrace(&consumer, 1, null(), null()) };
                drop(frames);
            },
        )?);
        Ok(trace)
    }

    pub(super) fn has_finished(&self) -> bool {
        self.worker.as_ref().is_some_and(JoinHandle::is_finished)
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        let mut properties = Properties::new();
        unsafe {
            ControlTraceW(
                self.controller,
                null(),
                &mut properties.trace,
                EVENT_TRACE_CONTROL_STOP,
            )
        };
        if let Some(consumer) = self.consumer {
            unsafe { CloseTrace(consumer) };
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[repr(C)]
struct Events<const N: usize> {
    include: u8,
    reserved: u8,
    count: u16,
    ids: [u16; N],
}

fn enable<const N: usize>(
    session: CONTROLTRACE_HANDLE,
    provider: &GUID,
    ids: [u16; N],
) -> io::Result<()> {
    let events = Events {
        include: 1,
        reserved: 0,
        count: N as u16,
        ids,
    };
    let mut filter = EVENT_FILTER_DESCRIPTOR {
        Ptr: std::ptr::from_ref(&events) as u64,
        Size: size_of::<Events<N>>() as u32,
        Type: EVENT_FILTER_TYPE_EVENT_ID,
    };
    let parameters = ENABLE_TRACE_PARAMETERS {
        Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
        EnableFilterDesc: &mut filter,
        FilterDescCount: 1,
        ..Default::default()
    };
    check(unsafe {
        EnableTraceEx2(
            session,
            provider,
            EVENT_CONTROL_CODE_ENABLE_PROVIDER,
            5,
            2,
            2,
            0,
            &parameters,
        )
    })
}

fn check(status: u32) -> io::Result<()> {
    if status == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

pub(super) fn counter() -> i64 {
    let mut ticks = 0;
    unsafe { QueryPerformanceCounter(&mut ticks) };
    ticks
}

unsafe extern "system" fn on_event(event: *mut EVENT_RECORD) {
    // ETW owns the record and its payload for this callback only.
    let Some(event) = (unsafe { event.as_ref() }) else {
        return;
    };
    let header = &event.EventHeader;
    if header.EventDescriptor.Version != 0 || event.UserData.is_null() || header.ProcessId == 0 {
        return;
    }
    let id = header.EventDescriptor.Id;
    let provider = &header.ProviderId;
    let equal = |guid: &GUID| {
        provider.data1 == guid.data1
            && provider.data2 == guid.data2
            && provider.data3 == guid.data3
            && provider.data4 == guid.data4
    };
    let api = if equal(&DXGI) && DXGI_IDS.contains(&id) {
        Api::Dxgi
    } else if equal(&D3D9) && D3D9_IDS.contains(&id) {
        Api::D3d9
    } else {
        return;
    };
    let state = event.UserContext.cast::<Mutex<FrameWindow>>();
    let Some(state) = (unsafe { state.as_ref() }) else {
        return;
    };
    let Ok(mut frames) = state.lock() else { return };
    if header.ProcessId != frames.pid {
        return;
    }

    let data =
        unsafe { slice::from_raw_parts(event.UserData.cast::<u8>(), event.UserDataLength.into()) };
    let narrow = u32::from(header.Flags) & EVENT_HEADER_FLAG_32_BIT_HEADER != 0;
    let is_start = matches!((api, id), (Api::Dxgi, 42 | 55) | (Api::D3d9, 1));
    let key = (api, if is_start { id } else { id - 1 }, header.ThreadId);
    if is_start {
        frames.pending.remove(&key);
        if frames.pending.len() < 256
            && let Some(chain) = present_chain(data, narrow, api)
        {
            frames.pending.insert(key, (chain, header.TimeStamp));
        }
    } else if let Some((chain, stamp)) = frames.pending.remove(&key)
        && stamp <= header.TimeStamp
        && read_u32(data, 0) == Some(0)
    {
        frames.present(api, chain, stamp);
    }
}

fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..offset + 4)?.try_into().ok()?,
    ))
}

fn present_chain(data: &[u8], narrow: bool, api: Api) -> Option<u64> {
    // Version 0 payloads begin with the swap-chain pointer, followed by flags.
    let (chain, flags_offset) = if narrow {
        (u64::from(read_u32(data, 0)?), 4)
    } else {
        (u64::from_le_bytes(data.get(..8)?.try_into().ok()?), 8)
    };
    let flags = read_u32(data, flags_offset)?;
    let skip = match api {
        Api::Dxgi => 0x1, // DXGI_PRESENT_TEST
        Api::D3d9 => 0x4, // D3DPRESENT_DONOTFLIP
    };
    (chain != 0 && flags & skip == 0).then_some(chain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn present_payload_handles_both_pointer_sizes_and_ignores_test_presents() {
        let mut data = [0u8; 12];
        data[0] = 7;
        assert_eq!(present_chain(&data, false, Api::Dxgi), Some(7));
        assert_eq!(present_chain(&data[..8], true, Api::Dxgi), Some(7));
        data[8] = 1;
        assert_eq!(present_chain(&data, false, Api::Dxgi), None);
        data[4] = 4;
        assert_eq!(present_chain(&data[..8], true, Api::D3d9), None);
        assert_eq!(present_chain(&data[..7], true, Api::Dxgi), None);
    }

    #[test]
    fn callback_counts_only_completed_presents_from_the_selected_process() {
        let mut window = FrameWindow::default();
        window.select(7);
        let frames = Mutex::new(window);
        let mut event = EVENT_RECORD {
            UserContext: std::ptr::from_ref(&frames).cast_mut().cast(),
            ..Default::default()
        };
        event.EventHeader.ProviderId = DXGI;
        event.EventHeader.ThreadId = 3;
        let mut record = |pid, id, stamp, data: &mut [u8]| {
            event.EventHeader.ProcessId = pid;
            event.EventHeader.EventDescriptor.Id = id;
            event.EventHeader.TimeStamp = stamp;
            event.UserData = data.as_mut_ptr().cast();
            event.UserDataLength = data.len() as u16;
            unsafe { on_event(&mut event) };
        };
        let mut present = [0u8; 12];
        present[0] = 5;
        for (pid, stamp, result) in [(7, 100, 0u32), (8, 102, 0), (7, 105, 1), (7, 110, 0)] {
            record(pid, 42, stamp, &mut present);
            record(pid, 43, stamp + 1, &mut result.to_le_bytes());
        }
        assert_eq!(frames.lock().unwrap().read(112, 1_000), Some(100));
    }
}
