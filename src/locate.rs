use super::*;
use windows::Win32::{System::SystemServices::SFGAO_HIDDEN, UI::Controls::LVM_ISITEMVISIBLE};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hat {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub tilt: f32,
}
impl Hat {
    pub fn height(self) -> i32 {
        self.width * 3 / 4
    }
    fn on_icon(x: i32, y: i32, size: i32, crown: fit::Crown) -> Self {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        unsafe {
            let m = MonitorFromPoint(
                POINT {
                    x: x.saturating_add(size / 2),
                    y: y.saturating_add(size / 2),
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let _ = GetMonitorInfoW(m, &mut info);
        }
        Self::fit(x, y, size, crown, info.rcMonitor.top)
    }
    fn fit(x: i32, y: i32, size: i32, crown: fit::Crown, screen_top: i32) -> Self {
        let side = size as f32;
        let cx = x as f32 + crown.center * side;
        let brim = y as f32 + (crown.top + 0.09) * side;
        let desired = side * (0.44 + 0.55 * crown.span);
        // Shrink gradually where the monitor leaves little room above the icon.
        let available = ((brim - screen_top as f32) / 0.5625).max(side * 0.61);
        let width = desired.min(available).round().max(12.) as i32;
        Self {
            x: (cx - width as f32 * 0.5).round() as i32,
            y: ((brim - (width * 3 / 4) as f32 * 0.75).round() as i32).max(screen_top),
            width,
            tilt: crown.tilt,
        }
    }
}
#[derive(Clone)]
pub struct Group {
    pub host: isize,
    pub hats: Vec<Hat>,
}

unsafe fn child(w: HWND, class: PCWSTR) -> Result<HWND> {
    FindWindowExW(Some(w), None, class, None)
}

unsafe fn desktop(cache: &mut fit::Cache) -> Result<Group> {
    // An empty view is valid, including when every item was filtered out.
    shell_desktop(cache).or_else(|_| accessible_desktop())
}

unsafe fn on_screen(x: i32, y: i32, size: i32) -> bool {
    let center = POINT {
        x: x.saturating_add(size / 2),
        y: y.saturating_add(size / 2),
    };
    !MonitorFromPoint(center, MONITOR_DEFAULTTONULL).is_invalid()
}

// Explorer can host the desktop view under either Progman or WorkerW.
// Read screen coordinates directly if the shell view cannot supply positions.
unsafe fn accessible_desktop() -> Result<Group> {
    for class in [w!("Progman"), w!("WorkerW")] {
        let mut prev = None;
        while let Ok(host) = FindWindowExW(None, prev, class, None) {
            prev = Some(host);
            let Ok(list) = child(host, w!("SHELLDLL_DefView"))
                .and_then(|view| child(view, w!("SysListView32")))
            else {
                continue;
            };
            let mut group = Group {
                host: host.0 as _,
                hats: vec![],
            };
            if !IsWindowVisible(list).as_bool() {
                return Ok(group);
            }
            let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let root = ui.ElementFromHandle(list)?;
            let cache = ui.CreateCacheRequest()?;
            for prop in [
                UIA_ControlTypePropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsOffscreenPropertyId,
            ] {
                cache.AddProperty(prop)?;
            }
            let items =
                root.FindAllBuildCache(TreeScope_Children, &ui.CreateTrueCondition()?, &cache)?;
            let default_size = 48 * GetDpiForWindow(list).max(96) as i32 / 96;
            for i in 0..items.Length()? {
                let Ok(item) = items.GetElement(i) else {
                    continue;
                };
                if item.CachedControlType().ok() != Some(UIA_ListItemControlTypeId)
                    || item.CachedIsOffscreen().is_ok_and(|v| v.as_bool())
                {
                    continue;
                }
                let Ok(r) = item.CachedBoundingRectangle() else {
                    continue;
                };
                let size = default_size.min(r.right - r.left).min(r.bottom - r.top);
                let x = r.left + (r.right - r.left - size) / 2;
                if size >= 16 && on_screen(x, r.top, size) {
                    group
                        .hats
                        .push(Hat::on_icon(x, r.top, size, fit::Crown::default()));
                }
            }
            return Ok(group);
        }
    }
    Err(Error::from(ERROR_NOT_FOUND.to_hresult()))
}

fn desktop_position(origin: POINT, pt: POINT, attributes: u32) -> Option<(i32, i32)> {
    if attributes & SFGAO_HIDDEN.0 != 0 {
        return None;
    }
    Some((origin.x.checked_add(pt.x)?, origin.y.checked_add(pt.y)?))
}

unsafe fn shell_desktop(cache: &mut fit::Cache) -> Result<Group> {
    let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
    let empty = VARIANT::default();
    let sp: IServiceProvider = shell
        .FindWindowSW(&empty, &empty, SWC_DESKTOP, &mut 0, SWFO_NEEDDISPATCH)?
        .cast()?;
    let browser: IShellBrowser = sp.QueryService(&SID_STopLevelBrowser)?;
    let active = browser.QueryActiveShellView()?;
    let view: IFolderView2 = active.cast()?;
    let list = child(active.GetWindow()?, w!("SysListView32"))?;
    let mut group = Group {
        host: GetAncestor(list, GA_ROOT).0 as _,
        hats: vec![],
    };
    if !IsWindowVisible(list).as_bool() {
        return Ok(group);
    }
    let mut size = 0;
    view.GetViewModeAndIconSize(&mut FOLDERVIEWMODE::default(), &mut size)?;
    let size = size.clamp(16, 256);
    let folder = view.GetFolder::<IShellFolder>().ok();
    let mut origin = POINT::default();
    ClientToScreen(list, &mut origin).ok()?;
    let previous = std::mem::take(cache);
    for i in 0..view.ItemCount(SVGIO_ALLVIEW)? {
        if SendMessageW(list, LVM_ISITEMVISIBLE, Some(WPARAM(i as usize)), None).0 == 0 {
            continue;
        }
        let Ok(p) = view.Item(i) else { continue };
        let attributes = folder
            .as_ref()
            .and_then(|f| {
                let mut flags = SFGAO_HIDDEN.0;
                f.GetAttributesOf(&[p], &mut flags).ok()?;
                Some(flags)
            })
            .unwrap_or_default();
        if let Ok(pt) = view.GetItemPosition(p)
            && let Some((x, y)) = desktop_position(origin, pt, attributes)
            && on_screen(x, y, size)
        {
            let crown = cache.lookup(&previous, p);
            group.hats.push(Hat::on_icon(x, y, size, crown));
        }
        CoTaskMemFree(Some(p.cast()));
    }
    Ok(group)
}

fn own_button(name: &str, exe: &str) -> bool {
    // Explorer appends a localized running-window count to grouped buttons.
    i18n::titles()
        .into_iter()
        .chain([exe, exe.strip_suffix(".exe").unwrap_or(exe)])
        .any(|base| {
            if base.is_empty()
                || !name
                    .get(..base.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(base))
            {
                return false;
            }
            let suffix = &name[base.len()..];
            suffix.is_empty()
                || suffix
                    .strip_prefix(" - ")
                    .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()))
        })
}

