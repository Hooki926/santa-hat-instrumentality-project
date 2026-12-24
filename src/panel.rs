use super::*;
use std::sync::OnceLock;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};

pub const WIDTH: i32 = 448;
pub const HEIGHT: i32 = 458;
const AUTHOR: &str = "别小枝";
const FOOTER_Y: i32 = 410;
const FOOTER_HEIGHT: i32 = 34;
const GITHUB: &str = "https://github.com/biexiaozhi/santa-hat-instrumentality-project";
const BILIBILI: &str = "https://space.bilibili.com/56322976";
const CHECKS: [(usize, M, i32, i32); 8] = [
    (2, M::Icons, 28, 0),
    (3, M::Taskbar, 28, 1),
    (4, M::Tray, 28, 2),
    (12, M::Auto, 28, 3),
    (6, M::Santa, 244, 0),
    (5, M::Snow, 244, 1),
    (7, M::Drift, 244, 2),
    (8, M::Penguin, 244, 3),
];

pub unsafe fn switch_language(win: HWND) {
    let saved = i18n::switch();
    let _ = SetWindowTextW(win, &HSTRING::from(t(M::Title)));
    let set = |id: usize, key| {
        if let Ok(button) = GetDlgItem(Some(win), id as i32) {
            let _ = SetWindowTextW(button, &HSTRING::from(t(key)));
            let _ = InvalidateRect(Some(button), None, false);
        }
    };
    for (id, key, _, _) in CHECKS {
        set(id, key);
    }
    set(9, M::Github);
    set(10, M::About);
    set(13, M::Switch);
    let action = APP.with_borrow_mut(|app| {
        if let Some(frame) = &app.latest {
            app.status = frame.select(app.selected).1;
        } else if app.rx.is_some() {
            app.status = t(M::Search).into();
        } else if !app.status.is_empty() {
            app.status = t(M::Failed).into();
        }
        if app.rx.is_some() { M::Pause } else { M::Start }
    });
    set(1, action);
    update::refresh_label(win);
    tray::install(win);
    let _ = InvalidateRect(Some(win), None, false);
    if !saved {
        MessageBoxW(
            Some(win),
            &HSTRING::from(t(M::SaveLang)),
            &HSTRING::from(t(M::Title)),
            MB_ICONWARNING,
        );
    }
}

unsafe fn open_url(win: HWND, url: &str) {
    ShellExecuteW(
        Some(win),
        w!("open"),
        &HSTRING::from(url),
        None,
        None,
        SW_SHOWNORMAL,
    );
}

unsafe extern "system" fn about_proc(win: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            if let Ok(icon) = GetDlgItem(Some(win), 104) {
                SendMessageW(icon, STM_SETICON, Some(WPARAM(lp.0 as _)), None);
            }
            let _ = SetWindowTextW(win, &HSTRING::from(t(M::About)));
            let set = |id, text: &str| {
                let _ = SetDlgItemTextW(win, id, &HSTRING::from(text));
            };
            set(
                100,
                &format!("{} v{}", t(M::Title), env!("CARGO_PKG_VERSION")),
            );
            set(101, &format!("{}  {AUTHOR}", t(M::Author)));
            set(102, t(M::Bili));
            set(103, &i18n::license().replace('\n', "\r\n"));
            set(1, t(M::Close));
        }
        WM_CTLCOLORDLG | WM_CTLCOLORSTATIC => {
            SetBkColor(HDC(wp.0 as _), COLORREF(0xffffff));
            SetTextColor(HDC(wp.0 as _), COLORREF(0x413422));
            return GetStockObject(WHITE_BRUSH).0 as _;
        }
        WM_DRAWITEM if matches!(wp.0, 1 | 102) => {
            paint_button(&*(lp.0 as *const DRAWITEMSTRUCT), true);
        }
        WM_COMMAND if wp.0 == 102 => open_url(win, BILIBILI),
        WM_CLOSE | WM_COMMAND if msg == WM_CLOSE || matches!(wp.0, 1 | 2) => {
            let _ = EndDialog(win, 0);
        }
        _ => return 0,
    }
    1
}

