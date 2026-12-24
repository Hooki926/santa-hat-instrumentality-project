#![allow(unsafe_op_in_unsafe_fn)]
#[cfg(target_os = "windows")]
mod win {
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, Variant::*},
        UI::{Accessibility::*, WindowsAndMessaging::*},
    },
    core::*,
};
pub fn main() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        for path in [
            vec![
                w!("ReBarWindow32"),
                w!("MSTaskSwWClass"),
                w!("MSTaskListWClass"),
            ],
            vec![w!("TrayNotifyWnd"), w!("SysPager"), w!("ToolbarWindow32")],
        ] {
            let mut win = FindWindowW(w!("Shell_TrayWnd"), None)?;
            for c in path {
                win = FindWindowExW(Some(win), None, c, None)?;
            }
            let mut raw = std::ptr::null_mut();
            AccessibleObjectFromWindow(win, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut raw)?;
            let a = IAccessible::from_raw(raw);
            println!("count {}", a.accChildCount()?);
            for i in 1..=a.accChildCount()? {
                let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
                let v = VARIANT::from(i);
                let _ = a.accLocation(&mut x, &mut y, &mut w, &mut h, &v);
                let state = a.get_accState(&v).ok().and_then(|s| i32::try_from(&s).ok());
                let role = a.get_accRole(&v).ok().and_then(|s| i32::try_from(&s).ok());
                println!("{x} {y} {w} {h} {state:x?} {role:?}");
            }
        }
        let mut prev = None;
        while let Ok(h) = FindWindowExW(None, prev, None, None) {
            prev = Some(h);
            let mut r = RECT::default();
            if IsWindowVisible(h).as_bool()
                && GetWindowRect(h, &mut r).is_ok()
                && r.right > 1850
                && r.right - r.left < 500
                && r.bottom - r.top > 80
            {
                let mut c = [0u16; 128];
                let n = GetClassNameW(h, &mut c);
                println!("{} {r:?}", String::from_utf16_lossy(&c[..n as usize]));
            }
        }
        Ok(())
    }
}
}

#[cfg(target_os = "windows")]
fn main() -> windows::core::Result<()> {
    win::main()
}

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("inspect example is Windows-only");
}
