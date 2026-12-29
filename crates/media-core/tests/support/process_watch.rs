//! Watches a process by handle, which stays valid even if Windows reuses the PID.

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

pub struct ProcessWatch(OwnedHandle);

impl ProcessWatch {
    pub fn open(pid: u32) -> Self {
        // SAFETY: no pointers are passed, and a null result is rejected below.
        let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        assert!(!handle.is_null(), "process {pid} can be opened");
        // SAFETY: the handle is valid and nothing else owns it.
        Self(unsafe { OwnedHandle::from_raw_handle(handle) })
    }

    pub fn exits_within(&self, limit: Duration) -> bool {
        let millis = u32::try_from(limit.as_millis()).expect("limit is short");
        // SAFETY: `self` keeps the handle open for the whole call.
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), millis) == WAIT_OBJECT_0 }
    }
}
