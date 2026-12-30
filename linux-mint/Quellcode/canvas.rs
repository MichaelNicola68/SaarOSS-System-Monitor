// SPDX-License-Identifier: GPL-3.0-only
//! Cairo-Bildpuffer der GTK-Ausgabe. Alle Koordinaten in logischen Pixeln.
use crate::hardware::Ptr;
use std::ffi::CString;
type F = f32;
pub struct Point(pub F, pub F);
const PI: f64 = std::f64::consts::PI;
extern "C" {
    fn cairo_image_surface_create(fmt: i32, w: i32, h: i32) -> Ptr;
    fn cairo_surface_status(s: Ptr) -> i32;
    fn cairo_image_surface_get_data(s: Ptr) -> *mut u8;
    fn cairo_surface_flush(s: Ptr);
    fn cairo_surface_mark_dirty(s: Ptr);
    fn cairo_surface_destroy(s: Ptr);
    fn cairo_create(s: Ptr) -> Ptr;
    fn cairo_destroy(c: Ptr);
    fn cairo_set_source_rgb(c: Ptr, r: f64, g: f64, b: f64);
    fn cairo_set_source_rgba(c: Ptr, r: f64, g: f64, b: f64, a: f64);
    fn cairo_set_source_surface(c: Ptr, s: Ptr, x: f64, y: f64);
    fn cairo_paint(c: Ptr);
    fn cairo_save(c: Ptr);
    fn cairo_restore(c: Ptr);
    fn cairo_move_to(c: Ptr, x: f64, y: f64);
    fn cairo_line_to(c: Ptr, x: f64, y: f64);
    fn cairo_set_line_width(c: Ptr, w: f64);
    fn cairo_set_line_cap(c: Ptr, s: i32);
    fn cairo_set_line_join(c: Ptr, s: i32);
    fn cairo_arc(c: Ptr, x: f64, y: f64, r: f64, a: f64, b: f64);
    fn cairo_rectangle(c: Ptr, x: f64, y: f64, w: f64, h: f64);
    fn cairo_close_path(c: Ptr);
    fn cairo_new_path(c: Ptr);
    fn cairo_stroke(c: Ptr);
    fn cairo_fill(c: Ptr);
    fn cairo_clip(c: Ptr);
    fn cairo_select_font_face(c: Ptr, name: *const u8, slant: i32, weight: i32);
    fn cairo_set_font_size(c: Ptr, size: f64);
    fn cairo_text_extents(c: Ptr, s: *const u8, info: *mut f64);
    fn cairo_show_text(c: Ptr, s: *const u8);
    #[cfg(test)]
    fn cairo_surface_write_to_png(s: Ptr, name: *const u8) -> i32;
}
pub fn mix(a: u32, b: u32, k: f32) -> u32 {
    let mut c = 0;
    for i in [0, 8, 16] {
        let x = ((a >> i) & 255) as f32;
        let y = ((b >> i) & 255) as f32;
        c |= (((x - y) * k + y).round() as u32) << i
    }
    c
}
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub z: F,
    pub sy: F,
    s: Ptr,
    g: Ptr,
}
impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            cairo_destroy(self.g);
            cairo_surface_destroy(self.s)
        }
    }
}
impl Canvas {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            if w < 1 || h < 1 || w as i64 * h as i64 > 48000000 {
                return None;
            }
            let s = cairo_image_surface_create(1, w, h);
            if cairo_surface_status(s) != 0 {
                cairo_surface_destroy(s);
                return None;
            }
            let g = cairo_create(s);
            cairo_set_line_cap(g, 1);
            cairo_set_line_join(g, 1);
            Some(Self {
                w,
                h,
                z: 1.,
                sy: 0.,
                s,
                g,
            })
        }
    }
    pub fn show(&self, target: Ptr) {
        unsafe {
            cairo_set_source_surface(target, self.s, 0., 0.);
            cairo_paint(target)
        }
    }
    #[cfg(test)]
    pub fn png(&self, path: &str) {
        unsafe {
            assert_eq!(
                cairo_surface_write_to_png(self.s, CString::new(path).unwrap().as_ptr().cast()),
                0
            )
        }
    }
    pub fn save_base(&self, base: &mut Vec<u32>) {
        unsafe {
            cairo_surface_flush(self.s);
            let n = (self.w * self.h) as usize;
            base.resize(n, 0);
            std::ptr::copy_nonoverlapping(
                cairo_image_surface_get_data(self.s).cast::<u32>(),
                base.as_mut_ptr(),
                n,
            )
        }
    }
    pub fn restore(&mut self, b: &[u32]) {
        unsafe {
            cairo_surface_flush(self.s);
            assert_eq!(b.len(), (self.w * self.h) as usize);
            std::ptr::copy_nonoverlapping(
                b.as_ptr(),
                cairo_image_surface_get_data(self.s).cast(),
                b.len(),
            );
            cairo_surface_mark_dirty(self.s)
        }
    }
    fn col(&self, c: u32) {
        unsafe {
            cairo_set_source_rgb(
                self.g,
                ((c >> 16) & 255) as f64 / 255.,
                ((c >> 8) & 255) as f64 / 255.,
                (c & 255) as f64 / 255.,
            )
        }
    }
    fn l(&self, v: F) -> f64 {
        (v * self.z) as f64
    }
    fn y(&self, y: F) -> f64 {
        self.l(y - self.sy)
    }
    pub fn clear(&mut self, c: u32) {
        self.col(c);
        unsafe { cairo_paint(self.g) }
    }
    pub fn text(&mut self, x: F, y: F, w: F, s: &str, size: F, c: u32, bold: bool, align: usize) {
        unsafe {
            if w <= 0. || y + size < self.sy || self.y(y - size) > self.h as f64 {
                return;
            }
            let g = self.g;
            let sz = self.l(size).max(9.);
            cairo_select_font_face(g, b"Sans\0".as_ptr(), 0, bold as i32);
            cairo_set_font_size(g, sz);
            let mut label = s
                .chars()
                .filter(|v| !v.is_control())
                .take(256)
                .collect::<String>();
            let mut e = [0f64; 6];
            let measure = |s: &str, e: &mut [f64; 6]| {
                let st = CString::new(s).unwrap();
                cairo_text_extents(g, st.as_ptr().cast(), e.as_mut_ptr());
                st
            };
            let width = self.l(w) - 4.;
            let mut text = measure(&label, &mut e);
            if e[4] > width {
                let mut lo = 0;
                let mut hi = label.chars().count();
                while lo < hi {
                    let mid = (lo + hi + 1) / 2;
                    let test = label.chars().take(mid).collect::<String>() + "…";
                    measure(&test, &mut e);
                    if e[4] <= width {
                        lo = mid
                    } else {
                        hi = mid - 1
                    }
                }
                label = label.chars().take(lo).collect::<String>() + "…";
                text = measure(&label, &mut e);
            }
            let at = self.l(x) + 2. + (width - e[4]).max(0.) * align as f64 * 0.5;
            self.col(c);
            cairo_move_to(g, at.round(), (self.y(y) + sz * 0.35).round());
            cairo_show_text(g, text.as_ptr().cast());
            cairo_new_path(g);
        }
    }
    pub fn left(&mut self, x: F, y: F, w: F, s: &str, size: F, c: u32, bold: bool) {
        self.text(x, y, w, s, size, c, bold, 0)
    }
    pub fn center(&mut self, x: F, y: F, w: F, s: &str, size: F, c: u32, bold: bool) {
        self.text(x, y, w, s, size, c, bold, 1)
    }
    pub fn right(&mut self, x: F, y: F, w: F, s: &str, size: F, c: u32, bold: bool) {
        self.text(x, y, w, s, size, c, bold, 2)
    }
    pub fn rect(&mut self, x: F, y: F, w: F, h: F, r: F, c: u32) {
        unsafe {
            let g = self.g;
            let (x, y, w, h, r) = (
                self.l(x),
                self.y(y),
                self.l(w),
                self.l(h),
                self.l(r.min(w / 2.).min(h / 2.)),
            );
            self.col(c);
            cairo_new_path(g);
            if r < 0.5 {
                cairo_rectangle(g, x, y, w, h)
            } else {
                for (a, b, theta) in [
                    (x + r, y + r, PI),
                    (x + w - r, y + r, 1.5 * PI),
                    (x + w - r, y + h - r, 0.),
                    (x + r, y + h - r, PI / 2.),
                ] {
                    cairo_arc(g, a, b, r, theta, theta + PI / 2.)
                }
                cairo_close_path(g)
            }
            cairo_fill(g)
        }
    }
    pub fn dot(&mut self, x: F, y: F, r: F, c: u32) {
        unsafe {
            self.col(c);
            cairo_arc(self.g, self.l(x), self.y(y), self.l(r), 0., PI * 2.);
            cairo_fill(self.g)
        }
    }
    pub fn arc(&mut self, x: F, y: F, r: F, start: F, span: F, w: F, c: u32) {
        unsafe {
            self.col(c);
            cairo_set_line_width(self.g, self.l(w));
            cairo_arc(
                self.g,
                self.l(x),
                self.y(y),
                self.l(r),
                (start as f64).to_radians(),
                ((start + span) as f64).to_radians(),
            );
            cairo_stroke(self.g)
        }
    }
    pub fn line(&mut self, x: F, y: F, r: F, d: F, w: F, c: u32) {
        self.path(&[Point(x, y), Point(r, d)], w, c, None)
    }
    pub fn path(&mut self, pts: &[Point], width: F, c: u32, area: Option<(F, F)>) {
        unsafe {
            if pts.len() < 2 {
                return;
            }
            let g = self.g;
            let draw = || {
                cairo_move_to(g, self.l(pts[0].0), self.y(pts[0].1));
                for p in &pts[1..] {
                    cairo_line_to(g, self.l(p.0), self.y(p.1))
                }
            };
            if let Some((_, b)) = area {
                cairo_set_source_rgba(
                    g,
                    (c >> 16) as f64 / 255.,
                    ((c >> 8) & 255) as f64 / 255.,
                    (c & 255) as f64 / 255.,
                    0.14,
                );
                draw();
                cairo_line_to(g, self.l(pts.last().unwrap().0), self.y(b));
                cairo_line_to(g, self.l(pts[0].0), self.y(b));
                cairo_close_path(g);
                cairo_fill(g)
            }
            self.col(c);
            cairo_set_line_width(g, self.l(width));
            draw();
            cairo_stroke(g)
        }
    }
    pub fn clip(&self, x: F, y: F, w: F, h: F) {
        unsafe {
            cairo_save(self.g);
            cairo_rectangle(self.g, self.l(x), self.y(y), self.l(w), self.l(h));
            cairo_clip(self.g)
        }
    }
    pub fn unclip(&self) {
        unsafe { cairo_restore(self.g) }
    }
}