unsafe fn task(tray: HWND, dock: bool) -> Result<Group> {
    let mut group = Group {
        host: tray.0 as _,
        hats: vec![],
    };
    if !IsWindowVisible(tray).as_bool() {
        return Ok(group);
    }
    let mut bounds = RECT::default();
    GetWindowRect(tray, &mut bounds)?;
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromWindow(tray, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
    let m = info.rcMonitor;
    if bounds.right.min(m.right) - bounds.left.max(m.left) < 8
        || bounds.bottom.min(m.bottom) - bounds.top.max(m.top) < 8
    {
        return Ok(group);
    }
    let list = if dock {
        let notify = child(tray, w!("TrayNotifyWnd"))?;
        child(child(notify, w!("SysPager"))?, w!("ToolbarWindow32"))?
    } else {
        let bar = child(tray, w!("ReBarWindow32")).unwrap_or(tray);
        let sw = child(bar, w!("MSTaskSwWClass"))
            .or_else(|_| child(bar, w!("WorkerW")))
            .unwrap_or(bar);
        child(sw, w!("MSTaskListWClass"))?
    };
    if !IsWindowVisible(list).as_bool() {
        return Ok(group);
    }
    let mut area = RECT::default();
    GetWindowRect(list, &mut area)?;
    // Clip to the actual Explorer parents. A point hit test also sees tooltips,
    // flyouts and previews, none of which remove the underlying button.
    let mut parent = GetAncestor(list, GA_PARENT);
    while !parent.is_invalid() {
        let mut clip = RECT::default();
        GetWindowRect(parent, &mut clip)?;
        area.left = area.left.max(clip.left);
        area.top = area.top.max(clip.top);
        area.right = area.right.min(clip.right);
        area.bottom = area.bottom.min(clip.bottom);
        if parent == tray {
            break;
        }
        parent = GetAncestor(parent, GA_PARENT);
    }
    let exe = exe_name();
    let mut raw = std::ptr::null_mut();
    AccessibleObjectFromWindow(list, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut raw)?;
    let acc = IAccessible::from_raw(raw);
    let dpi = GetDpiForWindow(tray).max(96) as i32;
    let horizontal = bounds.right - bounds.left > bounds.bottom - bounds.top;
    for i in 1..=acc.accChildCount()? {
        let id = VARIANT::from(i);
        let Some(state) = acc
            .get_accState(&id)
            .ok()
            .and_then(|s| i32::try_from(&s).ok())
        else {
            continue;
        };
        let Some(role) = acc
            .get_accRole(&id)
            .ok()
            .and_then(|r| i32::try_from(&r).ok())
        else {
            continue;
        };
        if !visible_button(state as u32, role as u32) {
            continue;
        }
        let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
        if acc
            .accLocation(&mut x, &mut y, &mut w, &mut h, &id)
            .is_err()
            || w < 10
            || h < 10
        {
            continue;
        }
        if !dock
            && acc
                .get_accName(&id)
                .is_ok_and(|name| own_button(&name.to_string(), &exe))
        {
            continue;
        }
        add_button(
            &mut group,
            dock,
            RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            },
            area,
            horizontal,
            dpi,
        );
    }
    Ok(group)
}

