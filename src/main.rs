#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
mod art;
mod effects;
mod festive;
mod fit;
mod i18n;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "windows")]
use std::{cell::RefCell, collections::HashMap, sync::mpsc, time::Duration};
#[cfg(target_os = "windows")]
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW, Variant::*},
        UI::{Accessibility::*, HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
    core::*,
};
#[cfg(target_os = "windows")]
mod compositor;
#[cfg(target_os = "windows")]
mod flight;
#[cfg(target_os = "windows")]
use i18n::{Msg as M, t};
#[cfg(target_os = "windows")]
mod locate;
#[cfg(target_os = "windows")]
mod paint;
#[cfg(target_os = "windows")]
mod panel;
#[cfg(target_os = "windows")]
mod tray;
#[cfg(target_os = "windows")]
mod update;

#[cfg(target_os = "windows")]
use locate::Frame;
#[cfg(target_os = "windows")]
#[derive(Default)]
struct App {
    button: HWND,
    reorder: Option<ReorderHook>,
    snow: bool,
    weather: Option<paint::Weather>,
    clock: effects::Clock,
    seed: std::hash::RandomState,
    groups: Vec<locate::Group>,
    desktop: Option<isize>,
    santa: bool,
    drift: bool,
    penguin: bool,
    skater: Option<flight::Skating>,
    delivery: bool,
    epoch: Option<std::time::Instant>,
    flight: Option<flight::Flight>,
    screens: Vec<RECT>,
    selected: [bool; 3],
    latest: Option<Frame>,
    layers: HashMap<isize, paint::Layer>,
    rx: Option<mpsc::Receiver<Frame>>,
    status: String,
}
#[cfg(target_os = "windows")]
thread_local! {static APP:RefCell<App>=RefCell::default();}
#[cfg(target_os = "windows")]
const CLASS: PCWSTR = w!("ChristmasHat.Control");

// Explorer raises its taskbar when the pointer enters it. Respond on the
// UI thread before the next 100 ms poll, without repainting the bitmap.
#[cfg(target_os = "windows")]
struct ReorderHook(HWINEVENTHOOK);
#[cfg(target_os = "windows")]
impl ReorderHook {
    unsafe fn start() -> Option<Self> {
        let hook = SetWinEventHook(
            EVENT_OBJECT_REORDER,
            EVENT_OBJECT_REORDER,
            None,
            Some(reordered),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.is_invalid() {
            None
        } else {
            Some(Self(hook))
        }
    }
}
#[cfg(target_os = "windows")]
impl Drop for ReorderHook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}
#[cfg(target_os = "windows")]
unsafe extern "system" fn reordered(
    _: HWINEVENTHOOK,
    _: u32,
    _: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 && object != OBJID_CLIENT.0 {
        return;
    }
    APP.with(|cell| {
        if let Ok(app) = cell.try_borrow_mut() {
            for (&host, layer) in &app.layers {
                layer.restore_bar(HWND(host as _));
            }
        }
    });
}

#[cfg(target_os = "windows")]
fn worker() -> mpsc::Receiver<Frame> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_err() {
            return;
        }
        let mut cache = fit::Cache::default();
        loop {
            if tx.send(locate::scan(&mut cache)).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(950));
        }
        CoUninitialize();
    });
    rx
}
#[cfg(target_os = "windows")]
impl App {
    fn end(&self) -> f64 {
        paint::intro_end(self.delivery, &self.screens) as f64
    }
    fn advance(&mut self) {
        let now = std::time::Instant::now();
        if self.delivery {
            self.clock.seconds = self.epoch.get_or_insert(now).elapsed().as_secs_f64();
        } else {
            self.clock.tick(now);
        }
    }
    fn decor(&self, host: isize) -> paint::Decor {
        let desktop = self.desktop == Some(host);
        paint::Decor {
            taskbar: !desktop,
            drift: !desktop && self.selected[1] && self.drift,
            delivery: self.delivery,
        }
    }

    fn animating(&self) -> bool {
        self.rx.is_some()
            && ((!self.groups.is_empty() && self.clock.seconds < self.end())
                || (self.selected[0]
                    && self.snow
                    && !self.screens.is_empty()
                    && !self
                        .weather
                        .as_ref()
                        .is_some_and(paint::Weather::composited)))
    }

