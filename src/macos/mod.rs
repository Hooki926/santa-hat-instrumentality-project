mod ffi;
mod locate;
mod paint;

use crate::{
    art::{ScreenRect, intro_end},
    effects, fit,
    i18n::{self, Msg as M, t},
};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::RandomState,
    sync::mpsc,
    time::{Duration, Instant},
};

const AUTHOR: &str = "别小枝";
const GITHUB: &str = "https://github.com/Hooki926/santa-hat-instrumentality-project";
const BILIBILI: &str = "https://space.bilibili.com/56322976";

struct App {
    selected: [bool; 3], // [desktop, dock, menubar]
    snow: bool,
    santa: bool,
    drift: bool,
    penguin: bool,
    delivery: bool,
    ax_trusted: bool,
    clock: effects::Clock,
    epoch: Option<Instant>,
    seed: RandomState,
    screens: Vec<(ScreenRect, f32)>,
    latest: Option<locate::Frame>,
    groups: Vec<locate::Group>,
    hat_layers: HashMap<locate::HostKind, paint::HatLayer>,
    snowbank: Option<paint::SnowbankLayer>,
    sleigh: Option<paint::SleighLayer>,
    penguin_layer: Option<paint::PenguinLayer>,
    weather: Option<paint::WeatherLayer>,
    rx: Option<mpsc::Receiver<locate::Frame>>,
    status: String,
    last_displayed_status: String,
}

impl Default for App {
    fn default() -> Self {
        Self {
            selected: [true, true, true],
            snow: true,
            santa: true,
            drift: true,
            penguin: true,
            delivery: true,
            ax_trusted: false,
            clock: effects::Clock::default(),
            epoch: None,
            seed: RandomState::new(),
            screens: Vec::new(),
            latest: None,
            groups: Vec::new(),
            hat_layers: HashMap::new(),
            snowbank: None,
            sleigh: None,
            penguin_layer: None,
            weather: None,
            rx: None,
            status: String::new(),
            last_displayed_status: String::new(),
        }
    }
}

thread_local! {
    static APP: RefCell<App> = RefCell::new(App::default());
}

fn spawn_worker() -> mpsc::Receiver<locate::Frame> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let mut cache = fit::Cache::default();
        loop {
            let frame = locate::scan(&mut cache);
            if tx.send(frame).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(950));
        }
    });
    rx
}

impl App {
    fn screen_rects(&self) -> Vec<ScreenRect> {
        self.screens.iter().map(|&(r, _)| r).collect()
    }

    fn end(&self) -> f64 {
        intro_end(self.delivery, &self.screen_rects()) as f64
    }

    fn advance(&mut self) {
        let now = Instant::now();
        if self.delivery {
            self.clock.seconds = self.epoch.get_or_insert(now).elapsed().as_secs_f64();
        } else {
            self.clock.tick(now);
        }
    }

    fn active_bars(&self) -> Vec<(ScreenRect, f32)> {
        if !(self.selected[1] && self.drift) || self.screens.is_empty() {
            return vec![];
        }
        // If Dock is visible and not auto-hidden, place snow right on top of the Dock.
        if let Some(frame) = &self.latest
            && !frame.dock_autohide
            && let Some(bar) = frame.dock_bar
        {
            let bscale = self
                .screens
                .iter()
                .find(|(r, _)| r.intersect(bar).is_some())
                .map_or(1.0, |&(_, s)| s);
            return vec![(bar, bscale)];
        }
        // Fallback (e.g. auto-hidden Dock or side Dock): span the bottom edge of each screen.
        self.screens
            .iter()
            .map(|&(r, scale)| {
                (
                    ScreenRect {
                        left: r.left,
                        top: r.bottom - 2,
                        right: r.right,
                        bottom: r.bottom,
                    },
                    scale,
                )
            })
            .collect()
    }

    fn needs_fast_timer(&self) -> bool {
        if self.rx.is_none() {
            return false;
        }
        let falling = self.clock.seconds < self.end();
        let skating = self.penguin_layer.is_some();
        let flying = self.sleigh.is_some();
        falling || skating || flying
    }