fn exe_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

fn add_button(group: &mut Group, dock: bool, rect: RECT, area: RECT, horizontal: bool, dpi: i32) {
    let (x, y) = (rect.left, rect.top);
    let (w, h) = (rect.right - x, rect.bottom - y);
    if w < 10 || h < 10 {
        return;
    }
    let size = if dock || h * 96 < 36 * dpi { 16 } else { 24 } * dpi / 96;
    let cx = if !dock && horizontal && w > 65 * dpi / 96 {
        x + size / 2 + 10 * dpi / 96
    } else {
        x + w / 2
    };
    if cx < area.left || cx >= area.right || y + h / 2 < area.top || y + h / 2 >= area.bottom {
        return;
    }
    let cy = y + h / 2;
    let hat = if dock {
        let width = 12 * dpi / 96;
        Hat {
            x: cx - width / 2,
            tilt: 0.,
            y: (cy - size / 2 - width / 3).max(area.top),
            width,
        }
    } else {
        Hat::on_icon(
            cx - size / 2,
            y + (h - size) / 2,
            size,
            fit::Crown::default(),
        )
    };
    if !group.hats.contains(&hat) {
        group.hats.push(hat)
    }
}

// XAML task buttons and notification icons share a UI Automation subtree.
// Query once per taskbar and use cached properties to avoid per-icon RPCs.
fn button_kind(class: &str, id: &str) -> Option<bool> {
    if matches!(
        class,
        "Taskbar.TaskListButtonAutomationPeer" | "Taskbar.TaskListButton"
    ) || id.starts_with("Appid: ")
    {
        Some(false)
    } else if class == "SystemTray.NotifyIconView" || id == "NotifyItemIcon" {
        Some(true)
    } else {
        None
    }
}

