use crate::{
    art::{Hat, ScreenRect},
    fit,
    i18n::{Msg as M, t},
    macos::ffi,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HostKind {
    Desktop,
    Dock,
    MenuBar,
}

impl HostKind {
    pub fn level_kind(self) -> i32 {
        match self {
            Self::Desktop => 0,
            Self::Dock => 1,
            Self::MenuBar => 2,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub host: HostKind,
    pub hats: Vec<Hat>,
}

#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub desktop: Vec<Hat>,
    pub dock: Vec<Hat>,
    pub menubar: Vec<Hat>,
    pub failed: [bool; 3],
    pub ax_trusted: bool,
    pub dock_bar: Option<ScreenRect>,
    pub dock_autohide: bool,
}

impl Frame {
    pub fn keep_hovered(&mut self, previous: &Frame) {
        if let Some(bar) = previous.dock_bar {
            let hovered = unsafe { ffi::ch_cursor_in_rect(bar.left, bar.top, bar.right, bar.bottom) };
            if hovered && self.dock.len() < previous.dock.len() && !previous.dock.is_empty() {
                self.dock = previous.dock.clone();
                if self.dock_bar.is_none() {
                    self.dock_bar = previous.dock_bar;
                }
            }
        }
    }

    pub fn select(&self, selected: [bool; 3]) -> (Vec<Group>, String) {
        let mut groups = Vec::new();
        let mut labels = Vec::new();
        let entries = [
            (0, HostKind::Desktop, t(M::Desktop), &self.desktop),
            (1, HostKind::Dock, t(M::Dock), &self.dock),
            (2, HostKind::MenuBar, t(M::MenuBar), &self.menubar),
        ];
        for (i, host, name, hats) in entries {
            if !selected[i] {
                continue;
            }
            if !hats.is_empty() {
                groups.push(Group {
                    host,
                    hats: hats.clone(),
                });
            }
            labels.push(if self.failed[i] {
                format!("{name} {}", t(M::Unavailable))
            } else {
                format!("{name} {}", hats.len())
            });
        }
        (groups, labels.join("   ·   "))
    }
}

pub fn screens() -> Vec<(ScreenRect, f32)> {
    let mut raw = [ffi::ChRect::default(); 32];
    let n = unsafe { ffi::ch_get_screens(raw.as_mut_ptr(), raw.len() as i32) };
    (0..n.max(0) as usize)
        .map(|i| {
            let r = raw[i];
            (
                ScreenRect {
                    left: r.left,
                    top: r.top,
                    right: r.right,
                    bottom: r.bottom,
                },
                r.scale.max(1.0),
            )
        })
        .collect()
}

fn menubar_hat(item: &ffi::ChIconItem) -> Option<Hat> {
    let (x, y, w, h) = (item.x, item.y, item.width, item.height);
    if w < 12 || h < 14 {
        return None;
    }
    // Wide status items (e.g. lyrics, network monitor, clock) usually have an icon near the left.
    let cx = if w > 52 { x + 16 } else { x + w / 2 };
    let cy = y + h / 2;
    let icon_size = 16;
    let width = 14;
    Some(Hat {
        x: cx - width / 2,
        y: (cy - icon_size / 2 - width / 3).max(item.screen_top),
        width,
        tilt: 0.,
    })
}

pub fn scan(cache: &mut fit::Cache) -> Frame {
    let mut frame = Frame {
        ax_trusted: unsafe { ffi::ch_ax_is_trusted(false) },
        ..Default::default()
    };
    let previous = std::mem::take(cache);

    // 1. Desktop icons via Finder AX
    let mut items = vec![ffi::ChIconItem::default(); 512];
    let mut status = 0;
    let n = unsafe { ffi::ch_scan_desktop_icons(items.as_mut_ptr(), items.len() as i32, &mut status) };
    if status != 0 {
        frame.failed[0] = true;
    } else {
        for item in &items[..n.max(0) as usize] {
            let size = item.width.min(item.height).clamp(16, 256);
            let crown = cache.lookup(&previous, item.path_str(), ffi::load_icon_32);
            frame
                .desktop
                .push(Hat::fit(item.x, item.y, size, crown, item.screen_top));
        }
    }

    // 2. Dock icons via Dock AX
    let mut dock_bar = ffi::ChRect::default();
    let mut autohide = false;
    let mut dock_status = 0;
    let n = unsafe {
        ffi::ch_scan_dock_icons(
            items.as_mut_ptr(),
            items.len() as i32,
            &mut dock_bar,
            &mut autohide,
            &mut dock_status,
        )
    };
    frame.dock_autohide = autohide;
    if dock_bar.right > dock_bar.left && dock_bar.bottom > dock_bar.top {
        frame.dock_bar = Some(ScreenRect {
            left: dock_bar.left,
            top: dock_bar.top,
            right: dock_bar.right,
            bottom: dock_bar.bottom,
        });
    }
    if dock_status != 0 {
        frame.failed[1] = true;
    } else {
        for item in &items[..n.max(0) as usize] {
            let size = item.width.min(item.height).clamp(16, 256);
            let crown = cache.lookup(&previous, item.path_str(), ffi::load_icon_32);
            let hat = Hat::fit(item.x, item.y, size, crown, item.screen_top);
            if !frame.dock.contains(&hat) {
                frame.dock.push(hat);
            }
        }
    }

    // 3. Menu bar extras via CGWindowList (works even without Accessibility!)
    let n = unsafe { ffi::ch_scan_menubar_icons(items.as_mut_ptr(), items.len() as i32) };
    for item in &items[..n.max(0) as usize] {
        if let Some(hat) = menubar_hat(item)
            && !frame.menubar.contains(&hat)
        {
            frame.menubar.push(hat);
        }
    }

    frame
}
