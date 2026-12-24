use std::ffi::{CStr, CString, c_char, c_void};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ChRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub scale: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ChIconItem {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub screen_top: i32,
    pub path: [c_char; 512],
}

impl Default for ChIconItem {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            screen_top: 0,
            path: [0; 512],
        }
    }
}

impl ChIconItem {
    pub fn path_str(&self) -> &str {
        unsafe { CStr::from_ptr(self.path.as_ptr()) }
            .to_str()
            .unwrap_or("")
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ChFlakeSpec {
    pub x: f32,
    pub y: f32,
    pub depth: f32,
    pub phase: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ChSnowScreen {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub clip_begin: f64,
    pub clip_end: f64,
    pub flake_offset: i32,
    pub flake_count: i32,
}

#[repr(C)]
pub struct ChPanelStrings {
    pub title: *const c_char,
    pub subtitle: *const c_char,
    pub switch_lang: *const c_char,
    pub areas: *const c_char,
    pub effects: *const c_char,
    pub icons: *const c_char,
    pub dock: *const c_char,
    pub menubar: *const c_char,
    pub santa: *const c_char,
    pub snow: *const c_char,
    pub drift: *const c_char,
    pub penguin: *const c_char,
    pub background: *const c_char,
    pub hint: *const c_char,
    pub version: *const c_char,
    pub github: *const c_char,
    pub about: *const c_char,
    pub start_label: *const c_char,
    pub pause_label: *const c_char,
    pub open_panel: *const c_char,
    pub exit_app: *const c_char,
    pub tray_tip: *const c_char,
    pub grant_ax: *const c_char,
    pub ax_granted: *const c_char,
}

pub type ChActionCallback = extern "C" fn(action_id: i32, value: i32);
pub type ChTickCallback = extern "C" fn();

unsafe extern "C" {
    pub fn ch_app_init(
        panel_png: *const u8,
        panel_len: usize,
        tray_png: *const u8,
        tray_len: usize,
        app_icon_png: *const u8,
        app_icon_len: usize,
    );
    pub fn ch_panel_set_strings(s: *const ChPanelStrings);
    pub fn ch_panel_set_status(status: *const c_char);
    pub fn ch_panel_set_running(running: bool);
    pub fn ch_panel_set_ax_granted(granted: bool);
    pub fn ch_panel_show();
    pub fn ch_set_fast_timer(fast: bool);
    pub fn ch_open_url(url: *const c_char);
    pub fn ch_show_about(
        window_title: *const c_char,
        app_title: *const c_char,
        author_line: *const c_char,
        port_line: *const c_char,
        bili_label: *const c_char,
        bili_url: *const c_char,
        license_text: *const c_char,
        close_label: *const c_char,
    );
    pub fn ch_app_run(on_action: ChActionCallback, on_tick: ChTickCallback);

    pub fn ch_overlay_create(level_kind: i32) -> *mut c_void;
    pub fn ch_overlay_set_level(handle: *mut c_void, level_kind: i32);
    pub fn ch_overlay_submit(
        handle: *mut c_void,
        left: i32,
        top: i32,
        width_pt: i32,
        height_pt: i32,
        bgra: *const u8,
        px_width: i32,
        px_height: i32,
        scale: f32,
    );
    pub fn ch_overlay_destroy(handle: *mut c_void);

    pub fn ch_snow_create(
        bounds_left: i32,
        bounds_top: i32,
        bounds_width: i32,
        bounds_height: i32,
        screens: *const ChSnowScreen,
        screen_count: i32,
        flakes: *const ChFlakeSpec,
        now_time: f64,
        delivery: bool,
    ) -> *mut c_void;
    pub fn ch_snow_destroy(handle: *mut c_void);

    pub fn ch_get_screens(out: *mut ChRect, max_count: i32) -> i32;
    pub fn ch_ax_is_trusted(prompt: bool) -> bool;
    pub fn ch_open_accessibility_settings();
    pub fn ch_cursor_in_rect(left: i32, top: i32, right: i32, bottom: i32) -> bool;
    pub fn ch_scan_desktop_icons(
        out: *mut ChIconItem,
        max_count: i32,
        out_status: *mut i32,
    ) -> i32;
    pub fn ch_scan_dock_icons(
        out: *mut ChIconItem,
        max_count: i32,
        out_dock_bar: *mut ChRect,
        out_autohide: *mut bool,
        out_status: *mut i32,
    ) -> i32;
    pub fn ch_scan_menubar_icons(out: *mut ChIconItem, max_count: i32) -> i32;
    pub fn ch_load_icon_32(path: *const c_char, out_pixels: *mut u32) -> bool;
}

pub fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_else(|_| CString::new("").unwrap())
}

pub fn load_icon_32(path: &str) -> Option<[u32; 32 * 32]> {
    let c = CString::new(path).ok()?;
    let mut pixels = [0u32; 32 * 32];
    let ok = unsafe { ch_load_icon_32(c.as_ptr(), pixels.as_mut_ptr()) };
    ok.then_some(pixels)
}