    fn start(&mut self) {
        if !self.selected.contains(&true) {
            return;
        }
        self.seed = RandomState::new();
        self.delivery = self.santa;
        self.epoch = None;
        self.clock = effects::Clock::default();
        self.rx = Some(spawn_worker());
        self.status = t(M::Search).into();
        unsafe {
            ffi::ch_panel_set_running(true);
            ffi::ch_set_fast_timer(true);
        }
        self.push_status();
    }

    fn stop(&mut self) {
        self.rx = None;
        self.status.clear();
        self.epoch = None;
        self.clock = effects::Clock::default();
        self.latest = None;
        self.groups.clear();
        self.hat_layers.clear();
        self.snowbank = None;
        self.sleigh = None;
        self.penguin_layer = None;
        self.weather = None;
        unsafe {
            ffi::ch_panel_set_running(false);
            ffi::ch_set_fast_timer(false);
        }
        self.push_status();
    }

    fn displayed_status(&self) -> String {
        if !self.selected.contains(&true) {
            t(M::Choose).into()
        } else if self.rx.is_none() && self.status.is_empty() {
            t(M::Paused).into()
        } else if !self.ax_trusted && (self.selected[0] || self.selected[1]) && self.rx.is_some() {
            if self.status.is_empty() {
                t(M::AccessibilityHint).into()
            } else {
                self.status.clone()
            }
        } else {
            self.status.clone()
        }
    }

    fn push_status(&mut self) {
        let s = self.displayed_status();
        if s != self.last_displayed_status {
            self.last_displayed_status = s.clone();
            let c = ffi::cstr(&s);
            unsafe { ffi::ch_panel_set_status(c.as_ptr()) };
        }
    }

    fn update_from_latest(&mut self) {
        let Some(frame) = self.latest.clone() else {
            return;
        };
        self.screens = locate::screens();
        if self.ax_trusted != frame.ax_trusted {
            self.ax_trusted = frame.ax_trusted;
            unsafe { ffi::ch_panel_set_ax_granted(self.ax_trusted) };
        }
        let (groups, status) = frame.select(self.selected);
        self.groups = groups;
        self.hat_layers
            .retain(|host, _| self.groups.iter().any(|g| g.host == *host));
        self.status = status;
        self.render(true);
        self.push_status();
    }

    fn render(&mut self, refresh: bool) {
        let time = self.clock.seconds;
        let end = self.end();
        let rects = self.screen_rects();

        // 1. Global Snowfall (GPU Core Animation)
        let snow_on = self.selected[0] || self.selected[1] || self.selected[2];
        let snow = self.snow && snow_on && (self.delivery || time >= end);
        if snow && !self.screens.is_empty() {
            self.weather
                .get_or_insert_default()
                .ensure(&self.screens, &self.seed, time, self.delivery);
        } else {
            self.weather = None;
        }

        // 2. Hat layers (Desktop / Dock / MenuBar)
        let decor = paint::Decor {
            delivery: self.delivery,
        };
        for g in &self.groups {
            let layer = self
                .hat_layers
                .entry(g.host)
                .or_insert_with(|| paint::HatLayer::new(g.host));
            if refresh || !layer.settled() {
                layer.update(&g.hats, &self.seed, time, decor, &self.screens);
            }
        }

        // 3. Dock/bottom Snowbank
        let bars = self.active_bars();
        if bars.is_empty() {
            self.snowbank = None;
        } else {
            let growth = (time as f32 / end.max(0.01) as f32).clamp(0., 1.);
            self.snowbank
                .get_or_insert_default()
                .update(&bars, growth, refresh);
        }

        // 4. Skating Penguin + Santa intro toss cue
        let bar_rects: Vec<ScreenRect> = bars.iter().map(|&(r, _)| r).collect();
        let penguin_active =
            self.penguin && !bars.is_empty() && (self.delivery || time >= end);
        let intro = if penguin_active {
            paint::PenguinLayer::compute_intro(&bar_rects, &rects, self.delivery)
        } else {
            None
        };
        if penguin_active {
            self.penguin_layer.get_or_insert_default().update(
                &bars,
                time,
                &self.seed,
                intro,
                end as f32,
            );
        } else {
            self.penguin_layer = None;
        }

        // 5. Santa Sleigh delivery flight
        if self.delivery && !self.screens.is_empty() && time < end {
            let toss = intro.map(|(_, t)| t);
            let still_flying =
                self.sleigh
                    .get_or_insert_default()
                    .update(&self.screens, time as f32, toss);
            if !still_flying {
                self.sleigh = None;
            }
        } else {
            self.sleigh = None;
        }

        unsafe { ffi::ch_set_fast_timer(self.needs_fast_timer()) };
    }

