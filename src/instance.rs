//! The first process owns an auto-reset event. A launch during startup also
//! works because Windows keeps the signal until the UI begins listening.
use super::{Bus, Msg};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::{
    Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
    },
    core::w,
};

pub struct Instance(OwnedHandle);

impl Instance {
    pub fn acquire() -> windows::core::Result<Option<Self>> {
        let name = w!("Local\\ZvukPolaris.Restore");
        // SAFETY: CreateEvent returns a new owned handle even for an existing event.
        unsafe {
            let event = CreateEventW(None, false, false, name)?;
            let existing = GetLastError() == ERROR_ALREADY_EXISTS;
            let owner = OwnedHandle::from_raw_handle(event.0);
            if existing {
                SetEvent(event)?;
                Ok(None)
            } else {
                Ok(Some(Self(owner)))
            }
        }
    }

    pub fn listen(self, bus: Bus) {
        // This thread sleeps in the kernel for the lifetime of the UI process.
        std::thread::spawn(move || {
            let event = HANDLE(self.0.as_raw_handle());
            // SAFETY: self owns the handle for the entire wait loop.
            while unsafe { WaitForSingleObject(event, INFINITE) } == WAIT_OBJECT_0 {
                bus.send(Msg::Restore);
            }
        });
    }
}