unsafe fn modern_task(tray: HWND) -> Result<[Group; 2]> {
    let mut groups = std::array::from_fn(|_| Group {
        host: tray.0 as _,
        hats: vec![],
    });
    let mut bounds = RECT::default();
    GetWindowRect(tray, &mut bounds)?;
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    GetMonitorInfoW(MonitorFromWindow(tray, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
    let mut area = RECT::default();
    if !IsWindowVisible(tray).as_bool()
        || !IntersectRect(&mut area, &bounds, &info.rcMonitor).as_bool()
        || area.bottom - area.top < 8
        || area.right - area.left < 8
    {
        return Ok(groups);
    }
    let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
    let root = ui.ElementFromHandle(tray)?;
    let cache = ui.CreateCacheRequest()?;
    for property in [
        UIA_ClassNamePropertyId,
        UIA_AutomationIdPropertyId,
        UIA_BoundingRectanglePropertyId,
        UIA_IsOffscreenPropertyId,
        UIA_NamePropertyId,
    ] {
        cache.AddProperty(property)?;
    }
    let nodes =
        root.FindAllBuildCache(TreeScope_Descendants, &ui.CreateTrueCondition()?, &cache)?;
    let exe = exe_name();
    let dpi = GetDpiForWindow(tray).max(96) as i32;
    for i in 0..nodes.Length()? {
        let Ok(node) = nodes.GetElement(i) else {
            continue;
        };
        let class = node.CachedClassName().unwrap_or_default().to_string();
        let id = node.CachedAutomationId().unwrap_or_default().to_string();
        let Some(dock) = button_kind(&class, &id) else {
            continue;
        };
        if node.CachedIsOffscreen().is_ok_and(|v| v.as_bool())
            || (!dock
                && node
                    .CachedName()
                    .is_ok_and(|name| own_button(&name.to_string(), &exe)))
        {
            continue;
        }
        if let Ok(rect) = node.CachedBoundingRectangle() {
            add_button(&mut groups[dock as usize], dock, rect, area, true, dpi);
        }
    }
    Ok(groups)
}

fn visible_button(state: u32, role: u32) -> bool {
    // MSAA STATE_SYSTEM_INVISIBLE and STATE_SYSTEM_OFFSCREEN.
    state & (0x8000 | 0x10000) == 0
        && matches!(role, ROLE_SYSTEM_PUSHBUTTON | ROLE_SYSTEM_BUTTONMENU)
}

#[derive(Default)]
pub struct Frame {
    areas: [Vec<Group>; 3],
    failed: [bool; 3],
}
impl Frame {
    // Hover previews sometimes hide buttons from MSAA/UIA until mouse exit.
    pub unsafe fn keep_hovered(&mut self, previous: &Frame) {
        let mut cursor = POINT::default();
        if GetCursorPos(&mut cursor).is_err() {
            return;
        }
        for i in 1..=2 {
            for old in &previous.areas[i] {
                let host = HWND(old.host as _);
                let mut r = RECT::default();
                if old.hats.is_empty()
                    || !IsWindowVisible(host).as_bool()
                    || GetWindowRect(host, &mut r).is_err()
                    || !PtInRect(&r, cursor).as_bool()
                    || r.right - r.left < 8
                    || r.bottom - r.top < 8
                {
                    continue;
                }
                self.retain_missing(i, old);
            }
        }
    }
    fn retain_missing(&mut self, index: usize, old: &Group) {
        match self.areas[index].iter_mut().find(|g| g.host == old.host) {
            Some(new) if new.hats.len() < old.hats.len() => new.clone_from(old),
            None if self.failed[index] => self.areas[index].push(old.clone()),
            _ => {}
        }
    }
    pub fn desktop_host(&self) -> Option<isize> {
        self.areas[0].first().map(|g| g.host)
    }
    fn add(&mut self, index: usize, result: Result<Group>) {
        match result {
            Ok(g) => self.areas[index].push(g),
            Err(_) => self.failed[index] = true,
        }
    }
    pub fn select(&self, selected: [bool; 3]) -> (Vec<Group>, String) {
        let mut out = HashMap::new();
        let mut labels = Vec::new();
        for (i, name) in [t(M::Desktop), t(M::Taskbar), t(M::Tray)]
            .iter()
            .enumerate()
        {
            if !selected[i] {
                continue;
            }
            let mut n = 0;
            for g in &self.areas[i] {
                n += g.hats.len();
                // Task buttons and notification icons share one Explorer window.
                out.entry(g.host)
                    .or_insert_with(|| Group {
                        host: g.host,
                        hats: vec![],
                    })
                    .hats
                    .extend_from_slice(&g.hats);
            }
            labels.push(if self.failed[i] {
                format!("{name} {}", t(M::Unavailable))
            } else {
                format!("{name} {n}")
            });
        }
        (out.into_values().collect(), labels.join("   ·   "))
    }
}
pub unsafe fn scan(cache: &mut fit::Cache) -> Frame {
    let mut frame = Frame::default();
    frame.add(0, desktop(cache));
    for (index, class) in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")]
        .into_iter()
        .enumerate()
    {
        let mut prev = None;
        while let Ok(tray) = FindWindowExW(None, prev, class, None) {
            prev = Some(tray);
            let mut apps = task(tray, false);
            let mut icons = (index == 0).then(|| task(tray, true));
            let missing = |r: &Result<Group>| !r.as_ref().is_ok_and(|g| !g.hats.is_empty());
            if (missing(&apps) || icons.as_ref().is_some_and(missing))
                && let Ok([buttons, notify]) = modern_task(tray)
            {
                if missing(&apps) && !buttons.hats.is_empty() {
                    apps = Ok(buttons);
                }
                if icons.as_ref().is_some_and(missing) && !notify.hats.is_empty() {
                    icons = Some(Ok(notify));
                }
            }
            frame.add(1, apps);
            if let Some(icons) = icons {
                frame.add(2, icons);
            }
        }
    }
    frame
}

#[test]
fn xaml_buttons() {
    assert_eq!(
        button_kind("Taskbar.TaskListButtonAutomationPeer", ""),
        Some(false)
    );
    assert_eq!(button_kind("Button", "Appid: example"), Some(false));
    assert_eq!(button_kind("SystemTray.NotifyIconView", ""), Some(true));
    assert_eq!(button_kind("Button", "NotifyItemIcon"), Some(true));
    assert_eq!(
        button_kind("SystemTray.OmniButton", "NotificationCenterButton"),
        None
    );
    let mut group = Group {
        host: 0,
        hats: vec![],
    };
    let area = RECT {
        left: 0,
        top: 1000,
        right: 1920,
        bottom: 1080,
    };
    for left in [100, 100, 2000] {
        add_button(
            &mut group,
            true,
            RECT {
                left,
                right: left + 40,
                ..area
            },
            area,
            true,
            144,
        );
    }
    assert_eq!(group.hats.len(), 1);
    assert_eq!(group.hats[0].width, 18);
}

#[test]
#[ignore = "requires an interactive Explorer desktop with icons"]
fn accessibility_check() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let icons = accessible_desktop().unwrap();
        let tray = FindWindowW(w!("Shell_TrayWnd"), None).unwrap();
        let [apps, notify] = modern_task(tray).unwrap();
        println!(
            "UIA desktop={} apps={} tray={}",
            icons.hats.len(),
            apps.hats.len(),
            notify.hats.len()
        );
        println!("{}", scan(&mut fit::Cache::default()).select([true; 3]).1);
        assert!(!icons.hats.is_empty());
        CoUninitialize();
    }
}

