// SPDX-License-Identifier: GPL-3.0-only
pub type Ptr = *mut c_void;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn string(a: &[u16]) -> String {
    String::from_utf16_lossy(&a[..a.iter().position(|x| *x == 0).unwrap_or(a.len())])
}
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: Ptr, flags: u32) -> Ptr;
    fn FreeLibrary(lib: Ptr) -> i32;
    fn GetProcAddress(lib: Ptr, name: *const u8) -> Ptr;
}
#[link(name = "advapi32")]
extern "system" {
    fn RegGetValueW(
        h: isize,
        sub: *const u16,
        name: *const u16,
        flags: u32,
        ty: *mut u32,
        out: Ptr,
        n: *mut u32,
    ) -> i32;
}
pub struct Lib(Ptr);
impl Lib {
    pub fn open(name: &str) -> Option<Self> {
        unsafe {
            let h = LoadLibraryExW(wide(name).as_ptr(), null_mut(), 0x800);
            (!h.is_null()).then(|| Self(h))
        }
    }
    // Aufrufer verwenden ausschließlich die passende ABI und halten die Bibliothek am Leben.
    pub unsafe fn sym(&self, n: &'static str) -> Option<Ptr> {
        let p = GetProcAddress(self.0, format!("{n}\0").as_ptr());
        (!p.is_null()).then_some(p)
    }
}
impl Drop for Lib {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
pub fn driver_path() -> String {
    let mut b = [0u16; 1024];
    let mut len = 2048;
    if unsafe {
        RegGetValueW(
            -2147483646,
            wide(r"SYSTEM\CurrentControlSet\Services\PawnIO").as_ptr(),
            wide("ImagePath").as_ptr(),
            2 | 4,
            null_mut(),
            b.as_mut_ptr().cast(),
            &mut len,
        )
    } == 0
    {
        string(&b)
    } else {
        String::new()
    }
}
pub fn pawnio_registered() -> bool {
    registry(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
        "DisplayName",
    )
    .eq_ignore_ascii_case("PawnIO")
        || !driver_path().trim().is_empty()
}
fn registry(path: &str, name: &str) -> String {
    unsafe {
        let mut b = [0u16; 256];
        let mut len = 512;
        if RegGetValueW(
            -2147483646,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            2,
            null_mut(),
            b.as_mut_ptr().cast(),
            &mut len,
        ) == 0
        {
            let s = string(&b).trim().to_owned();
            if !matches!(
                s.as_str(),
                "Default string" | "To be filled by O.E.M." | "System Product Name"
            ) {
                return s;
            }
        }
        String::new()
    }
}
