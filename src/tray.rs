use super::*;
use std::sync::OnceLock;

const CALLBACK: u32 = WM_APP + 1;
const RESTORE: usize = 1001;
const EXIT: usize = 1002;
const RETRY: usize = 2;

fn taskbar_created() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn identity(win: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: win,
        uID: 1,
        ..Default::default()
    }
}

pub unsafe fn install(win: HWND) {
    let _ = taskbar_created();
    let mut icon = identity(win);
    icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    icon.uCallbackMessage = CALLBACK;
    icon.hIcon = HICON(GetClassLongPtrW(win, GCLP_HICONSM) as _);
    for (slot, c) in icon.szTip.iter_mut().zip(
        format!(
            "{} v{} · {}",
            t(M::Title),
            env!("CARGO_PKG_VERSION"),
            t(M::Tip)
        )
        .encode_utf16(),
    ) {
        *slot = c;
    }
    // Explorer may still be initializing after a shell restart.
    if Shell_NotifyIconW(NIM_ADD, &icon).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &icon).as_bool()
    {
        let _ = KillTimer(Some(win), RETRY);
    } else {
        SetTimer(Some(win), RETRY, 2000, None);
    }
}

pub unsafe fn restore(win: HWND) {
    let _ = ShowWindow(win, SW_RESTORE);
    let _ = SetForegroundWindow(win);
}

unsafe fn menu(win: HWND) {
    let mut point = POINT::default();
    if GetCursorPos(&mut point).is_err() {
        return;
    }
    let Ok(menu) = CreatePopupMenu() else { return };
    let _ = AppendMenuW(menu, MF_STRING, RESTORE, &HSTRING::from(t(M::Open)));
    let _ = AppendMenuW(menu, MF_STRING, 11, &HSTRING::from(t(M::Check)));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, EXIT, &HSTRING::from(t(M::Exit)));
    let _ = SetForegroundWindow(win);
    let _ = TrackPopupMenu(
        menu,
        TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        point.x,
        point.y,
        None,
        win,
        None,
    );
    let _ = PostMessageW(Some(win), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
}

pub unsafe fn handle(win: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
    match msg {
        WM_CLOSE => {
            let _ = ShowWindow(win, SW_HIDE);
        }
        CALLBACK if wp.0 == 1 => match lp.0 as u32 {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => restore(win),
            WM_RBUTTONUP => menu(win),
            _ => {}
        },
        WM_COMMAND if wp.0 == RESTORE => restore(win),
        WM_COMMAND if wp.0 == EXIT => {
            let _ = DestroyWindow(win);
        }
        WM_TIMER if wp.0 == RETRY => install(win),
        WM_DESTROY => {
            let _ = KillTimer(Some(win), RETRY);
            let _ = Shell_NotifyIconW(NIM_DELETE, &identity(win));
            return false;
        }
        _ if msg >= 0xc000 && msg == taskbar_created() => install(win),
        _ => return false,
    }
    true
}