    unsafe fn tick(&mut self, win: HWND) {
        let Some(rx) = &self.rx else { return };
        let last = self.status.clone();
        match rx.try_recv() {
            Ok(mut frame) => {
                if let Some(previous) = &self.latest {
                    frame.keep_hovered(previous);
                }
                self.advance();
                self.latest = Some(frame);
                self.update()
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.groups.clear();
                self.weather = None;
                self.latest = None;
                self.rx = None;
                self.reorder = None;
                self.layers.clear();
                self.skater = None;
                self.flight = None;
                self.epoch = None;
                self.clock = effects::Clock::default();
                let _ = SetWindowTextW(self.button, &HSTRING::from(t(M::Start)));
                self.status = t(M::Failed).into()
            }
            _ if self.latest.is_some() => {
                self.advance();
                self.render(false);
            }
            _ => {}
        }

        if last != self.status {
            let _ = InvalidateRect(Some(win), None, false);
        }
    }

    unsafe fn update(&mut self) {
        let Some(frame) = &self.latest else { return };
        self.desktop = frame.desktop_host();
        let screens = paint::screens();
        if self.screens != screens || !self.selected.contains(&true) {
            self.flight = None;
        }
        self.screens = screens;
        if let Some(epoch) = self.epoch {
            if self.flight.is_none()
                && self.selected.contains(&true)
                && self.clock.seconds < self.end() - effects::LANDING as f64
            {
                self.flight = Some(flight::Flight::start(&self.screens, epoch));
            }
        }
        self.apply(frame.select(self.selected));
    }
    unsafe fn apply(&mut self, (mut groups, status): (Vec<locate::Group>, String)) {
        groups.retain(|g| {
            let d = self.decor(g.host);
            !g.hats.is_empty() || d.drift
        });
        self.groups = groups;
        self.layers
            .retain(|id, _| self.groups.iter().any(|g| g.host == *id));
        self.status = status;
        self.render(true);
    }
    unsafe fn render(&mut self, refresh: bool) {
        let time = self.clock.seconds;
        let snow = self.snow && (self.delivery || time >= self.end());
        if self.selected[0] && snow && !self.screens.is_empty() {
            if let Err(err) = self.weather.get_or_insert_default().draw(
                &self.screens,
                &self.seed,
                time,
                self.delivery,
            ) {
                self.weather = None;
                self.status = format!(
                    "{} · 0x{:08X} · {}",
                    t(M::Global),
                    err.code().0,
                    t(M::Retry)
                );
            }
        } else {
            self.weather = None;
        }

        for g in &self.groups {
            let decor = self.decor(g.host);
            let layer = self.layers.entry(g.host).or_default();
            let update = refresh || !layer.settled() || !layer.in_place(HWND(g.host as _));
            if update
                && let Err((stage, err)) = layer.update(g, &self.seed, time, decor, &self.screens)
            {
                let mut class = [0u16; 64];
                let n = GetClassNameW(HWND(g.host as _), &mut class);
                let area = match String::from_utf16_lossy(&class[..n as usize]).as_str() {
                    "Shell_TrayWnd" => t(M::Primary),
                    "Shell_SecondaryTrayWnd" => t(M::Secondary),
                    _ => t(M::Desktop),
                };
                self.status = format!("{area} · {stage} 0x{:08X} · {}", err.code().0, t(M::Retry));
            }
        }
        let mut bars = Vec::new();
        if self.penguin && self.selected[1] && self.drift && (self.delivery || time >= self.end()) {
            bars.extend(self.layers.values().filter_map(paint::Layer::skating_bar));
        }
        if bars.is_empty() {
            self.skater = None;
            if let Some(flight) = &self.flight {
                flight.set_toss(None);
            }
        } else {
            bars.sort_by_key(|bar| (bar.left, bar.top));
            let delivery = self.flight.is_some();
            if self
                .skater
                .as_ref()
                .is_none_or(|skater| !skater.matches(&bars, &self.screens, delivery))
            {
                self.skater = None;
                let epoch = self
                    .epoch
                    .unwrap_or_else(|| std::time::Instant::now() - Duration::from_secs_f64(time));
                self.skater = Some(flight::Skating::start(
                    bars,
                    &self.screens,
                    self.flight.as_ref(),
                    epoch,
                    self.seed.clone(),
                ));
            }
            if let Some(code) = self.skater.as_ref().and_then(flight::Skating::error) {
                self.status = format!("{} · 0x{code:08X} · {}", t(M::Penguin), t(M::Retry));
            }
        }
    }
}
#[cfg(target_os = "windows")]
unsafe extern "system" fn proc(win: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if tray::handle(win, msg, wp, lp) {
        return LRESULT(0);
    }
    match msg {
        WM_SYSCOMMAND if wp.0 & 0xfff0 == SC_MINIMIZE as usize => {
            let _ = ShowWindow(win, SW_HIDE);
        }
        WM_COMMAND if (2..=8).contains(&wp.0) => {
            let checked = SendMessageW(HWND(lp.0 as _), BM_GETCHECK, None, None).0 == 1;
            APP.with_borrow_mut(|app| {
                match wp.0 {
                    5 => app.snow = checked,
                    6 => app.santa = checked,
                    7 => app.drift = checked,
                    8 => app.penguin = checked,
                    _ => app.selected[wp.0 - 2] = checked,
                }
                app.update();
            });
            let _ = InvalidateRect(Some(win), None, false);
        }
        WM_COMMAND if wp.0 == 1 => {
            if APP.with_borrow(|a| a.rx.is_none() && !a.selected.contains(&true)) {
                return LRESULT(0);
            }
            let (button, title) = APP.with_borrow_mut(|app| {
                if app.rx.take().is_some() {
                    app.status.clear();
                    app.reorder = None;
                    app.flight = None;
                    app.epoch = None;
                    app.layers.clear();
                    app.skater = None;
                    app.weather = None;
                    app.latest = None;
                    app.clock = effects::Clock::default();
                    app.groups.clear();
                    app.desktop = None;
                    (app.button, M::Start)
                } else {
                    app.seed = std::hash::RandomState::new();
                    app.delivery = app.santa;
                    app.reorder = ReorderHook::start();
                    app.rx = Some(worker());
                    app.status = t(M::Search).into();
                    (app.button, M::Pause)
                }
            });
            let _ = SetWindowTextW(button, &HSTRING::from(t(title)));
            let _ = InvalidateRect(Some(win), None, false);
        }
        WM_COMMAND if wp.0 == 13 => panel::switch_language(win),
        WM_COMMAND if wp.0 == 11 => update::check(win, true),
        WM_COMMAND if wp.0 == 12 => update::toggle(win, HWND(lp.0 as _)),
        WM_TIMER if wp.0 == 3 => {
            SetTimer(Some(win), 3, 3600000, None);
            update::check(win, false);
        }
        WM_TIMER => {
            update::poll(win);
            if !IsWindow(Some(win)).as_bool() {
                return LRESULT(0);
            }
            APP.with_borrow_mut(|app| {
                if !app.animating() {
                    app.tick(win);
                }
            });
        }
        WM_PAINT => panel::paint(win),
        WM_DRAWITEM if matches!(wp.0, 1 | 9..=11 | 13) => {
            panel::draw_button(&*(lp.0 as *const windows::Win32::UI::Controls::DRAWITEMSTRUCT));
            return LRESULT(1);
        }
        WM_COMMAND if matches!(wp.0, 9 | 10) => panel::open(win, wp.0),
        WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
            let dc = HDC(wp.0 as _);
            SetBkColor(dc, COLORREF(0xffffff));
            SetTextColor(dc, COLORREF(0x413422));
            return LRESULT(GetStockObject(WHITE_BRUSH).0 as _);
        }
        WM_DESTROY => {
            APP.with_borrow_mut(|app| *app = App::default());
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(win, msg, wp, lp),
    }
    LRESULT(0)
}
#[cfg(target_os = "windows")]
unsafe extern "system" fn layer_proc(w: HWND, m: u32, p: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        return LRESULT(HTTRANSPARENT as isize);
    }
    DefWindowProcW(w, m, p, l)
}
#[cfg(target_os = "windows")]
unsafe fn run() -> Result<()> {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let instance: HINSTANCE = GetModuleHandleW(None)?.into();
    for (class, callback, is_panel) in [
        (
            CLASS,
            Some(proc as unsafe extern "system" fn(_, _, _, _) -> _),
            true,
        ),
        (w!("ChristmasHat.Flakes"), Some(layer_proc as _), false),
        (w!("ChristmasHat.Weather"), Some(layer_proc as _), false),
        (w!("ChristmasHat.Layer"), Some(layer_proc as _), false),
        (w!("ChristmasHat.Snowbank"), Some(layer_proc as _), false),
        (w!("ChristmasHat.Cap"), Some(layer_proc as _), false),
        (w!("ChristmasHat.Penguin"), Some(layer_proc as _), false),
        (w!("ChristmasHat.Sleigh"), Some(layer_proc as _), false),
    ] {
        let icon = |metric| -> Result<HICON> {
            if !is_panel {
                return Ok(HICON::default());
            }
            let side = GetSystemMetricsForDpi(metric, GetDpiForSystem());
            let image = LoadImageW(
                Some(instance),
                PCWSTR(101usize as _),
                IMAGE_ICON,
                side,
                side,
                LR_DEFAULTCOLOR,
            )?;
            Ok(HICON(image.0))
        };
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            hIcon: icon(SM_CXICON)?,
            hIconSm: icon(SM_CXSMICON)?,
            hInstance: instance,
            lpszClassName: class,
            lpfnWndProc: callback,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassExW(&wc) == 0 {
            return Err(Error::from_thread());
        }
    }
    if std::env::args().any(|a| a == "--check") {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let mut app = App::default();
        let frame = locate::scan(&mut fit::Cache::default()).select([true; 3]);
        let expected = frame.0.iter().filter(|g| !g.hats.is_empty()).count();
        app.clock.seconds = effects::END as f64;
        app.apply(frame);
        let n = app.layers.len();
        std::thread::sleep(Duration::from_millis(400));
        app.layers.clear();
        println!("{} layers={n}/{expected}", app.status);
        CoUninitialize();
        return Ok(());
    }
    if let Ok(old) = FindWindowW(CLASS, None) {
        tray::restore(old);
        return Ok(());
    }
    let dpi = GetDpiForSystem();
    let s = |v: i32| v * dpi as i32 / 96;
    let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
    let mut r = RECT {
        right: s(panel::WIDTH),
        bottom: s(panel::HEIGHT),
        ..Default::default()
    };
    AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE::default(), dpi)?;
    let (width, height) = (r.right - r.left, r.bottom - r.top);
    // Hide the taskbar button but keep the standard minimize button.
    let owner = CreateWindowExW(
        WS_EX_TOOLWINDOW,
        w!("STATIC"),
        None,
        WS_POPUP,
        0,
        0,
        0,
        0,
        None,
        None,
        Some(instance),
        None,
    )?;
    let win = CreateWindowExW(
        WINDOW_EX_STYLE::default(),
        CLASS,
        &HSTRING::from(t(M::Title)),
        style,
        (GetSystemMetrics(SM_CXSCREEN) - width) / 2,
        (GetSystemMetrics(SM_CYSCREEN) - height) / 2,
        width,
        height,
        Some(owner),
        None,
        Some(instance),
        None,
    )?;
    let small = panel::install(win, instance, s)?;
    APP.with_borrow_mut(|a| {
        a.selected = [true; 3];
        a.snow = true;
        a.santa = true;
        a.drift = true;
        a.penguin = true;
    });
    tray::install(win);
    SetTimer(Some(win), 3, 10000, None);
    SetTimer(Some(win), 1, 100, None);
    if update::restore_options(win) {
        SendMessageW(win, WM_COMMAND, Some(WPARAM(1)), None);
    }
    update::started();
    let mut msg = MSG::default();
    loop {
        // Drain input before waiting for the next desktop composition. The
        // slower WM_TIMER only polls for scans while the scene is static.
        if APP.with_borrow(App::animating) {
            if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if DwmFlush().is_err() {
                    std::thread::sleep(Duration::from_millis(16));
                }
                APP.with_borrow_mut(|app| app.tick(win));
                continue;
            }
            if msg.message == WM_QUIT {
                break;
            }
        } else if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
            break;
        }
        if msg.message == WM_KEYDOWN && msg.wParam.0 == 9 && IsDialogMessageW(win, &msg).as_bool() {
            continue;
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    let _ = DestroyWindow(owner);
    let _ = DeleteObject(small.into());
    update::finish();
    Ok(())
}
fn main() {
    i18n::init();
    #[cfg(target_os = "windows")]
    unsafe {
        if let Err(e) = run() {
            MessageBoxW(
                None,
                &HSTRING::from(e.to_string()),
                &HSTRING::from(t(M::Startup)),
                MB_ICONERROR,
            );
        }
    }
    #[cfg(target_os = "macos")]
    macos::main();
}
