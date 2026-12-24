#![cfg(target_os = "windows")]
use std::{process::Command, thread::sleep, time::Duration};
use windows::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::*,
};

fn layers() -> Vec<HWND> {
    let mut result = vec![];
    unsafe {
        while let Ok(h) =
            FindWindowExW(None, result.last().copied(), w!("ChristmasHat.Layer"), None)
        {
            result.push(h)
        }
    }
    result
}

#[test]
#[ignore = "needs interactive Windows 10 desktop with visible icons and taskbar"]
fn toggle() {
    unsafe {
        let class = w!("ChristmasHat.Control");
        assert!(
            FindWindowW(class, None).is_err(),
            "close Christmas Hat first"
        );
        let mut child = Command::new(env!("CARGO_BIN_EXE_christmas_hat"))
            .spawn()
            .unwrap();
        let wait = || sleep(Duration::from_millis(250));
        wait();
        wait();
        let panel = FindWindowW(class, None).unwrap();
        let mut pid = 0;
        GetWindowThreadProcessId(panel, Some(&mut pid));
        assert_eq!(pid, child.id());
        assert!(!IsWindowVisible(panel).as_bool());
        let owned = GetWindow(panel, GW_OWNER).is_ok_and(|owner| !IsWindowVisible(owner).as_bool());
        SendMessageW(
            panel,
            WM_SYSCOMMAND,
            Some(WPARAM(SC_MINIMIZE as usize)),
            None,
        );
        let hidden = !IsWindowVisible(panel).as_bool();
        Command::new(env!("CARGO_BIN_EXE_christmas_hat"))
            .status()
            .unwrap();
        let restored_panel = IsWindowVisible(panel).as_bool();
        let icons = [GCLP_HICON, GCLP_HICONSM].map(|index| GetClassLongPtrW(panel, index));
        println!("window icons {icons:?}");
        let button = GetDlgItem(Some(panel), 1).unwrap();
        let toggle_area =
            |id| SendMessageW(GetDlgItem(Some(panel), id).unwrap(), BM_CLICK, None, None);
        let click = || SendMessageW(button, BM_CLICK, None, None);
        for _ in 0..24 {
            if layers().len() >= 2 {
                break;
            }
            wait()
        }

        let weather = || FindWindowW(w!("ChristmasHat.Weather"), None);
        let global = || {
            FindWindowW(w!("ChristmasHat.Flakes"), None)
                .or_else(|_| weather())
                .is_ok_and(|hwnd| {
                    let flags = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                    let expected =
                        (WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED).0;
                    IsWindowVisible(hwnd).as_bool()
                        && flags & expected == expected
                        && WindowFromPoint(POINT { x: 20, y: 10 }) != hwnd
                })
        };
        let flakes = || FindWindowW(w!("ChristmasHat.Flakes"), None);
        let has_snow_surface = || {
            flakes().or_else(|_| weather()).is_ok_and(|hwnd| {
                let mut r = RECT::default();
                GetWindowRect(hwnd, &mut r).is_ok()
                    && r.right - r.left == GetSystemMetrics(SM_CXVIRTUALSCREEN)
                    && r.bottom - r.top == GetSystemMetrics(SM_CYVIRTUALSCREEN)
            })
        };
        let mut positions = std::collections::HashSet::new();
        let start = std::time::Instant::now();
        let sleigh = w!("ChristmasHat.Sleigh");
        let mut simultaneous = false;
        let mut unique = true;
        let mut overlay = true;
        let mut samples = Vec::new();
        let mut last = None;
        let mut next_scan = std::time::Instant::now();
        while start.elapsed() < Duration::from_secs(20) {
            if let Ok(h) = FindWindowW(sleigh, None) {
                let mut r = RECT::default();
                if GetWindowRect(h, &mut r).is_ok() && IsWindowVisible(h).as_bool() {
                    if last != Some(r.left) {
                        samples.push((start.elapsed(), r.left));
                        last = Some(r.left);
                    }
                    let flags = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                    let expected = (WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE).0;
                    overlay &= flags & expected == expected;
                    unique &= FindWindowExW(None, Some(h), sleigh, None).is_err();
                }
            }
            sleep(Duration::from_millis(1));
            if std::time::Instant::now() < next_scan {
                continue;
            }
            next_scan = std::time::Instant::now() + Duration::from_millis(50);
            if has_snow_surface() && !samples.is_empty() {
                if FindWindowW(sleigh, None).is_ok() {
                    simultaneous = true;
                } else if last.is_some() {
                    break;
                }
            }
            for hwnd in layers() {
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_ok()
                    && r.top > 0
                    && r.top < GetSystemMetrics(SM_CYSCREEN) * 9 / 10
                {
                    positions.insert((hwnd.0 as usize, r.top));
                }
            }
        }
        let gone = FindWindowW(sleigh, None).is_err();
        if let (Some(first), Some(last)) = (samples.first(), samples.last()) {
            println!(
                "sleigh {:?} -> {:?}, {:.1} position changes/s, unique={unique}, overlay={overlay}, gone={gone}",
                first,
                last,
                (samples.len() - 1) as f64 / (last.0 - first.0).as_secs_f64()
            );
        }
        println!(
            "moving positions={}, time to sleigh exit={:?}",
            positions.len(),
            start.elapsed()
        );
        sleep(Duration::from_millis(2850));
        // Check a known black client area, away from the taskbar.
        let backdrop = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            None,
            WS_POPUP | WS_VISIBLE | WINDOW_STYLE(0x104), // SS_BLACKRECT | SS_NOTIFY
            100,
            150,
            640,
            400,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        wait();
        SetWindowPos(
            backdrop,
            Some(flakes().or_else(|_| weather()).unwrap()),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
        .unwrap();
        wait();
        UpdateWindow(backdrop).ok().unwrap();
        let dc = GetDC(Some(backdrop));
        PatBlt(dc, 0, 0, 640, 400, BLACKNESS).unwrap();
        ReleaseDC(Some(backdrop), dc);
        wait();
        let point = POINT { x: 300, y: 300 };
        let through = WindowFromPoint(point) == backdrop;
        println!(
            "hit={:?}, expected={:?}, flakes={:?}",
            WindowFromPoint(point),
            backdrop,
            flakes()
        );
        let screen = GetDC(None);
        let copy = CreateCompatibleDC(Some(screen));
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: 640,
                biHeight: -400,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
        let old = SelectObject(copy, bitmap.into());
        let sample = || {
            BitBlt(
                copy,
                0,
                0,
                640,
                400,
                Some(screen),
                100,
                150,
                SRCCOPY | CAPTUREBLT,
            )
            .unwrap();
            GdiFlush().ok().unwrap();
            std::slice::from_raw_parts(bits.cast::<u32>(), 640 * 400)
                .iter()
                .enumerate()
                .filter_map(|(i, p)| (p & 255 > 40).then_some(i))
                .collect::<Vec<_>>()
        };
        let a = sample();
        let mut b = a.clone();
        let start = std::time::Instant::now();
        let mut changes = 0;
        let mut captures = 0;
        while start.elapsed() < Duration::from_secs(2) {
            let next = sample();
            captures += 1;
            if next != b {
                changes += 1;
            }
            b = next;
        }
        println!(
            "captures={captures}, snow changes/sec={:.1}",
            changes as f64 / start.elapsed().as_secs_f64()
        );
        SelectObject(copy, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(copy);
        ReleaseDC(None, screen);
        DestroyWindow(backdrop).unwrap();
        println!(
            "gpu={} through={through} bright={} -> {}",
            flakes().is_ok(),
            a.len(),
            b.len()
        );
        let moving = !a.is_empty() && !b.is_empty() && a != b;
        let snow_on = global() && has_snow_surface();
        toggle_area(5);
        wait();
        let snow_off = weather().is_err() && flakes().is_err();
        toggle_area(5);
        wait();
        let snow_restored = has_snow_surface();
        // Snow spans the whole taskbar. Disable it for the icon-only bounds tests.
        let spans_bar = || {
            layers().into_iter().any(|hwnd| {
                let mut r = RECT::default();
                GetWindowRect(hwnd, &mut r).is_ok()
                    && r.right - r.left == GetSystemMetrics(SM_CXSCREEN)
                    && r.top > GetSystemMetrics(SM_CYSCREEN) / 2
            })
        };
        let accumulated = spans_bar();
        toggle_area(7);
        wait();
        let removed = !spans_bar();
        let before = layers();
        let lost = before[0];
        let mut layer_pid = 0;
        GetWindowThreadProcessId(lost, Some(&mut layer_pid));
        assert_eq!(layer_pid, child.id());
        SendMessageW(lost, WM_CLOSE, None, None);
        for _ in 0..20 {
            wait();
            if layers().len() == before.len() && !layers().contains(&lost) {
                break;
            }
        }
        let visible = layers();
        let recovered = visible.len() == before.len() && !visible.contains(&lost);
        println!("recovered={recovered} layers={}", visible.len());
        // Simulate Explorer rising above the overlay without moving the
        // user's pointer or changing Explorer itself. Measure actual z-order.
        let bar = FindWindowW(w!("Shell_TrayWnd"), None).unwrap();
        let mut bar_rect = RECT::default();
        GetWindowRect(bar, &mut bar_rect).unwrap();
        let cap = visible
            .iter()
            .copied()
            .find(|&h| {
                let mut r = RECT::default();
                GetWindowRect(h, &mut r).is_ok()
                    && r.left >= bar_rect.left
                    && r.left < bar_rect.right
                    && r.bottom > bar_rect.top
                    && r.right - r.left > 100
            })
            .unwrap();
        let mut delays = vec![];
        for _ in 0..8 {
            sleep(Duration::from_millis(35));
            let start = std::time::Instant::now();
            SetWindowPos(
                cap,
                Some(bar),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .unwrap();
            while GetWindow(cap, GW_HWNDPREV).ok() == Some(bar)
                && start.elapsed() < Duration::from_millis(300)
            {
                sleep(Duration::from_millis(1));
            }
            delays.push(start.elapsed());
        }
        println!("taskbar layer recovery: {delays:?}");
        // Simulate a popup covering the first button through a full scan.
        // Dropping that hat would move the left edge of the whole layer.
        let mut stable = false;
        for &layer in &visible {
            let mut before = RECT::default();
            GetWindowRect(layer, &mut before).unwrap();
            if before.right - before.left < 100 || before.bottom - before.top >= 48 {
                continue;
            }
            let popup = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                None,
                WS_POPUP | WS_VISIBLE,
                before.left,
                before.top,
                30,
                30,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            // Explorer can recreate a taskbar surface. Check the cap's
            // location throughout the hover, independent of the HWND.
            stable = (0..32).all(|_| {
                sleep(Duration::from_millis(50));
                layers().into_iter().any(|hwnd| {
                    let mut r = RECT::default();
                    GetWindowRect(hwnd, &mut r).is_ok()
                        && r.left == before.left
                        && r.top == before.top
                })
            });
            DestroyWindow(popup).unwrap();
            break;
        }
        println!("covered button retained={stable}");
        let visible = layers();
        let mut colorful = 0;
        let mut pass = true;
        let dc = GetDC(None);
        for &h in &visible {
            let mut r = RECT::default();
            if GetWindowRect(h, &mut r).is_err() {
                continue;
            }
            println!("layer {r:?}");
            // Sample the first cap of each horizontal taskbar only.
            if r.right - r.left > 100 && r.bottom - r.top < 48 {
                'sample: for y in (r.top + 3..r.bottom).step_by(2) {
                    for x in (r.left + 5..r.left + 28).step_by(2) {
                        let [r, g, b, _] = GetPixel(dc, x, y).0.to_le_bytes();
                        if r.max(g).max(b).saturating_sub(r.min(g).min(b)) > 90 {
                            colorful += 1;
                            pass &= WindowFromPoint(POINT { x, y }) != h;
                            break 'sample;
                        }
                    }
                }
            }
        }
        ReleaseDC(None, dc);
        toggle_area(2);
        toggle_area(3);
        wait();
        let dock = layers();
        let mut r = RECT::default();
        if dock.len() == 1 {
            GetWindowRect(dock[0], &mut r).unwrap();
        }
        println!("dock only {r:?}");
        let only_dock = dock.len() == 1 && r.bottom - r.top > 0 && r.bottom - r.top <= 18;
        toggle_area(4);
        wait();
        let none = layers().is_empty();
        toggle_area(2);
        wait();
        let only_desktop = layers().len() == 1;
        toggle_area(2);
        toggle_area(3);
        wait();
        let only_task = !layers().is_empty() && layers().len() < visible.len();
        toggle_area(2);
        toggle_area(4);
        click();
        wait();
        let cleared = layers().is_empty() && weather().is_err();
        click();
        for _ in 0..24 {
            if layers().len() >= 2 {
                break;
            }
            wait()
        }
        let restored = layers().len();
        SendMessageW(panel, WM_CLOSE, None, None);
        wait();
        let resident = !IsWindowVisible(panel).as_bool()
            && layers().len() >= 2
            && child.try_wait().unwrap().is_none();
        use windows::Win32::UI::Shell::{NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect};
        let icon = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as _,
            hWnd: panel,
            uID: 1,
            ..Default::default()
        };
        let registered = Shell_NotifyIconGetRect(&icon).is_ok();
        SendMessageW(
            panel,
            WM_APP + 1,
            Some(WPARAM(1)),
            Some(LPARAM(WM_LBUTTONUP as _)),
        );
        let reopened = IsWindowVisible(panel).as_bool();
        SendMessageW(panel, WM_CLOSE, None, None);
        SendMessageW(panel, WM_COMMAND, Some(WPARAM(1002)), None);
        assert!(child.wait().unwrap().success());
        let removed_icon = Shell_NotifyIconGetRect(&icon).is_err();
        println!(
            "tray={registered} resident={resident} reopened={reopened} removed={removed_icon}"
        );
        assert!(registered && resident && reopened && removed_icon);
        println!(
            "colored samples={colorful}, pass={pass}, cleared={cleared}, re-enabled={restored}"
        );
        assert!(visible.len() >= 2 && pass && cleared && restored >= 2 && layers().is_empty());
        assert!(icons.iter().all(|&h| h != 0) && icons[0] != icons[1]);
        assert!(unique && overlay && gone && samples.len() > 50);
        assert!(FindWindowW(sleigh, None).is_err());
        assert!(accumulated && removed);
        assert!(colorful > 0);
        assert!(stable);
        assert!(owned && hidden && restored_panel && simultaneous);
        assert!(delays.iter().all(|d| d.as_millis() < 300));
        assert!(positions.len() >= 10);
        assert!(recovered);
        assert!(through && moving);
        assert!(snow_on && snow_off && snow_restored);
        assert!(
            only_dock && none && only_desktop && only_task,
            "dock {only_dock}, none {none}, desktop {only_desktop}, task {only_task}"
        );
    }
}

#[test]
#[ignore = "requires an interactive desktop with a visible bottom taskbar"]
fn skating() {
    unsafe {
        let class = w!("ChristmasHat.Control");
        assert!(
            FindWindowW(class, None).is_err(),
            "close Christmas Hat first"
        );
        let mut child = Command::new(env!("CARGO_BIN_EXE_christmas_hat"))
            .spawn()
            .unwrap();
        let result = std::panic::catch_unwind(|| {
            let wait = || sleep(Duration::from_millis(250));
            let panel = (0..20)
                .find_map(|_| {
                    wait();
                    FindWindowW(class, None).ok()
                })
                .unwrap();
            let mut pid = 0;
            GetWindowThreadProcessId(panel, Some(&mut pid));
            assert_eq!(pid, child.id());
            let click =
                |id| SendMessageW(GetDlgItem(Some(panel), id).unwrap(), BM_CLICK, None, None);
            for id in [1, 2, 4, 5, 6, 1] {
                click(id);
            }
            let penguin = || FindWindowW(w!("ChristmasHat.Penguin"), None);
            let sprite = (0..48)
                .find_map(|_| {
                    wait();
                    penguin().ok()
                })
                .unwrap();
            assert!(IsWindowVisible(sprite).as_bool());
            assert_eq!(
                SendMessageW(sprite, WM_NCHITTEST, None, None).0,
                HTTRANSPARENT as isize
            );
            let position = || {
                let mut r = RECT::default();
                GetWindowRect(sprite, &mut r).unwrap();
                r.left
            };
            let x = position();
            wait();
            assert_ne!(position(), x);
            for id in [8, 7, 3] {
                click(id);
                wait();
                assert!(penguin().is_err());
                click(id);
                wait();
                assert!(penguin().is_ok());
            }
            click(1);
            wait();
            assert!(penguin().is_err());
        });
        let _ = child.kill();
        let _ = child.wait();
        result.unwrap();
    }
}
