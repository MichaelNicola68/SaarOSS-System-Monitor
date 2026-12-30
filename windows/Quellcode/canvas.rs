// SPDX-License-Identifier: GPL-3.0-only
//! GDI+ für antialiasierte Vektorgrafik in einem eigenen, doppelt gepufferten DIB.
use crate::hardware::{wide, Lib, Ptr};
use std::{collections::HashMap, ptr::null_mut as nil};
type F = f32;
type I = i32;
#[repr(C)]
struct Startup {
    version: u32,
    callback: Ptr,
    thread: i32,
    codec: i32,
}
#[repr(C)]
struct Rect(F, F, F, F);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point(pub F, pub F);
macro_rules! api{
 ($($name:ident($($arg:ty),*);)*)=>{
 #[allow(non_snake_case)]
 pub struct Api{_lib:Lib,token:usize,shutdown:unsafe extern "system" fn(usize),$($name:unsafe extern "system" fn($($arg),*)->I,)*}
 impl Api{
  pub fn init()->Option<Self>{unsafe{
   let lib=Lib::open("gdiplus.dll")?;
   let start:unsafe extern "system" fn(*mut usize,*const Startup,Ptr)->I=std::mem::transmute(lib.sym("GdiplusStartup")?);
   let mut api=Self{ $($name:std::mem::transmute(lib.sym(concat!("Gdip",stringify!($name)))?),)*
   shutdown:std::mem::transmute(lib.sym("GdiplusShutdown")?),_lib:lib,token:0};
   if start(&mut api.token,&Startup{version:1,callback:nil(),thread:0,codec:0},nil())!=0{return None}
   Some(api)
  }}
 }
 impl Drop for Api{fn drop(&mut self){if self.token!=0{unsafe{(self.shutdown)(self.token)}}}}
 }
}
api! {
 CreateBitmapFromScan0(I,I,I,I,Ptr,*mut Ptr);GetImageGraphicsContext(Ptr,*mut Ptr);
 DeleteGraphics(Ptr);DisposeImage(Ptr);SetSmoothingMode(Ptr,I);SetTextRenderingHint(Ptr,I);GraphicsClear(Ptr,u32);Flush(Ptr,I);
 CreatePen1(u32,F,I,*mut Ptr);DeletePen(Ptr);SetPenLineCap197819(Ptr,I,I,I);SetPenLineJoin(Ptr,I);
 CreateSolidFill(u32,*mut Ptr);DeleteBrush(Ptr);CreateLineBrush(*const Point,*const Point,u32,u32,I,*mut Ptr);
 DrawArc(Ptr,Ptr,F,F,F,F,F,F);DrawLines(Ptr,Ptr,*const Point,I);FillPolygon(Ptr,Ptr,*const Point,I,I);FillEllipse(Ptr,Ptr,F,F,F,F);
 FillRectangle(Ptr,Ptr,F,F,F,F);
 CreatePath(I,*mut Ptr);AddPathArc(Ptr,F,F,F,F,F,F);ClosePathFigure(Ptr);FillPath(Ptr,Ptr,Ptr);DeletePath(Ptr);
 CreateFontFamilyFromName(*const u16,Ptr,*mut Ptr);DeleteFontFamily(Ptr);CreateFont(Ptr,F,I,I,*mut Ptr);DeleteFont(Ptr);
 CreateStringFormat(I,u16,*mut Ptr);SetStringFormatAlign(Ptr,I);SetStringFormatLineAlign(Ptr,I);SetStringFormatTrimming(Ptr,I);DeleteStringFormat(Ptr);
 DrawString(Ptr,*const u16,I,Ptr,*const Rect,Ptr,Ptr);
 SetClipRect(Ptr,F,F,F,F,I);ResetClip(Ptr);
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
#[repr(C)]
struct Header {
    size: u32,
    w: i32,
    h: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 6],
}
#[link(name = "gdi32")]
extern "system" {
    fn SetDIBitsToDevice(
        dc: Ptr,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
        sx: i32,
        sy: i32,
        start: u32,
        n: u32,
        data: *const u32,
        bmi: &Header,
        usage: u32,
    ) -> i32;
}
pub struct Canvas<'a> {
    api: &'a Api,
    buf: Vec<u32>,
    pub w: i32,
    pub h: i32,
    bmp: Ptr,
    g: Ptr,
    families: [Ptr; 2],
    formats: [Ptr; 3],
    fonts: HashMap<(i32, bool), Ptr>,
    brushes: HashMap<u32, Ptr>,
    pens: HashMap<(u32, i32), Ptr>,
    pub z: f32,
    pub sy: f32,
}
impl<'a> Canvas<'a> {
    pub fn new(api: &'a Api, w: i32, h: i32) -> Option<Self> {
        unsafe {
            if !(1..=20000).contains(&w)
                || !(1..=10000).contains(&h)
                || w as i64 * h as i64 > 48000000
            {
                return None;
            }
            let mut c = Self {
                api,
                w,
                h,
                buf: vec![0; (w * h) as usize],
                bmp: nil(),
                g: nil(),
                families: [nil(); 2],
                formats: [nil(); 3],
                fonts: HashMap::new(),
                brushes: HashMap::new(),
                pens: HashMap::new(),
                z: 1.,
                sy: 0.,
            };
            if (api.CreateBitmapFromScan0)(
                w,
                h,
                4 * w,
                0x26200a,
                c.buf.as_mut_ptr().cast(),
                &mut c.bmp,
            ) != 0
                || (api.GetImageGraphicsContext)(c.bmp, &mut c.g) != 0
            {
                return None;
            }
            (api.SetSmoothingMode)(c.g, 4);
            (api.SetTextRenderingHint)(c.g, 3);
            for (i, font) in ["Segoe UI", "Segoe UI Semibold"].into_iter().enumerate() {
                if (api.CreateFontFamilyFromName)(wide(font).as_ptr(), nil(), &mut c.families[i])
                    != 0
                    && (api.CreateFontFamilyFromName)(
                        wide("Arial").as_ptr(),
                        nil(),
                        &mut c.families[i],
                    ) != 0
                {
                    return None;
                }
            }
            for (i, f) in c.formats.iter_mut().enumerate() {
                if (api.CreateStringFormat)(0x1000, 0, f) != 0 {
                    return None;
                }
                (api.SetStringFormatLineAlign)(*f, 1);
                (api.SetStringFormatAlign)(*f, i as i32);
                (api.SetStringFormatTrimming)(*f, 3);
            }
            Some(c)
        }
    }
    pub fn flush(&self) {
        unsafe {
            (self.api.Flush)(self.g, 1);
        }
    }
    pub fn save_base(&self, base: &mut Vec<u32>) {
        self.flush();
        base.clone_from(&self.buf)
    }
    pub fn restore(&mut self, base: &[u32]) {
        self.flush();
        self.buf.copy_from_slice(base)
    }
    pub fn show(&self, dc: Ptr) {
        self.flush();
        unsafe {
            SetDIBitsToDevice(
                dc,
                0,
                0,
                self.w as u32,
                self.h as u32,
                0,
                0,
                0,
                self.h as u32,
                self.buf.as_ptr(),
                &Header {
                    size: 40,
                    w: self.w,
                    h: -self.h,
                    planes: 1,
                    bits: 32,
                    rest: [0; 6],
                },
                0,
            );
        }
    }
    #[cfg(test)]
    pub fn bmp(&self, f: &str) {
        use std::io::Write;
        self.flush();
        let mut file = std::fs::File::create(f).unwrap();
        let bytes = unsafe {
            std::slice::from_raw_parts(self.buf.as_ptr().cast::<u8>(), self.buf.len() * 4)
        };
        file.write_all(b"BM").unwrap();
        for v in [
            bytes.len() as i32 + 54,
            0,
            54,
            40,
            self.w,
            -self.h,
            0x200001,
            0,
            0,
            0,
            0,
            0,
            0,
        ] {
            file.write_all(&v.to_le_bytes()).unwrap()
        }
        file.write_all(bytes).unwrap();
    }
    pub fn clear(&mut self, c: u32) {
        unsafe {
            (self.api.GraphicsClear)(self.g, 0xff000000 | c);
        }
    }
    fn pen(&mut self, c: u32, width: F) -> Ptr {
        let k = (c, (width * self.z * 100.).round() as i32);
        *self.pens.entry(k).or_insert_with(|| unsafe {
            let mut p = nil();
            (self.api.CreatePen1)(c | 0xff000000, (self.z * width).max(0.85), 2, &mut p);
            (self.api.SetPenLineCap197819)(p, 2, 2, 0);
            (self.api.SetPenLineJoin)(p, 2);
            p
        })
    }
    fn brush(&mut self, c: u32) -> Ptr {
        *self.brushes.entry(c).or_insert_with(|| unsafe {
            let mut p = nil();
            (self.api.CreateSolidFill)(c | 0xff000000, &mut p);
            p
        })
    }
    pub fn text(&mut self, x: F, y: F, w: F, s: &str, size: F, c: u32, bold: bool, align: usize) {
        unsafe {
            if w <= 0. || y + size < self.sy || (y - self.sy - size) * self.z > self.h as f32 {
                return;
            }
            let z = self.z;
            let key = ((size * z * 10.).round() as i32, bold);
            let font = *self.fonts.entry(key).or_insert_with(|| {
                let mut f = nil();
                (self.api.CreateFont)(
                    self.families[bold as usize],
                    (size * z).max(9.5),
                    0,
                    2,
                    &mut f,
                );
                f
            });
            let brush = self.brush(c);
            let buf = wide(s);
            let h = (size * 1.72 * z).max(17.);
            let r = Rect(
                (x * z).round(),
                ((y - self.sy) * z - h / 2.).round(),
                w * z,
                h,
            );
            (self.api.DrawString)(
                self.g,
                buf.as_ptr(),
                (buf.len() - 1) as i32,
                font,
                &r,
                self.formats[align],
                brush,
            );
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
            if w <= 0. || h <= 0. || y + h < self.sy || (y - self.sy) * self.z > self.h as f32 {
                return;
            }
            let z = self.z;
            let (x, y, w, h, r) = (
                x * z,
                (y - self.sy) * z,
                w * z,
                h * z,
                r.min(w / 2.).min(h / 2.) * z,
            );
            let b = self.brush(c);
            if r < 0.6 {
                (self.api.FillRectangle)(self.g, b, x, y, w, h);
                return;
            }
            let mut path = nil();
            (self.api.CreatePath)(0, &mut path);
            let d = 2. * r;
            for (a, e, t) in [
                (x, y, 180.),
                (x + w - d, y, 270.),
                (x + w - d, y + h - d, 0.),
                (x, y + h - d, 90.),
            ] {
                (self.api.AddPathArc)(path, a, e, d, d, t, 90.);
            }
            (self.api.ClosePathFigure)(path);
            (self.api.FillPath)(self.g, b, path);
            (self.api.DeletePath)(path);
        }
    }
    pub fn dot(&mut self, x: F, y: F, r: F, c: u32) {
        let z = self.z;
        let p = self.brush(c);
        unsafe {
            (self.api.FillEllipse)(
                self.g,
                p,
                (x - r) * z,
                (y - r - self.sy) * z,
                2. * r * z,
                2. * r * z,
            );
        }
    }
    pub fn arc(&mut self, x: F, y: F, r: F, start: F, span: F, w: F, c: u32) {
        let z = self.z;
        let p = self.pen(c, w);
        unsafe {
            (self.api.DrawArc)(
                self.g,
                p,
                (x - r) * z,
                (y - r - self.sy) * z,
                2. * r * z,
                2. * r * z,
                start,
                span,
            );
        }
    }
    pub fn line(&mut self, x: F, y: F, r: F, d: F, w: F, c: u32) {
        self.path(&[Point(x, y), Point(r, d)], w, c, None)
    }
    pub fn path(&mut self, points: &[Point], width: F, c: u32, area: Option<(F, F)>) {
        if points.len() < 2 {
            return;
        }
        let z = self.z;
        let mut v = Vec::with_capacity(points.len() + 2);
        v.extend(points.iter().map(|p| Point(p.0 * z, (p.1 - self.sy) * z)));
        let n = v.len();
        let p = self.pen(c, width);
        unsafe {
            if let Some((top, bottom)) = area {
                let y = (bottom - self.sy) * z;
                let mut brush = nil();
                if (self.api.CreateLineBrush)(
                    &Point(0., (top - self.sy) * z),
                    &Point(0., y),
                    c | 0x55000000,
                    c | 0x05000000,
                    0,
                    &mut brush,
                ) == 0
                {
                    v.push(Point(v[n - 1].0, y));
                    v.push(Point(v[0].0, y));
                    (self.api.FillPolygon)(self.g, brush, v.as_ptr(), v.len() as i32, 0);
                    (self.api.DeleteBrush)(brush);
                }
            }
            (self.api.DrawLines)(self.g, p, v.as_ptr(), n as i32);
        }
    }
    pub fn clip(&self, x: F, y: F, w: F, h: F) {
        unsafe {
            (self.api.SetClipRect)(
                self.g,
                x * self.z,
                (y - self.sy) * self.z,
                w * self.z,
                h * self.z,
                0,
            );
        }
    }
    pub fn unclip(&self) {
        unsafe {
            (self.api.ResetClip)(self.g);
        }
    }
}
impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        unsafe {
            let a = self.api;
            for &b in self.brushes.values() {
                (a.DeleteBrush)(b);
            }
            for &p in self.pens.values() {
                (a.DeletePen)(p);
            }
            for &f in self.fonts.values() {
                (a.DeleteFont)(f);
            }
            for &f in &self.families {
                if !f.is_null() {
                    (a.DeleteFontFamily)(f);
                }
            }
            for &f in &self.formats {
                if !f.is_null() {
                    (a.DeleteStringFormat)(f);
                }
            }
            if !self.g.is_null() {
                (a.DeleteGraphics)(self.g);
            }
            if !self.bmp.is_null() {
                (a.DisposeImage)(self.bmp);
            }
        }
    }
}
