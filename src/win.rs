use std::{io, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE, HWND},
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
    UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
};

pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

pub fn path_wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

pub fn show_error(error: &str) {
    unsafe {
        MessageBoxW(
            null_mut::<core::ffi::c_void>() as HWND,
            wide(error).as_ptr(),
            wide("StatBar").as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}

pub struct Library(HMODULE);

impl Library {
    pub fn system(name: &str) -> Option<Self> {
        let handle = unsafe {
            LoadLibraryExW(
                wide(name).as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        (!handle.is_null()).then_some(Self(handle))
    }

    pub fn absolute(path: &Path) -> Option<Self> {
        if !path.is_absolute() {
            return None;
        }
        let handle = unsafe {
            LoadLibraryExW(
                path_wide(path).as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        (!handle.is_null()).then_some(Self(handle))
    }

    // T must be the actual ABI signature of the exported function, and the
    // returned function may only be called while this library is loaded.
    pub unsafe fn symbol<T: Copy>(&self, name: &std::ffi::CStr) -> Option<T> {
        let symbol = unsafe { GetProcAddress(self.0, name.as_ptr().cast()) }?;
        assert_eq!(size_of::<T>(), size_of_val(&symbol));
        Some(unsafe { std::mem::transmute_copy(&symbol) })
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0) };
    }
}

pub struct ComApartment;

impl ComApartment {
    pub fn start() -> windows::core::Result<Self> {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

pub fn last_error() -> io::Error {
    io::Error::last_os_error()
}