    fn tick(&mut self) {
        // Also poll Accessibility trust state periodically when paused so UI updates immediately.
        if self.rx.is_none() {
            let trusted = unsafe { ffi::ch_ax_is_trusted(false) };
            if trusted != self.ax_trusted {
                self.ax_trusted = trusted;
                unsafe { ffi::ch_panel_set_ax_granted(trusted) };
            }
            return;
        }

        let recv = self.rx.as_ref().map(|rx| rx.try_recv());
        match recv {
            Some(Ok(mut frame)) => {
                if let Some(previous) = &self.latest {
                    frame.keep_hovered(previous);
                }
                self.advance();
                self.latest = Some(frame);
                self.update_from_latest();
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.stop();
                self.status = t(M::Failed).into();
                self.push_status();
            }
            _ if self.latest.is_some() => {
                self.advance();
                self.render(false);
            }
            _ => {}
        }
    }
}

fn push_panel_strings() {
    let title = ffi::cstr(t(M::Title));
    let subtitle = ffi::cstr(t(M::Subtitle));
    let switch_lang = ffi::cstr(t(M::Switch));
    let areas = ffi::cstr(t(M::Areas));
    let effects = ffi::cstr(t(M::Effects));
    let icons = ffi::cstr(t(M::Icons));
    let dock = ffi::cstr(t(M::Dock));
    let menubar = ffi::cstr(t(M::MenuBar));
    let santa = ffi::cstr(t(M::Santa));
    let snow = ffi::cstr(t(M::Snow));
    let drift = ffi::cstr(t(M::DockDrift));
    let penguin = ffi::cstr(t(M::Penguin));
    let background = ffi::cstr(t(M::MacBackground));
    let hint = ffi::cstr(t(M::MacHint));
    let version = ffi::cstr(concat!("v", env!("CARGO_PKG_VERSION")));
    let github = ffi::cstr(t(M::Github));
    let about = ffi::cstr(t(M::About));
    let start_label = ffi::cstr(t(M::Start));
    let pause_label = ffi::cstr(t(M::Pause));
    let open_panel = ffi::cstr(t(M::Open));
    let exit_app = ffi::cstr(t(M::Exit));
    let tray_tip = ffi::cstr(t(M::MacTip));
    let grant_ax = ffi::cstr(t(M::GrantAccessibility));
    let ax_granted = ffi::cstr(t(M::AccessibilityGranted));

    let strings = ffi::ChPanelStrings {
        title: title.as_ptr(),
        subtitle: subtitle.as_ptr(),
        switch_lang: switch_lang.as_ptr(),
        areas: areas.as_ptr(),
        effects: effects.as_ptr(),
        icons: icons.as_ptr(),
        dock: dock.as_ptr(),
        menubar: menubar.as_ptr(),
        santa: santa.as_ptr(),
        snow: snow.as_ptr(),
        drift: drift.as_ptr(),
        penguin: penguin.as_ptr(),
        background: background.as_ptr(),
        hint: hint.as_ptr(),
        version: version.as_ptr(),
        github: github.as_ptr(),
        about: about.as_ptr(),
        start_label: start_label.as_ptr(),
        pause_label: pause_label.as_ptr(),
        open_panel: open_panel.as_ptr(),
        exit_app: exit_app.as_ptr(),
        tray_tip: tray_tip.as_ptr(),
        grant_ax: grant_ax.as_ptr(),
        ax_granted: ax_granted.as_ptr(),
    };
    unsafe { ffi::ch_panel_set_strings(&strings) };
}

