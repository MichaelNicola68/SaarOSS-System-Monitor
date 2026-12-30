// SPDX-License-Identifier: GPL-3.0-only
// SaarOSS-Sensordienst. Eigener Prozess für den Windows-Dienstmanager.
#![windows_subsystem = "windows"]
mod privilegien;
mod hardware {
    use std::{ffi::c_void, ptr::null_mut};
    include!("system.rs");
}
mod tray {
    use super::hardware::Ptr;
    use std::ptr::null_mut as nil;
    include!("ordner.rs");
}
#[allow(dead_code)]
mod ryzen {
    use crate::hardware::{wide, Lib, Ptr};
    use std::{
        io::Read,
        mem::{size_of, zeroed},
        path::{Path, PathBuf},
        ptr::null_mut as nil,
    };
    type V = Option<f64>;
    #[derive(Default)]
    struct Sensors {
        temp: V,
        power: V,
        temperature_source: String,
        power_source: String,
        source: String,
        status: String,
    }
    include!("pawn.rs");
}
mod kanal;
use hardware::{wide, Ptr};
use std::{
    ptr::null_mut as nil,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
static STOP: AtomicBool = AtomicBool::new(false);
#[repr(C)]
struct Entry {
    name: *mut u16,
    main: Option<unsafe extern "system" fn(u32, *mut *mut u16)>,
}
#[link(name = "advapi32")]
extern "system" {
    fn StartServiceCtrlDispatcherW(table: *const Entry) -> i32;
    fn RegisterServiceCtrlHandlerExW(
        name: *const u16,
        handler: unsafe extern "system" fn(u32, u32, Ptr, Ptr) -> u32,
        context: Ptr,
    ) -> Ptr;
    fn SetServiceStatus(handle: Ptr, s: *const u32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn SetDefaultDllDirectories(flags: u32) -> i32;
}
unsafe extern "system" fn control(code: u32, _: u32, _: Ptr, _: Ptr) -> u32 {
    match code {
        1 | 5 => {
            STOP.store(true, Ordering::Release);
            0
        }
        4 => 0,
        _ => 120,
    }
}
fn status(handle: Ptr, state: u32, error: u32) {
    let pending = state == 2 || state == 3;
    let msg = [
        16,
        state,
        if state == 4 { 5 } else { 0 },
        error,
        0,
        pending as u32,
        if pending { 6000 } else { 0 },
    ];
    unsafe {
        SetServiceStatus(handle, msg.as_ptr());
    }
}
#[derive(Default)]
struct Source {
    device: Option<ryzen::Device>,
    values: ryzen::Samples,
    last: Option<Instant>,
    cached: Option<kanal::Values>,
}
impl Source {
    fn sample(&mut self, blob: &[u8], start: Instant) -> Result<kanal::Values, u8> {
        if self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_millis(750))
        {
            return self.cached.ok_or(3);
        }
        self.last = Some(Instant::now());
        self.cached = None;
        if self.device.is_none() {
            self.device = Some(ryzen::Device::from_blob(blob).map_err(|_| 2)?);
        }
        let v = self.values.sample(
            self.device.as_ref().ok_or(2)?,
            start.elapsed().as_secs_f64(),
        );
        if v == (None, None) {
            self.device = None;
            self.values = Default::default();
            return Err(3);
        }
        self.cached = Some(v);
        Ok(v)
    }
    fn expire(&mut self) {
        if self
            .last
            .is_some_and(|t| t.elapsed() >= Duration::from_secs(8))
        {
            *self = Self::default();
        }
    }
}
unsafe extern "system" fn service_main(_: u32, _: *mut *mut u16) {
    let handle = RegisterServiceCtrlHandlerExW(wide(kanal::NAME).as_ptr(), control, nil());
    if handle.is_null() {
        return;
    }
    status(handle, 2, 0);
    if !privilegien::reduzieren() {
        status(handle, 1, 5);
        return;
    }
    let Some(server) = kanal::Server::start(kanal::PIPE) else {
        status(handle, 1, 5);
        return;
    };
    status(handle, 4, 0);
    let start = Instant::now();
    let mut source = Source::default();
    while !STOP.load(Ordering::Acquire) {
        source.expire();
        let used = server.step(|blob| source.sample(blob, start));
        thread::sleep(Duration::from_millis(if used { 20 } else { 125 }));
    }
    status(handle, 3, 0);
    drop(source);
    drop(server);
    status(handle, 1, 0);
}
fn main() {
    let mut name = wide(kanal::NAME);
    let table = [
        Entry {
            name: name.as_mut_ptr(),
            main: Some(service_main),
        },
        Entry {
            name: nil(),
            main: None,
        },
    ];
    unsafe {
        if SetDefaultDllDirectories(0x800) == 0 || StartServiceCtrlDispatcherW(table.as_ptr()) == 0
        {
            std::process::exit(1)
        }
    }
}