#[test]
fn skip_hidden_desktop_items_but_keep_left_monitor() {
    let origin = POINT { x: -1920, y: 0 };
    let pt = POINT { x: 100, y: 20 };
    assert_eq!(desktop_position(origin, pt, SFGAO_HIDDEN.0 | 1), None);
    assert_eq!(desktop_position(origin, pt, 1), Some((-1820, 20)));
}

#[test]
fn skip_hidden_and_overflow() {
    assert!(visible_button(0x40100008, ROLE_SYSTEM_PUSHBUTTON));
    assert!(visible_button(0x40100000, ROLE_SYSTEM_BUTTONMENU));
    assert!(!visible_button(0x40108000, ROLE_SYSTEM_BUTTONMENU));
    assert!(!visible_button(0x10000, ROLE_SYSTEM_PUSHBUTTON));
    assert!(!visible_button(0, 59));
}

#[test]
fn exclude_only_own_task_button() {
    let exe = "christmas_hat.exe";
    assert!(own_button("christmas_hat.exe - 1 个运行窗口", exe));
    assert!(own_button("Christmas_Hat.EXE - 2 running windows", exe));
    for title in i18n::titles() {
        assert!(own_button(title, exe));
    }
    assert!(own_button("我的帽子.exe - 1 个运行窗口", "我的帽子.exe"));
    assert!(!own_button("christmas_hat - Visual Studio Code", exe));
    assert!(!own_button("christmas_hat.exe.bak", exe));
    assert!(!own_button("圣诞帽教程", exe));
}

#[test]
fn fits_near_monitor_top() {
    let crown = fit::Crown::default();
    let mut last = 0;
    for gap in 0..50 {
        let h = Hat::fit(-200, -900 + gap, 48, crown, -900);
        assert!(h.y >= -900);
        assert!(h.width >= last && h.width <= 44);
        assert!((h.x + h.width / 2 + 176).abs() <= 1);
        last = h.width;
    }
}

#[test]
#[ignore = "requires desktop icons in Explorer"]
fn desktop_fit_check() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let mut cache = fit::Cache::default();
        let group = desktop(&mut cache).unwrap();
        let fitted = cache.measured();
        println!("icons={} measured={fitted}", group.hats.len());
        assert!(fitted > 0, "no measurable desktop icons");
        assert_eq!(group.hats, desktop(&mut cache).unwrap().hats);
        CoUninitialize();
    }
}

#[test]
fn hover_preserves_only_missing_buttons() {
    let hat = Hat {
        x: 100,
        y: 200,
        width: 24,
        tilt: 0.,
    };
    let old = Group {
        host: 1,
        hats: vec![hat],
    };
    let mut frame = Frame::default();
    frame.add(
        1,
        Ok(Group {
            host: 1,
            hats: vec![],
        }),
    );
    frame.add(
        1,
        Ok(Group {
            host: 2,
            hats: vec![],
        }),
    );
    frame.retain_missing(1, &old);
    assert_eq!(frame.areas[1][0].hats, old.hats);
    assert!(frame.areas[1][1].hats.is_empty());
    frame.failed[2] = true;
    frame.retain_missing(2, &old);
    assert_eq!(frame.areas[2][0].hats, old.hats);
}