extern "C" fn on_action(action_id: i32, value: i32) {
    let checked = value != 0;
    match action_id {
        1 => APP.with_borrow_mut(|app| {
            if app.rx.is_some() {
                app.stop();
            } else {
                app.start();
            }
        }),
        2..=8 => APP.with_borrow_mut(|app| {
            match action_id {
                2 => app.selected[0] = checked,
                3 => app.selected[1] = checked,
                4 => app.selected[2] = checked,
                5 => app.snow = checked,
                6 => app.santa = checked,
                7 => app.drift = checked,
                8 => app.penguin = checked,
                _ => {}
            }
            if app.rx.is_some() {
                app.update_from_latest();
            } else {
                app.push_status();
            }
        }),
        9 => {
            let url = ffi::cstr(GITHUB);
            unsafe { ffi::ch_open_url(url.as_ptr()) };
        }
        10 => {
            let win_title = ffi::cstr(t(M::About));
            let app_title = ffi::cstr(&format!("{} v{}", t(M::Title), env!("CARGO_PKG_VERSION")));
            let author_line = ffi::cstr(&format!("{}  {AUTHOR}", t(M::Author)));
            let port_line = ffi::cstr(t(M::MacPortNote));
            let bili_label = ffi::cstr(t(M::Bili));
            let bili_url = ffi::cstr(BILIBILI);
            let license = ffi::cstr(&i18n::license());
            let close_label = ffi::cstr(t(M::Close));
            unsafe {
                ffi::ch_show_about(
                    win_title.as_ptr(),
                    app_title.as_ptr(),
                    author_line.as_ptr(),
                    port_line.as_ptr(),
                    bili_label.as_ptr(),
                    bili_url.as_ptr(),
                    license.as_ptr(),
                    close_label.as_ptr(),
                );
            }
        }
        12 => {
            let trusted = unsafe { ffi::ch_ax_is_trusted(true) };
            if !trusted {
                unsafe { ffi::ch_open_accessibility_settings() };
            }
            APP.with_borrow_mut(|app| {
                app.ax_trusted = trusted;
                unsafe { ffi::ch_panel_set_ax_granted(trusted) };
            });
        }
        13 => {
            let _ = i18n::switch();
            push_panel_strings();
            APP.with_borrow_mut(|app| {
                if let Some(frame) = &app.latest {
                    app.status = frame.select(app.selected).1;
                } else if app.rx.is_some() {
                    app.status = t(M::Search).into();
                } else if !app.status.is_empty() {
                    app.status = t(M::Failed).into();
                }
                app.last_displayed_status.clear();
                app.push_status();
            });
        }
        1002 => APP.with_borrow_mut(|app| {
            app.stop();
        }),
        _ => {}
    }
}

extern "C" fn on_tick() {
    APP.with_borrow_mut(|app| app.tick());
}

pub fn main() {
    if std::env::args().any(|a| a == "--check") {
        let mut cache = fit::Cache::default();
        let screens = locate::screens();
        let frame = locate::scan(&mut cache);
        let (groups, status) = frame.select([true; 3]);
        println!(
            "screens={} ax_trusted={} dock_autohide={} groups={} status=\"{status}\"",
            screens.len(),
            frame.ax_trusted,
            frame.dock_autohide,
            groups.len()
        );
        return;
    }

    let panel_png = include_bytes!(concat!(env!("OUT_DIR"), "/panel.png"));
    let tray_png = include_bytes!(concat!(env!("OUT_DIR"), "/tray-icon.png"));
    let app_icon_png = include_bytes!(concat!(env!("OUT_DIR"), "/app-icon.png"));

    unsafe {
        ffi::ch_app_init(
            panel_png.as_ptr(),
            panel_png.len(),
            tray_png.as_ptr(),
            tray_png.len(),
            app_icon_png.as_ptr(),
            app_icon_png.len(),
        );
    }

    push_panel_strings();

    let trusted = unsafe { ffi::ch_ax_is_trusted(false) };
    APP.with_borrow_mut(|app| {
        app.ax_trusted = trusted;
        unsafe { ffi::ch_panel_set_ax_granted(trusted) };
        app.start();
    });

    // Show the control panel on launch so macOS users can see controls & Accessibility status.
    unsafe {
        ffi::ch_panel_show();
        ffi::ch_app_run(on_action, on_tick);
    }
}