pub unsafe fn open(win: HWND, id: usize) {
    match id {
        9 => open_url(win, GITHUB),
        10 => {
            DialogBoxParamW(
                None,
                PCWSTR(102usize as _),
                Some(win),
                Some(about_proc),
                LPARAM(GetClassLongPtrW(win, GCLP_HICON) as _),
            );
        }
        _ => {}
    }
}

unsafe fn font(size: i32, weight: i32) -> HFONT {
    CreateFontW(
        -size,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        0,
        w!("Microsoft YaHei UI"),
    )
}

pub unsafe fn install(win: HWND, instance: HINSTANCE, s: impl Fn(i32) -> i32) -> Result<HFONT> {
    let control = |id: usize, text: M, style: u32, x, y, width, height| {
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("BUTTON"),
            &HSTRING::from(t(text)),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style),
            s(x),
            s(y),
            s(width),
            s(height),
            Some(win),
            Some(HMENU(id as _)),
            Some(instance),
            None,
        )
    };
    let button = control(1, M::Start, BS_OWNERDRAW as _, 280, 345, 140, 42)?;
    APP.with_borrow_mut(|app| app.button = button);
    let small = font(s(15), 400);
    control(13, M::Switch, BS_OWNERDRAW as _, 350, 121, 78, 34)?;
    for (id, text, x, row) in CHECKS {
        let check = control(id, text, BS_AUTOCHECKBOX as _, x, 200 + row * 31, 172, 29)?;
        SendMessageW(check, WM_SETFONT, Some(WPARAM(small.0 as _)), None);
        let checked = id != 12 || update::enabled();
        SendMessageW(check, BM_SETCHECK, Some(WPARAM(checked as usize)), None);
    }
    control(
        11,
        M::Updates,
        BS_OWNERDRAW as _,
        148,
        FOOTER_Y,
        76,
        FOOTER_HEIGHT,
    )?;
    for (id, name, x) in [(9, M::Github, 230), (10, M::About, 328)] {
        control(id, name, BS_OWNERDRAW as _, x, FOOTER_Y, 92, FOOTER_HEIGHT)?;
    }
    Ok(small)
}

unsafe fn fill(dc: HDC, r: RECT, color: u32) {
    let brush = CreateSolidBrush(COLORREF(color));
    FillRect(dc, &r, brush);
    let _ = DeleteObject(brush.into());
}
unsafe fn label(
    dc: HDC,
    mut r: RECT,
    text: &str,
    size: i32,
    weight: i32,
    color: u32,
    align: DRAW_TEXT_FORMAT,
) {
    let f = font(size, weight);
    let old = SelectObject(dc, f.into());
    SetBkMode(dc, TRANSPARENT);
    SetTextColor(dc, COLORREF(color));
    DrawTextW(
        dc,
        &mut text.encode_utf16().collect::<Vec<_>>(),
        &mut r,
        align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    SelectObject(dc, old);
    let _ = DeleteObject(f.into());
}

pub unsafe fn draw_button(item: &DRAWITEMSTRUCT) {
    paint_button(item, false);
}

unsafe fn paint_button(item: &DRAWITEMSTRUCT, about: bool) {
    let dc = item.hDC;
    let mut r = item.rcItem;
    let pressed = item.itemState.0 & ODS_SELECTED.0 != 0;
    let focused = item.itemState.0 & ODS_FOCUS.0 != 0;
    let mut buf = [0u16; 64];
    let n = GetWindowTextW(item.hwndItem, &mut buf);
    let text = String::from_utf16_lossy(&buf[..n as usize]);
    if about || item.CtlID == 13 || (focused && item.CtlID != 1) {
        fill(dc, r, 0xffffff);
        let size = if about {
            GetDpiForWindow(item.hwndItem) as i32 * 14 / 96
        } else {
            r.bottom * 14 / 34
        };
        if !about {
            let _ = InflateRect(&mut r, -size / 5, -size / 3);
        }
        let (normal, focus, down, ink) = if item.CtlID == 102 {
            (0xf3e7ff, 0xebd2ff, 0xddb6ff, 0x6031ae)
        } else {
            (0xfaf4ed, 0xf9e7d5, 0xf4d8b9, 0x805126)
        };
        let bg = if pressed {
            down
        } else if focused {
            focus
        } else {
            normal
        };
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, size, size);
        let brush = CreateSolidBrush(COLORREF(bg));
        let _ = FillRgn(dc, region, brush);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(region.into());
        label(dc, r, &text, size, 500, ink, DT_CENTER);
    } else if item.CtlID == 1 {
        fill(
            dc,
            r,
            if pressed {
                0x332285
            } else if focused {
                0x3828a8
            } else {
                0x4430bd
            },
        );
        label(dc, r, &text, r.bottom * 15 / 42, 600, 0xffffff, DT_CENTER);
    } else {
        fill(dc, r, 0xffffff);
        let color = if item.itemState.0 & ODS_DISABLED.0 != 0 {
            0x82786e
        } else if pressed {
            0x4430bd
        } else {
            0x805126
        };
        label(dc, r, &text, r.bottom * 14 / 34, 400, color, DT_CENTER);
    }
}

