// SPDX-License-Identifier: GPL-3.0-only
// Nur den eigenen Dienstprozess einschränken, keine globalen Rechte ändern.
use crate::hardware::{wide, Ptr};
use std::ptr::{null, null_mut};
#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(p: Ptr, access: u32, out: &mut Ptr) -> i32;
    fn GetTokenInformation(token: Ptr, kind: u32, buf: Ptr, len: u32, size: &mut u32) -> i32;
    fn LookupPrivilegeValueW(host: *const u16, name: *const u16, luid: &mut [u32; 2]) -> i32;
    fn AdjustTokenPrivileges(
        token: Ptr,
        disable: i32,
        changes: Ptr,
        len: u32,
        before: Ptr,
        size: *mut u32,
    ) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> Ptr;
    fn CloseHandle(h: Ptr) -> i32;
}
fn auswahl(data: &[u32], keep: [u32; 2]) -> Option<Vec<u32>> {
    let count = *data.first()? as usize;
    if count > 128 || data.len() != 1 + count * 3 {
        return None;
    }
    let mut changes = vec![0];
    for item in data[1..].chunks_exact(3) {
        if item[..2] != keep {
            changes.extend_from_slice(&[item[0], item[1], 4]); // SE_PRIVILEGE_REMOVED
            changes[0] += 1;
        }
    }
    Some(changes)
}
pub fn reduzieren() -> bool {
    unsafe {
        let mut keep = [0; 2];
        let mut token = null_mut();
        if LookupPrivilegeValueW(null(), wide("SeChangeNotifyPrivilege").as_ptr(), &mut keep) == 0
            || OpenProcessToken(GetCurrentProcess(), 0x28, &mut token) == 0
        {
            return false;
        }
        let list = || {
            let mut data = [0u32; 385];
            let mut bytes = 0;
            if GetTokenInformation(token, 3, data.as_mut_ptr().cast(), 1540, &mut bytes) == 0
                || bytes % 4 != 0
            {
                return None;
            }
            auswahl(data.get(..bytes as usize / 4)?, keep)
        };
        let ok = list().is_some_and(|mut items| {
            if items[0] == 0 {
                return true;
            }
            AdjustTokenPrivileges(
                token,
                0,
                items.as_mut_ptr().cast(),
                0,
                null_mut(),
                null_mut(),
            ) != 0
                && list().is_some_and(|v| v[0] == 0)
        });
        CloseHandle(token);
        ok
    }
}
#[test]
fn keine_privilegien_hinzufuegen() {
    assert_eq!(
        auswahl(&[3, 7, 0, 2, 23, 0, 3, 14, 0, 1], [23, 0]).unwrap(),
        vec![2, 7, 0, 4, 14, 0, 4]
    );
    assert!(auswahl(&[2, 1, 0, 0], [1, 0]).is_none());
    assert_eq!(auswahl(&[1, 2, 3, 4], [2, 3]).unwrap(), [0]);
}
