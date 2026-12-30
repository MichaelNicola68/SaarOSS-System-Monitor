// SPDX-License-Identifier: GPL-3.0-only
// Synchrones WinHTTP nur im Arbeits-Thread. Keine Cookies, Anmeldedaten oder freien Zieladressen.
use super::{Outcome, Part, MAX};
use crate::hardware::{wide, Lib, Ptr};
use std::{
    ptr::{null, null_mut as nil},
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

const HTTP: &str = "HTTPS-Abruf fehlgeschlagen. Verbindung prüfen oder lokale Datei wählen.";
const TARGET: &str = "Das Downloadziel ist nicht freigegeben. Bitte eine lokale Datei wählen.";
const TIME: &str = "Abruf abgebrochen oder Zeitlimit erreicht.";
struct Handle(Ptr, unsafe extern "system" fn(Ptr) -> i32);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            (self.1)(self.0);
        }
    }
}
fn target(url: &str) -> Outcome<(&str, String)> {
    let (host, tail) = url
        .strip_prefix("https://")
        .and_then(|v| v.split_once('/'))
        .ok_or(TARGET)?;
    if !matches!(
        host,
        "github.com"
            | "release-assets.githubusercontent.com"
            | "objects.githubusercontent.com"
            | "github-releases.githubusercontent.com"
    ) || tail.is_empty()
        || tail.bytes().any(|b| b <= 32 || b >= 127 || b == b'\\')
    {
        return Err(TARGET);
    }
    Ok((host, format!("/{tail}")))
}
pub(super) fn get(part: Part, cancel: &AtomicBool) -> Outcome<Vec<u8>> {
    let lib = Lib::open("winhttp.dll").ok_or(HTTP)?;
    macro_rules! api {($name:ident,($($ty:ty),*) -> $out:ty)=>{
        std::mem::transmute::<Ptr,unsafe extern "system" fn($($ty),*)->$out>(lib.sym(stringify!($name)).ok_or(HTTP)?)
    }}
    let start = Instant::now();
    let check = || {
        if cancel.load(Ordering::Acquire) || start.elapsed().as_secs() > 60 {
            Err(TIME)
        } else {
            Ok(())
        }
    };
    let mut url = part.url().to_owned();
    unsafe {
        let open = api!(WinHttpOpen,(*const u16,u32,*const u16,*const u16,u32)->Ptr);
        let close = api!(WinHttpCloseHandle,(Ptr)->i32);
        let handle = |h: Ptr| {
            if h.is_null() {
                Err(HTTP)
            } else {
                Ok(Handle(h, close))
            }
        };
        let connect = api!(WinHttpConnect,(Ptr,*const u16,u16,u32)->Ptr);
        let request = api!(WinHttpOpenRequest,(Ptr,*const u16,*const u16,*const u16,*const u16,*const *const u16,u32)->Ptr);
        let timeouts = api!(WinHttpSetTimeouts,(Ptr,i32,i32,i32,i32)->i32);
        let option = api!(WinHttpSetOption,(Ptr,u32,Ptr,u32)->i32);
        let send = api!(WinHttpSendRequest,(Ptr,*const u16,u32,Ptr,u32,u32,usize)->i32);
        let receive = api!(WinHttpReceiveResponse,(Ptr,Ptr)->i32);
        let query = api!(WinHttpQueryHeaders,(Ptr,u32,*const u16,Ptr,&mut u32,*mut u32)->i32);
        let read = api!(WinHttpReadData,(Ptr,Ptr,u32,&mut u32)->i32);
        let session = handle(open(
            wide("SaarOSS-System-Monitor/1.6.0-RC1").as_ptr(),
            0,
            null(),
            null(),
            0,
        ))?;
        if timeouts(session.0, 6000, 8000, 8000, 10000) == 0 {
            return Err(HTTP);
        }
        for _ in 0..4 {
            let (host, path) = target(&url)?;
            let server = handle(connect(session.0, wide(host).as_ptr(), 443, 0))?;
            let req = handle(request(
                server.0,
                wide("GET").as_ptr(),
                wide(&path).as_ptr(),
                null(),
                null(),
                null(),
                0x800000,
            ))?;
            let h = req.0;
            // WINHTTP_OPTION_DISABLE_FEATURE: Cookies, Redirects, Authentication
            let mut disable = 1u32 | 2 | 4;
            if option(h, 63, (&mut disable as *mut u32).cast(), 4) == 0 {
                return Err(HTTP);
            }
            check()?;
            if send(h, null(), 0, nil(), 0, 0, 0) == 0 || receive(h, nil()) == 0 {
                return Err(HTTP);
            }
            let mut code = 0u32;
            let mut size = 4;
            if query(
                h,
                19 | 0x20000000,
                null(),
                (&mut code as *mut u32).cast(),
                &mut size,
                nil(),
            ) == 0
            {
                return Err(HTTP);
            }
            if matches!(code, 301 | 302 | 303 | 307 | 308) {
                let mut loc = [0u16; 8192];
                size = 16384;
                if query(h, 33, null(), loc.as_mut_ptr().cast(), &mut size, nil()) == 0 {
                    return Err(TARGET);
                }
                let len = loc.iter().position(|v| *v == 0).ok_or(TARGET)?;
                url = String::from_utf16(&loc[..len]).map_err(|_| TARGET)?;
                continue;
            }
            if code != 200 {
                return Err("GitHub hat die Datei nicht geliefert. Bitte die lokale Dateiauswahl verwenden.");
            }
            let mut data = Vec::new();
            let mut buf = [0u8; 32768];
            loop {
                check()?;
                let mut n = 0;
                if read(h, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) == 0 {
                    return Err(HTTP);
                }
                if n == 0 {
                    return Ok(data);
                }
                if data.len() + n as usize > MAX {
                    return Err(super::SIZE);
                }
                data.extend_from_slice(&buf[..n as usize]);
            }
        }
        Err(TARGET)
    }
}
#[test]
fn nur_freigegebene_https_ziele() {
    for part in [Part::Driver, Part::Module] {
        assert!(target(part.url()).is_ok())
    }
    for url in [
        "http://github.com/x",
        "https://github.com.example/x",
        "https://github.com@example.org/x",
        "https://github.com/a\r\nb",
        "https://localhost/x",
    ] {
        assert!(target(url).is_err())
    }
    assert_eq!(get(Part::Module, &AtomicBool::new(true)), Err(TIME))
}
