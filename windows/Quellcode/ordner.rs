// SPDX-License-Identifier: GPL-3.0-only
#[link(name = "shell32")]
extern "system" {
    fn SHGetFolderPathW(hwnd: Ptr, csidl: i32, token: Ptr, flags: u32, path: *mut u16) -> i32;
}
pub fn folder(id: i32) -> Option<std::path::PathBuf> {
    let mut b = [0u16; 260];
    let ok = unsafe { SHGetFolderPathW(nil(), id, nil(), 0, b.as_mut_ptr()) };
    if ok != 0 {
        return None;
    }
    String::from_utf16(&b[..b.iter().position(|v| *v == 0)?])
        .ok()
        .map(Into::into)
}