unsafe fn header(dc: HDC, width: i32, height: i32) {
    static IMAGE: OnceLock<tiny_skia::Pixmap> = OnceLock::new();
    let image = IMAGE.get_or_init(|| {
        let mut image =
            tiny_skia::Pixmap::decode_png(include_bytes!(concat!(env!("OUT_DIR"), "/panel.png")))
                .unwrap();
        for pixel in image.data_mut().chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        image
    });
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: image.width() as _,
            biHeight: -(image.height() as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    SetStretchBltMode(dc, HALFTONE);
    let _ = SetBrushOrgEx(dc, 0, 0, None);
    StretchDIBits(
        dc,
        0,
        0,
        width,
        height,
        0,
        0,
        info.bmiHeader.biWidth,
        -info.bmiHeader.biHeight,
        Some(image.data().as_ptr().cast()),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
}

pub unsafe fn paint(win: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let dc = BeginPaint(win, &mut ps);
    let mut area = RECT::default();
    let _ = GetClientRect(win, &mut area);
    let s = |v: i32| v * area.right / WIDTH;
    let rect = |x, y, right, bottom| RECT {
        left: s(x),
        top: s(y),
        right: s(right),
        bottom: s(bottom),
    };
    let line = |x, y, right, h, text: &str, size, weight, color| {
        label(
            dc,
            rect(x, y, right, y + h),
            text,
            s(size),
            weight,
            color,
            DT_LEFT,
        )
    };
    const INK: u32 = 0x413422;
    const MUTED: u32 = 0x776754;
    fill(dc, rect(0, 120, WIDTH, HEIGHT), 0xffffff);
    header(dc, area.right, s(120));
    line(28, 21, 264, 42, t(M::Title), 29, 700, 0xffffff);
    line(30, 63, 244, 22, t(M::Subtitle), 13, 600, 0xbde3ff);
    APP.with_borrow(|app| {
        let status = if !app.selected.contains(&true) {
            t(M::Choose)
        } else if app.rx.is_none() && app.status.is_empty() {
            t(M::Paused)
        } else {
            &app.status
        };
        line(28, 121, 350, 34, status, 13, 400, MUTED);
    });
    for y in [156, 330, 398] {
        fill(dc, rect(28, y, 420, y + 1), 0xeee8e2);
    }
    fill(dc, rect(215, 176, 216, 315), 0xeee8e2);
    line(28, 166, 201, 32, t(M::Areas), 17, 700, INK);
    line(244, 166, 422, 32, t(M::Effects), 17, 700, INK);
    line(28, 341, 273, 25, t(M::Background), 14, 400, INK);
    line(28, 365, 273, 23, t(M::Hint), 13, 400, MUTED);
    line(
        28,
        FOOTER_Y,
        148,
        FOOTER_HEIGHT,
        concat!("v", env!("CARGO_PKG_VERSION")),
        12,
        400,
        MUTED,
    );
    let _ = EndPaint(win, &ps);
}
