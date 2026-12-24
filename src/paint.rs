use super::*;
use locate::Hat;

const STYLES: usize = include!(concat!(env!("OUT_DIR"), "/count.rs"));

pub(crate) const BRIMS: [(f32, f32, f32); STYLES] = [
    (116., 106., 6.),
    (86., 111., -8.),
    (100., 111., 0.),
    (90., 117., -4.),
    (117., 110., 6.),
    (100., 119., 0.), // bunny
    (100., 124., 0.), // pine
    (100., 119., 0.), // pudding
    (100., 119., 0.), // cat
    (100., 119., 0.), // bow
];

fn style_for(h: Hat, seed: &RandomState) -> usize {
    use std::hash::BuildHasher;
    (seed.hash_one((h.x, h.y, "style")) % STYLES as u64) as usize
}

#[cfg(test)]
pub fn draw(pixels: &mut [u32], stride: usize, hat: Hat) {
    draw_style(pixels, stride, hat, 0);
}

// Decode each embedded sheet once. Downsample premultiplied pixels so
// translucent edge colors stay correct even at notification area sizes.
fn draw_style(pixels: &mut [u32], stride: usize, hat: Hat, style: usize) {
    use std::sync::OnceLock;
    static FULL: OnceLock<Pixmap> = OnceLock::new();
    static MINI: OnceLock<Pixmap> = OnceLock::new();
    let atlas = if hat.width < 30 {
        MINI.get_or_init(|| {
            Pixmap::decode_png(include_bytes!(concat!(env!("OUT_DIR"), "/mini.png"))).unwrap()
        })
    } else {
        FULL.get_or_init(|| {
            Pixmap::decode_png(include_bytes!(concat!(env!("OUT_DIR"), "/hat.png"))).unwrap()
        })
    };
    let image = atlas.data();
    let pitch = atlas.width() as usize;
    let side = pitch / 3;
    let origin = (style / 3) * (side * 3 / 4) * pitch + (style % 3) * side;
    let w = hat.width as usize;
    let h = hat.height() as usize;
    let bounds = |i: usize, dst: usize, src: usize| {
        let start = (i * src + dst / 2) / dst;
        let end = ((i + 1) * src + dst / 2) / dst;
        start.min(src - 1)..end.max(start + 1).min(src)
    };
    for y in 0..h {
        let rows = bounds(y, h, side * 3 / 4);
        for x in 0..w {
            let cols = bounds(x, w, side);
            let count = (cols.len() * rows.len()) as u32;
            let mut sums = [0u32; 4];
            for row in rows.clone() {
                let off = origin + row * pitch;
                for pixel in image[(off + cols.start) * 4..(off + cols.end) * 4].chunks_exact(4) {
                    for i in 0..4 {
                        sums[i] += pixel[i] as u32;
                    }
                }
            }
            let [r, g, b, a] = sums.map(|v| ((v + count / 2) / count) as u8);
            if a > 0 {
                pixels[(hat.y as usize + y) * stride + hat.x as usize + x] =
                    u32::from_le_bytes([b, g, r, a]);
            }
        }
    }
}

