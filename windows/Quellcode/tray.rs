// SPDX-License-Identifier: GPL-3.0-only
use super::*;
#[repr(C)]
struct Icon {
    size: u32,
    window: Ptr,
    id: u32,
    flags: u32,
    msg: u32,
    icon: Ptr,
    tip: [u16; 128],
    state: u32,
    mask: u32,
    info: [u16; 256],
    version: u32,
    title: [u16; 64],
    kind: u32,
    guid: [u32; 4],
    balloon: Ptr,
}
#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(action: u32, data: *mut Icon) -> i32;
}
include!("ordner.rs");
pub fn documents() -> Option<std::path::PathBuf> {
    folder(5)
}
fn fill(b: &mut [u16], s: &str) {
    b.fill(0);
    let n = b.len() - 1;
    for (dst, c) in b[..n].iter_mut().zip(s.encode_utf16()) {
        *dst = c
    }
    if (0xd800..=0xdbff).contains(&b[n - 1]) {
        b[n - 1] = 0
    }
}
#[link(name = "user32")]
extern "system" {
    fn CreateIcon(
        instance: Ptr,
        w: i32,
        h: i32,
        planes: u8,
        bpp: u8,
        and: *const u8,
        xor: *const u8,
    ) -> Ptr;
    fn DestroyIcon(h: Ptr) -> i32;
}
// Windows-Bitmap, von unten nach oben. Der Infobereich kopiert das Symbol.
unsafe fn bars(d: &model::Data) -> Ptr {
    let mut pixels = [0xff171829u32; 32 * 32];
    let mask = [0u8; 128];
    for (k, color) in [0xff4ce3c2, 0xffff8297, 0xff75bfff].into_iter().enumerate() {
        let height = d.val(k).map(|p| (p * 0.24).round().clamp(0., 24.) as usize);
        for y in 0..24 {
            for x in 0..6 {
                pixels[(4 + y) * 32 + 4 + k * 9 + x] = match height {
                    Some(n) if y < n => color,
                    Some(_) => 0xff3d4159,
                    None => 0xff272938,
                }
            }
        }
    }
    CreateIcon(
        GetModuleHandleW(nil()),
        32,
        32,
        1,
        32,
        mask.as_ptr(),
        pixels.as_ptr().cast(),
    )
}
#[test]
fn live_icon() {
    unsafe {
        let icon = bars(&model::Data::new());
        assert!(!icon.is_null());
        assert_ne!(DestroyIcon(icon), 0)
    }
}
pub struct Tray {
    data: Icon,
    added: bool,
    until: f64,
    next: f64,
    alerts: journal::Alerts,
}
impl Tray {
    pub unsafe fn new(w: Ptr) -> Self {
        let mut d: Icon = zeroed();
        d.size = size_of::<Icon>() as u32;
        d.id = 1;
        d.window = w;
        d.msg = 0x8001;
        d.icon = LoadIconW(GetModuleHandleW(nil()), 1);
        if d.icon.is_null() {
            d.icon = LoadIconW(nil(), 32512)
        }
        fill(&mut d.title, "SaarOSS · Grenzwert erreicht");
        Self {
            data: d,
            added: false,
            next: 0.,
            until: 0.,
            alerts: Default::default(),
        }
    }
    pub unsafe fn poll(&mut self, v: &View, t: f64) {
        let note = self.alerts.check(t, &v.data, v.opts.notify);
        if note.is_some() {
            self.until = t + 20.
        }
        if !v.opts.tray && (!v.opts.notify || t >= self.until) {
            self.remove();
            return;
        }
        if t < self.next && note.is_none() {
            return;
        }
        self.next = t + 1.;
        let d = &mut self.data;
        let base = d.icon;
        let icon = bars(&v.data);
        if !icon.is_null() {
            d.icon = icon
        }
        d.flags = 7;
        fill(&mut d.tip, &journal::tooltip(&v.data));
        if let Some(msg) = note {
            d.flags |= 16;
            d.kind = 0x82;
            fill(&mut d.info, &msg)
        }
        self.added = Shell_NotifyIconW(self.added as u32, d) != 0;
        if !self.added {
            self.added = Shell_NotifyIconW(0, d) != 0
        }
        d.icon = base;
        if !icon.is_null() {
            DestroyIcon(icon);
        }
    }
    fn remove(&mut self) {
        if self.added {
            unsafe {
                Shell_NotifyIconW(2, &mut self.data);
            }
            self.added = false;
            self.next = 0.
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.remove()
    }
}
#[test]
fn layout() {
    assert_eq!(size_of::<Icon>(), 976);
    let mut b = [0; 3];
    fill(&mut b, "a🖥");
    assert_eq!(b, [97, 0, 0]);
}