use std::hash::RandomState;
use tiny_skia::{FilterQuality, Pixmap, PixmapMut, PixmapPaint, Transform};

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    width: i32,
    height: i32,
}
impl Surface {
    unsafe fn new(width: i32, height: i32) -> Result<Self> {
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 48_000_000 {
            return Err(Error::from(E_OUTOFMEMORY));
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        if bits.is_null() {
            let _ = DeleteObject(bmp.into());
            return Err(Error::from(E_OUTOFMEMORY));
        }
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            let e = Error::from_thread();
            let _ = DeleteObject(bmp.into());
            return Err(e);
        }
        let old = SelectObject(dc, bmp.into());
        if old.is_invalid() {
            let e = Error::from_thread();
            let _ = DeleteDC(dc);
            let _ = DeleteObject(bmp.into());
            return Err(e);
        }

        Ok(Self {
            dc,
            bmp,
            old,
            bits: bits.cast(),
            width,
            height,
        })
    }
    fn canvas(&mut self) -> PixmapMut<'_> {
        let mut canvas = self.preserved_canvas();
        canvas.data_mut().fill(0);
        canvas
    }
    fn preserved_canvas(&mut self) -> PixmapMut<'_> {
        let data = unsafe {
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize)
        };

        PixmapMut::from_bytes(data, self.width as _, self.height as _).unwrap()
    }
}
unsafe fn overlay(class: PCWSTR) -> Result<HWND> {
    CreateWindowExW(
        WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
        class,
        None,
        WS_POPUP,
        0,
        0,
        1,
        1,
        None,
        None,
        None,
        None,
    )
}
impl Surface {
    unsafe fn submit(&self, win: HWND, left: i32, top: i32) -> Result<()> {
        let (width, height) = (self.width, self.height);
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        let result = UpdateLayeredWindow(
            win,
            None,
            Some(&POINT { x: left, y: top }),
            Some(&SIZE {
                cx: width,
                cy: height,
            }),
            Some(self.dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        result
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn sprite(h: Hat, style: usize) -> Pixmap {
    let mut pixels = vec![0; (h.width * h.height()) as usize];
    draw_style(&mut pixels, h.width as _, Hat { x: 0, y: 0, ..h }, style);
    // Keep the DIB's BGRA order throughout the channel-independent transform.
    let mut image = Pixmap::new(h.width as _, h.height() as _).unwrap();
    for (dst, src) in image.data_mut().chunks_exact_mut(4).zip(pixels) {
        dst.copy_from_slice(&src.to_le_bytes());
    }
    image
}

pub unsafe fn screens() -> Vec<RECT> {
    unsafe extern "system" fn collect(_: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
        (*(data.0 as *mut Vec<RECT>)).push(*r);
        BOOL(1)
    }
    let mut result = Vec::new();
    let _ = EnumDisplayMonitors(
        None,
        None,
        Some(collect),
        LPARAM(&mut result as *mut Vec<RECT> as isize),
    );
    if result.is_empty() {
        result.push(RECT {
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
            ..Default::default()
        });
    }
    result.sort_by_key(|m| (m.left, m.top));
    result
}
fn route(r: RECT, left: i32, top: i32) -> effects::Route {
    effects::Route {
        start: 0.,
        duration: effects::FLIGHT,
        left: (r.left - left) as f32,
        top: (r.top - top) as f32,
        width: (r.right - r.left) as f32,
        scale: ((r.bottom - r.top) as f32 / 1080.).clamp(0.65, 2.),
    }
}
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Decor {
    pub taskbar: bool,
    pub drift: bool,
    pub delivery: bool,
}
fn bar_bounds(host: HWND, screens: &[RECT]) -> Option<RECT> {
    unsafe {
        let mut r = RECT::default();
        if !IsWindowVisible(host).as_bool() {
            return None;
        }
        GetWindowRect(host, &mut r).ok()?;
        screens.iter().find_map(|m| {
            let mut clip = RECT::default();
            if IntersectRect(&mut clip, &r, m).as_bool()
                && clip.bottom - clip.top >= 8
                && clip.right - clip.left > clip.bottom - clip.top
            {
                Some(clip)
            } else {
                None
            }
        })
    }
}

#[derive(Default)]
pub struct Layer {
    window: HWND,
    last: Vec<Hat>,
    surface: Option<Surface>,
    sprites: HashMap<(i32, usize), Pixmap>,
    settled: bool,
    decor: Decor,
    bar: Option<RECT>,
    snowbank: Option<SpriteLayer>,
    monitors: Vec<RECT>,
    stage: &'static str,
}
impl Drop for Layer {
    fn drop(&mut self) {
        if !self.window.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}
impl Layer {
    // Explorer can raise its taskbar above our layer when a preview opens.
    // Check stacking between scans without repainting the static bitmap.
    pub unsafe fn in_place(&self, host: HWND) -> bool {
        if self
            .snowbank
            .as_ref()
            .is_some_and(|layer| !layer.visible_topmost())
            || !IsWindowVisible(self.window).as_bool()
        {
            return false;
        }
        if !self.decor.taskbar {
            return GetWindow(host, GW_HWNDPREV).ok() == Some(self.window);
        }
        // A tooltip or preview between us and Explorer is harmless. Moving
        // below it on every hover can provoke another taskbar activation.
        self.above_bar(host)
    }
    unsafe fn above_bar(&self, host: HWND) -> bool {
        let topmost = |h| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        if topmost(self.window) != topmost(host) {
            return false;
        }
        let mut next = host;
        for _ in 0..64 {
            let Ok(prev) = GetWindow(next, GW_HWNDPREV) else {
                break;
            };
            if prev == self.window {
                return true;
            }
            next = prev;
        }
        false
    }
    pub unsafe fn restore_bar(&self, host: HWND) {
        if self.settled
            && self.decor.taskbar
            && IsWindow(Some(host)).as_bool()
            && IsWindowVisible(self.window).as_bool()
            && !self.above_bar(host)
        {
            let _ = self.stack(host, false);
        }
    }
    pub fn skating_bar(&self) -> Option<RECT> {
        let bar = self.bar?;
        let scale = bank_scale(bar);
        ((bar.right - bar.left) as f32 >= 100. * scale
            && self.monitors.iter().any(|m| {
                bar.top >= m.top + (76. * scale).ceil() as i32
                    && bar.bottom <= m.bottom
                    && bar.left >= m.left
                    && bar.right <= m.right
            }))
        .then_some(bar)
    }
    pub fn settled(&self) -> bool {
        self.settled
    }
    pub unsafe fn update(
        &mut self,
        g: &locate::Group,
        seed: &RandomState,
        time: f64,
        decor: Decor,
        screens: &[RECT],
    ) -> std::result::Result<(), (&'static str, Error)> {
        let host = HWND(g.host as _);
        if !IsWindow(Some(host)).as_bool() {
            return Err((
                t(M::Position),
                Error::from(ERROR_INVALID_WINDOW_HANDLE.to_hresult()),
            ));
        }
        if !IsWindow(Some(self.window)).as_bool() {
            self.window = HWND::default();
            self.last.clear();
        }
        if self.render(g, seed, time, decor, screens).is_ok() {
            return Ok(());
        }
        // Build a replacement before dropping the previous usable surface.
        let mut replacement = Self::default();
        match replacement.render(g, seed, time, decor, screens) {
            Ok(()) => {
                *self = replacement;
                Ok(())
            }
            Err(e) => Err((replacement.stage, e)),
        }
    }
    unsafe fn render(
        &mut self,
        g: &locate::Group,
        seed: &RandomState,
        time: f64,
        decor: Decor,
        screens: &[RECT],
    ) -> Result<()> {
        let host = HWND(g.host as _);
        self.stage = t(M::Create);
        if self.window.is_invalid() {
            self.window = overlay(w!("ChristmasHat.Layer"))?;
        }
        let win = self.window;

        let end = intro_end(decor.delivery, screens);
        let routes = if decor.delivery && time < end as f64 {
            itinerary(screens)
        } else {
            vec![]
        };
        let falling = time < end as f64;
        let bar = if decor.drift {
            bar_bounds(host, screens)
        } else {
            None
        };
        // The snow lies in the application work area, outside Explorer's taskbar.
        // Keep it independent of the icon layer when the latter changes z-order.
        if let Some(r) = bar {
            self.stage = t(M::Drift);
            let redraw = falling || !self.settled || bar != self.bar;
            self.snowbank.get_or_insert_default().snowbank(
                r,
                (time as f32 / end).clamp(0., 1.),
                redraw,
            )?;
        } else {
            self.snowbank = None;
        }
        if falling
            || !self.settled
            || self.last != g.hats
            || self.decor != decor
            || bar != self.bar
            || screens != self.monitors
        {
            let poses: Vec<_> = g
                .hats
                .iter()
                .map(|&h| {
                    let index = screens
                        .iter()
                        .position(|m| {
                            let x = h.x + h.width / 2;
                            let y = h.y + h.height() / 2;
                            x >= m.left && x < m.right && y >= m.top && y < m.bottom
                        })
                        .unwrap_or_default();
                    effects::pose(
                        h,
                        screens.get(index).map_or(h.y, |m| m.top),
                        time as f32,
                        seed,
                        routes.get(index).copied(),
                    )
                })
                .collect();
            let mut bounds = RECT::default();
            let mut include = |r: RECT| {
                let old = bounds;
                let _ = UnionRect(&mut bounds, &old, &r);
            };
            for (h, p) in g.hats.iter().zip(&poses) {
                if p.scale <= 0. {
                    continue;
                }
                if falling {
                    include(RECT {
                        left: h.x - 2 * h.width,
                        right: h.x + 3 * h.width,
                        top: p.y.floor() as i32 - h.width,
                        bottom: p.y.ceil() as i32 + h.width,
                    });
                } else {
                    let pad = (h.width + 2) / 3;
                    include(RECT {
                        left: h.x - pad,
                        right: h.x + h.width + pad,
                        top: h.y - pad,
                        bottom: h.y + h.height() + pad,
                    });
                }
            }
            let (left, top) = (bounds.left, bounds.top);
            let width = (bounds.right - left).max(1);
            let mut height = (bounds.bottom - top).max(1);
            if falling {
                height = (height + 127) / 128 * 128;
            }
            self.stage = t(M::Allocate);
            if !self
                .surface
                .as_ref()
                .is_some_and(|s| (s.width, s.height) == (width, height))
            {
                self.surface = Some(Surface::new(width, height)?);
            }
            let surface = self.surface.as_mut().unwrap();
            let mut canvas = surface.canvas();
            let paint = PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            };
            for (&h, pose) in g.hats.iter().zip(poses) {
                if pose.scale <= 0. {
                    continue;
                }
                let style = style_for(h, seed);
                let image = self
                    .sprites
                    .entry((h.width, style))
                    .or_insert_with(|| sprite(h, style));
                // Brim centers and built-in slopes in the 200 x 150 SVGs (build.rs order).
                let (bx, by, slope) = BRIMS[style];
                let transform = Transform::from_translate(
                    -bx * h.width as f32 / 200.,
                    -by * h.height() as f32 / 150.,
                )
                .post_scale(pose.scale, pose.scale)
                .post_rotate(pose.angle - slope);
                canvas.draw_pixmap(
                    0,
                    0,
                    image.as_ref(),
                    &paint,
                    transform.post_translate(pose.x - left as f32, pose.y - top as f32),
                    None,
                );
            }
            self.stage = t(M::Submit);
            surface.submit(win, left, top)?;
            self.last.clone_from(&g.hats);
            self.settled = !falling;
            self.decor = decor;
            self.monitors.clear();
            self.monitors.extend_from_slice(screens);
            self.bar = bar;
        }
        self.stage = t(M::Order);
        self.stack(host, falling && decor.delivery)
    }
    unsafe fn stack(&self, host: HWND, delivery: bool) -> Result<()> {
        let win = self.window;
        // Keep the falling hats visible along with the sleigh, even when
        // an application covers the desktop. Restore Explorer order on landing.
        let topmost = |h| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
        let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER;
        if delivery {
            if !topmost(win) || !IsWindowVisible(win).as_bool() {
                SetWindowPos(win, Some(HWND_TOPMOST), 0, 0, 0, 0, flags)?;
            }
            return Ok(());
        }
        if self.decor.taskbar && self.in_place(host) {
            return Ok(());
        }
        if topmost(win) && !topmost(host) {
            SetWindowPos(win, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags)?;
        }
        // A transient popup may disappear between GetWindow and SetWindowPos.
        for attempt in 0..3 {
            let prev = GetWindow(host, GW_HWNDPREV).unwrap_or(HWND_TOP);
            if prev != win || !IsWindowVisible(win).as_bool() {
                let after = if topmost(host) && !topmost(win) {
                    HWND_TOPMOST
                } else if !topmost(host) && (prev == HWND_TOP || topmost(prev)) {
                    HWND_NOTOPMOST
                } else {
                    prev
                };
                let result = SetWindowPos(win, Some(after), 0, 0, 0, 0, flags);
                if result.is_err() && attempt < 2 {
                    continue;
                }
                return result;
            }
            break;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Weather {
    gpu: Option<compositor::Flakes>,
    fallback: bool,
    window: HWND,
    surface: Option<Surface>,
    monitors: Vec<RECT>,
    snow: effects::Snow,
    snow_start: Option<f64>,
}
impl Drop for Weather {
    fn drop(&mut self) {
        if !self.window.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}
impl Weather {
    pub fn composited(&self) -> bool {
        self.gpu.is_some()
    }
    pub unsafe fn draw(
        &mut self,
        screens: &[RECT],
        seed: &RandomState,
        time: f64,
        delivery: bool,
    ) -> Result<()> {
        if screens != self.monitors {
            self.gpu = None;
        }
        if !self.fallback {
            if self.gpu.is_none() {
                self.gpu = compositor::Flakes::new(screens, seed, time, delivery).ok();
            }
            if self.gpu.as_ref().is_some_and(|layer| layer.valid()) {
                if screens != self.monitors {
                    self.monitors = screens.to_vec();
                }
                return Ok(());
            }
            self.gpu = None;
            self.fallback = true;
        }
        if !IsWindow(Some(self.window)).as_bool() {
            self.window = overlay(w!("ChristmasHat.Weather"))?;
        }
        let win = self.window;
        let mut bounds = RECT::default();
        for r in screens {
            let old = bounds;
            UnionRect(&mut bounds, &old, r).ok()?;
        }
        let (left, top) = (bounds.left, bounds.top);
        let width = (bounds.right - left).max(1);
        let height = (bounds.bottom - top).max(1);
        let resized = !self
            .surface
            .as_ref()
            .is_some_and(|s| (s.width, s.height) == (width, height));
        if resized {
            self.surface = Some(Surface::new(width, height)?);
        }
        let surface = self.surface.as_mut().unwrap();
        let reset = resized || screens != self.monitors;
        let mut canvas = if reset {
            self.snow = effects::Snow::default();
            surface.canvas()
        } else {
            let mut canvas = surface.preserved_canvas();
            self.snow.restore(&mut canvas);
            canvas
        };
        let start = *self.snow_start.get_or_insert(time);
        let opacity = ((time - start) / 0.55).clamp(0., 1.);
        let routes = delivery.then(|| itinerary(screens));
        self.snow
            .draw(&mut canvas, time, seed, opacity as f32, |x, y| {
                routes.as_ref().is_none_or(|routes| {
                    screens.iter().zip(routes).any(|(screen, route)| {
                        let x = x + left as f32;
                        let y = y + top as f32;
                        x >= screen.left as f32
                            && x < screen.right as f32
                            && y >= screen.top as f32
                            && y < screen.bottom as f32
                            && time >= route.release(x) as f64
                    })
                })
            });

        surface.submit(win, left, top)?;
        if !IsWindowVisible(win).as_bool()
            || GetWindowLongW(win, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 == 0
        {
            SetWindowPos(
                win,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )?;
        }
        self.monitors.clear();
        self.monitors.extend_from_slice(screens);
        Ok(())
    }
}

#[test]
fn premultiplied_alpha() {
    for width in [12, 16, 21, 29, 30, 32, 43, 76, 96, 230, 304] {
        let hat = Hat {
            x: 0,
            y: 0,
            width,
            tilt: 0.,
        };
        let mut p = vec![0; (width * hat.height()) as usize];
        draw(&mut p, width as _, hat);
        assert!(p.contains(&0));
        assert!(p.iter().any(|v| {
            let [_, g, r, a] = v.to_le_bytes();
            a > 235 && r > 205 && g < 95
        }));
        assert!(p.iter().any(|v| {
            let [b, g, r, _] = v.to_le_bytes();
            b.min(g).min(r) > 235
        }));
        for c in p {
            let [b, g, r, a] = c.to_le_bytes();
            assert!(b.max(g).max(r) <= a)
        }
    }
}

#[test]
fn all_styles_are_distinct_at_icon_sizes() {
    for width in [12, 16, 21, 43, 76] {
        let h = Hat {
            x: 0,
            y: 0,
            width,
            tilt: 0.,
        };
        let mut unique = std::collections::HashSet::new();
        for style in 0..STYLES {
            let image = sprite(h, style);
            assert!(image.pixels().iter().any(|p| p.alpha() > 220));
            assert!(image.pixels().iter().any(|p| p.alpha() == 0));
            assert!(unique.insert(image.take()));
        }
    }
}

// Each screen maps to its flight leg. Neighbouring screens sharing a top
// edge form a continuous strip, with no exit/re-entry at the seam.
pub fn itinerary(screens: &[RECT]) -> Vec<effects::Route> {
    let mut routes = Vec::with_capacity(screens.len());
    let mut start = 0.;
    let mut i = 0;
    while i < screens.len() {
        let mut span = screens[i];
        let mut j = i + 1;
        while j < screens.len() && screens[j].left == span.right && screens[j].top == span.top {
            span.right = screens[j].right;
            span.bottom = span.bottom.min(screens[j].bottom);
            j += 1;
        }
        let duration = effects::FLIGHT + 3.3 * (j - i - 1) as f32;
        let leg = effects::Route {
            start,
            duration,
            ..route(span, 0, 0)
        };
        routes.resize(j, leg);
        start += duration;
        i = j;
    }
    routes
}

pub fn intro_end(delivery: bool, screens: &[RECT]) -> f32 {
    if !delivery {
        return effects::END;
    }
    itinerary(screens)
        .last()
        .map_or(effects::END, |r| r.start + r.duration + effects::LANDING)
}

#[derive(Default)]
pub struct SpriteLayer {
    window: HWND,
    surface: Option<Surface>,
}
impl Drop for SpriteLayer {
    fn drop(&mut self) {
        if !self.window.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}
fn bank_scale(bar: RECT) -> f32 {
    ((bar.bottom - bar.top) as f32 / 44.).clamp(0.6, 2.)
}

#[derive(Default)]
pub struct Penguin {
    clock: festive::SkateClock,
    bird: SpriteLayer,
    cap: Option<SpriteLayer>,
}

impl Penguin {
    pub unsafe fn skate(
        &mut self,
        bars: &[RECT],
        time: f64,
        seed: &RandomState,
        intro: Option<(effects::Route, f32)>,
        end: f32,
    ) -> Result<()> {
        let s = bars.iter().copied().map(bank_scale).fold(2.0_f32, f32::min);
        let width: i32 = bars.iter().map(|b| b.right - b.left).sum();
        let first = bars[0];
        let mut gift = None;
        let mut start = effects::END;
        let mut catch = start;
        if let Some((leg, toss)) = intro {
            start = toss - 3.06;
            catch = toss + 1.43;
            let t = time as f32;
            if t >= toss && t < catch {
                let (x, y) = leg.sack(toss);
                gift = Some((x, y + 11. * leg.scale, (t - toss) / (catch - toss)));
            }
        }
        if time < start as f64 {
            *self = Self::default();
            return Ok(());
        }
        let elapsed = time - start as f64;
        let run = (catch - start) as f64;
        // Enter at cruising speed, skipping the normal turnaround hop.
        // Integrate the gradual slowdown, then resume skating after the calls.
        let clock = |t: f64| {
            if run <= 0. {
                return t;
            }
            let ramp = |at: f64, duration: f64| {
                let dt = (t - at).max(0.);
                let u = dt.min(duration);
                u * u / (2. * duration) + (dt - duration).max(0.)
            };
            0.55 + t - ramp(0.26, 0.84) + ramp(2.96, 0.65)
        };
        let seconds = clock(elapsed.min(run)) + (elapsed - run).max(0.);
        let mut pose = if run > 0. && elapsed < run + 0.2 {
            let mut pose = festive::Skater::at(width as f32 / s, seconds);
            pose.intro(elapsed as f32, (elapsed - run) as f32);
            pose
        } else {
            self.clock
                .pose(width as f32 / s, seconds, seed, clock(run) + 0.2)
        };
        pose.cap = festive::PenguinCap::pick(seed);
        let growth = (time as f32 / end).min(1.);
        self.bird.skate(bars, &pose, s, growth)?;
        let loose = if let Some((sx, sy, u)) = gift {
            let dx = first.left as f32 + pose.x * s;
            let dy = first.top as f32 + (pose.y * growth - 34. - pose.lift) * s;
            let blend = u * u * (3. - 2. * u);
            Some((
                sx + (dx - sx) * blend + 54. * s * (u * std::f32::consts::PI).sin(),
                sy + (dy - sy) * u * u - 82. * s * u * (1. - u),
                22. * (u * std::f32::consts::TAU).sin(),
                1. + 0.65 * (1. - u),
            ))
        } else if let Some((gap, height, angle)) = pose.chase {
            let mut offset = (pose.x + pose.facing * gap) * s;
            let mut bar = first;
            for &next in bars.iter().skip(1) {
                let span = (bar.right - bar.left) as f32;
                if offset < span {
                    break;
                }
                offset -= span;
                bar = next;
            }
            let scale = bank_scale(bar);
            Some((
                bar.left as f32 + offset,
                bar.top as f32
                    - festive::skating_depth(offset / scale) * scale * growth
                    - height * s,
                angle,
                1.,
            ))
        } else {
            None
        };
        if let Some((x, y, angle, zoom)) = loose {
            self.cap
                .get_or_insert_default()
                .cap(x, y, s, angle, &pose, zoom)?;
        } else {
            self.cap = None;
        }
        Ok(())
    }
}

impl SpriteLayer {
    unsafe fn visible_topmost(&self) -> bool {
        IsWindowVisible(self.window).as_bool()
            && GetWindowLongW(self.window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
    }

    unsafe fn snowbank(&mut self, bar: RECT, growth: f32, redraw: bool) -> Result<()> {
        let create = !IsWindow(Some(self.window)).as_bool();
        if create {
            self.window = overlay(w!("ChristmasHat.Snowbank"))?;
        }
        if create || redraw || self.surface.is_none() {
            let scale = bank_scale(bar);
            let width = bar.right - bar.left;
            let above = (16. * scale).ceil() as i32;
            let height = above + (3. * scale).ceil() as i32;
            if self
                .surface
                .as_ref()
                .is_none_or(|p| p.width != width || p.height != height)
            {
                self.surface = Some(Surface::new(width, height)?);
            }
            let surface = self.surface.as_mut().unwrap();
            festive::drift(
                &mut surface.canvas(),
                0.,
                above as f32,
                width as f32,
                scale,
                growth,
            );
            surface.submit(self.window, bar.left, bar.top - above)?;
        }
        if !self.visible_topmost() {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )?;
        }
        Ok(())
    }

    unsafe fn cap(
        &mut self,
        x: f32,
        y: f32,
        s: f32,
        angle: f32,
        pose: &festive::Skater,
        zoom: f32,
    ) -> Result<()> {
        if self.window.is_invalid() {
            self.window = overlay(w!("ChristmasHat.Cap"))?;
        }
        let size = (84. * s).ceil() as i32;
        if self.surface.as_ref().is_none_or(|p| p.width != size) {
            self.surface = Some(Surface::new(size, size)?);
        }
        let surface = self.surface.as_mut().unwrap();
        pose.cap.loose(
            &mut surface.canvas(),
            size as f32,
            s * zoom,
            angle,
            pose.facing,
        );
        surface.submit(
            self.window,
            x.round() as i32 - size / 2,
            y.round() as i32 - size / 2,
        )?;
        if !IsWindowVisible(self.window).as_bool() {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )?;
        }
        Ok(())
    }

    unsafe fn skate(
        &mut self,
        bars: &[RECT],
        pose: &festive::Skater,
        s: f32,
        growth: f32,
    ) -> Result<()> {
        let mut x = pose.x * s;
        let mut index = 0;
        while index + 1 < bars.len() && x >= (bars[index].right - bars[index].left) as f32 {
            x -= (bars[index].right - bars[index].left) as f32;
            index += 1;
        }
        let bar = bars[index];
        let adjacent = |a: RECT, b: RECT| a.right == b.left && a.top == b.top;
        let join_left = index > 0 && adjacent(bars[index - 1], bar);
        let join_right = index + 1 < bars.len() && adjacent(bar, bars[index + 1]);
        let span = (bar.right - bar.left) as f32;
        // Smooth the small difference between the snow heights at a seam.
        let depth = |b: RECT, dx: f32| {
            let scale = bank_scale(b);
            festive::skating_depth(dx / scale) * scale
        };
        let mut h = if bars.len() == 1 {
            -pose.y * s
        } else {
            depth(bar, x)
        };
        if join_left {
            let prev = bars[index - 1];
            h += 0.5
                * (depth(prev, (prev.right - prev.left) as f32) - depth(bar, 0.))
                * (1. - x / (24. * s)).max(0.);
        }
        if join_right {
            h += 0.5
                * (depth(bars[index + 1], 0.) - depth(bar, span))
                * (1. - (span - x) / (24. * s)).max(0.);
        }
        if self.window.is_invalid() {
            self.window = overlay(w!("ChristmasHat.Penguin"))?;
        }
        let size = (88. * s).ceil() as i32;
        let height = (116. * s).ceil() as i32;
        if self
            .surface
            .as_ref()
            .is_none_or(|p| p.width != size || p.height != height)
        {
            self.surface = Some(Surface::new(size, height)?);
        }
        let surface = self.surface.as_mut().unwrap();
        let left = (x - 44. * s).floor() as i32;
        pose.draw(
            &mut surface.canvas(),
            x - left as f32,
            height as f32 - h * growth,
            s,
        );
        // At a discontinuity, fade out before moving the window to the next bank.
        let exit = if !join_left { x } else { span };
        let entry = if !join_right { span - x } else { span };
        let opacity = (exit.min(entry) / (42. * s)).clamp(0., 1.);
        if opacity < 1. {
            let mut canvas = surface.preserved_canvas();
            for (i, pixel) in canvas.data_mut().chunks_exact_mut(4).enumerate() {
                let dx = left + (i % size as usize) as i32;
                if (!join_left && dx < 0) || (!join_right && dx >= bar.right - bar.left) {
                    pixel.fill(0);
                } else {
                    for channel in pixel {
                        *channel = (*channel as f32 * opacity) as u8;
                    }
                }
            }
        }
        surface.submit(self.window, bar.left + left, bar.top - height)?;
        if !IsWindowVisible(self.window).as_bool() {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )?;
        }
        Ok(())
    }

    pub unsafe fn draw(&mut self, leg: effects::Route, t: f32, looking: bool) -> Result<()> {
        let show = self.window.is_invalid();
        if show {
            self.window = overlay(w!("ChristmasHat.Sleigh"))?;
        }
        let (x, y) = leg.sack(t);
        let s = leg.scale;
        let trail = (leg.width + 300. * s) / leg.duration / 1.8 + 30. * s;
        let width = (trail + 280. * s).ceil() as i32;
        let height = (180. * s).ceil() as i32;
        let left = (x - trail).floor() as i32;
        let top = (y - 48. * s).floor() as i32;
        if !self
            .surface
            .as_ref()
            .is_some_and(|p| p.width == width && p.height == height)
        {
            self.surface = Some(Surface::new(width, height)?);
        }
        let surface = self.surface.as_mut().unwrap();
        let mut canvas = surface.canvas();
        let local = effects::Route {
            left: leg.left - left as f32,
            top: leg.top - top as f32,
            ..leg
        };
        festive::sleigh(&mut canvas, local, t, looking);
        // Keep the entry and exit on this leg for stacked or offset displays.
        let lo = (leg.left as i32 - left).clamp(0, width) as usize * 4;
        let hi = ((leg.left + leg.width) as i32 - left).clamp(0, width) as usize * 4;
        if lo > 0 || hi < width as usize * 4 {
            for row in canvas.data_mut().chunks_exact_mut(width as usize * 4) {
                row[..lo].fill(0);
                row[hi..].fill(0);
            }
        }
        surface.submit(self.window, left, top)?;
        if show {
            SetWindowPos(
                self.window,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            )?;
        }
        Ok(())
    }
}

#[test]
fn joined_and_stacked_displays_share_one_timeline() {
    let left = RECT {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1080,
    };
    let right = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    let below = RECT {
        left: 0,
        top: 1080,
        right: 1920,
        bottom: 2160,
    };
    let screens = [left, right, below];
    let routes = itinerary(&screens);
    assert_eq!(routes[0], routes[1]);
    assert_eq!(routes[0].width, 3840.);
    assert!(routes[0].release(-1.) < routes[1].release(1.));
    assert_eq!(routes[2].start, routes[1].duration);
    assert!(routes[1].release(1900.) < routes[2].release(10.));
    assert_eq!(
        intro_end(true, &screens),
        routes[2].start + routes[2].duration + effects::LANDING
    );
}
