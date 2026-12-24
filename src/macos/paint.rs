use crate::{
    art::{BRIMS, Hat, ScreenRect, bank_scale, intro_end, itinerary, sprite, style_for},
    effects, festive,
    macos::{ffi, locate},
};
use std::{collections::HashMap, ffi::c_void, hash::RandomState};
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

pub struct Overlay {
    handle: *mut c_void,
}

impl Overlay {
    pub fn new(level_kind: i32) -> Self {
        Self {
            handle: unsafe { ffi::ch_overlay_create(level_kind) },
        }
    }

    pub fn set_level(&self, level_kind: i32) {
        if !self.handle.is_null() {
            unsafe { ffi::ch_overlay_set_level(self.handle, level_kind) };
        }
    }

    pub fn submit(&self, left: i32, top: i32, width_pt: i32, height_pt: i32, pix: &Pixmap, scale: f32) {
        if self.handle.is_null() || width_pt <= 0 || height_pt <= 0 {
            return;
        }
        unsafe {
            ffi::ch_overlay_submit(
                self.handle,
                left,
                top,
                width_pt,
                height_pt,
                pix.data().as_ptr(),
                pix.width() as i32,
                pix.height() as i32,
                scale,
            );
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { ffi::ch_overlay_destroy(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Decor {
    pub delivery: bool,
}

pub struct HatLayer {
    host: locate::HostKind,
    overlay: Option<Overlay>,
    last: Vec<Hat>,
    sprites: HashMap<(i32, usize), Pixmap>,
    settled: bool,
    decor: Decor,
    monitors: Vec<ScreenRect>,
    pixmap: Option<Pixmap>,
}

impl HatLayer {
    pub fn new(host: locate::HostKind) -> Self {
        Self {
            host,
            overlay: None,
            last: Vec::new(),
            sprites: HashMap::new(),
            settled: false,
            decor: Decor::default(),
            monitors: Vec::new(),
            pixmap: None,
        }
    }

    pub fn settled(&self) -> bool {
        self.settled
    }

    pub fn update(
        &mut self,
        hats: &[Hat],
        seed: &RandomState,
        time: f64,
        decor: Decor,
        screens: &[(ScreenRect, f32)],
    ) {
        if hats.is_empty() {
            self.overlay = None;
            self.last.clear();
            self.settled = true;
            return;
        }
        let rects: Vec<ScreenRect> = screens.iter().map(|&(r, _)| r).collect();
        let end = intro_end(decor.delivery, &rects);
        let falling = time < end as f64;
        let routes = if decor.delivery && falling {
            itinerary(&rects)
        } else {
            vec![]
        };

        // Temporarily elevate Desktop hats above normal windows during Santa's delivery,
        // then lower back behind normal windows once landed.
        let level_kind = if falling && decor.delivery && self.host == locate::HostKind::Desktop {
            5
        } else {
            self.host.level_kind()
        };

        let overlay = self.overlay.get_or_insert_with(|| Overlay::new(level_kind));
        overlay.set_level(level_kind);

        if !(falling || !self.settled || self.last != hats || self.decor != decor || self.monitors != rects) {
            return;
        }

        let poses: Vec<_> = hats
            .iter()
            .map(|&h| {
                let index = rects
                    .iter()
                    .position(|m| m.contains_point(h.x + h.width / 2, h.y + h.height() / 2))
                    .unwrap_or_default();
                effects::pose(
                    h,
                    rects.get(index).map_or(h.y, |m| m.top),
                    time as f32,
                    seed,
                    routes.get(index).copied(),
                )
            })
            .collect();

        let mut bounds = ScreenRect::default();
        for (h, p) in hats.iter().zip(&poses) {
            if p.scale <= 0. {
                continue;
            }
            let r = if falling {
                ScreenRect {
                    left: h.x - 2 * h.width,
                    right: h.x + 3 * h.width,
                    top: p.y.floor() as i32 - h.width,
                    bottom: p.y.ceil() as i32 + h.width,
                }
            } else {
                let pad = (h.width + 2) / 3;
                ScreenRect {
                    left: h.x - pad,
                    right: h.x + h.width + pad,
                    top: h.y - pad,
                    bottom: h.y + h.height() + pad,
                }
            };
            bounds = bounds.union(r);
        }

        if bounds.is_empty() {
            return;
        }

        let scale = screens
            .iter()
            .filter(|(r, _)| r.intersect(bounds).is_some())
            .map(|&(_, s)| s)
            .fold(1.0_f32, f32::max)
            .round()
            .clamp(1.0, 2.0);
        let scale_i = scale as i32;

        let (left, top) = (bounds.left, bounds.top);
        let width_pt = bounds.width().max(1);
        let mut height_pt = bounds.height().max(1);
        if falling {
            height_pt = (height_pt + 127) / 128 * 128;
        }
        let px_w = (width_pt * scale_i).max(1) as u32;
        let px_h = (height_pt * scale_i).max(1) as u32;
        if (px_w as u64) * (px_h as u64) > 48_000_000 {
            return;
        }

        if self
            .pixmap
            .as_ref()
            .is_none_or(|p| p.width() != px_w || p.height() != px_h)
        {
            self.pixmap = Pixmap::new(px_w, px_h);
        }
        let Some(pix) = self.pixmap.as_mut() else {
            return;
        };
        pix.data_mut().fill(0);
        let mut canvas = pix.as_mut();
        let paint = PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        };

        for (&h, pose) in hats.iter().zip(poses) {
            if pose.scale <= 0. {
                continue;
            }
            let style = style_for(h, seed);
            let sprite_w = (h.width * scale_i).max(12);
            let image = self
                .sprites
                .entry((sprite_w, style))
                .or_insert_with(|| sprite(Hat { width: sprite_w, ..h }, style));
            let (bx, by, slope) = BRIMS[style];
            let transform = Transform::from_translate(
                -bx * sprite_w as f32 / 200.,
                -by * (sprite_w * 3 / 4) as f32 / 150.,
            )
            .post_scale(pose.scale, pose.scale)
            .post_rotate(pose.angle - slope)
            .post_translate((pose.x - left as f32) * scale, (pose.y - top as f32) * scale);
            canvas.draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
        }

        overlay.submit(left, top, width_pt, height_pt, pix, scale);
        self.last.clear();
        self.last.extend_from_slice(hats);
        self.settled = !falling;
        self.decor = decor;
        self.monitors = rects;
    }
}

pub struct SnowbankLayer {
    overlays: Vec<(ScreenRect, Overlay, f32)>,
}

impl Default for SnowbankLayer {
    fn default() -> Self {
        Self { overlays: Vec::new() }
    }
}

impl SnowbankLayer {
    pub fn update(&mut self, bars: &[(ScreenRect, f32)], growth: f32, force: bool) {
        let same_bars = self.overlays.len() == bars.len()
            && self
                .overlays
                .iter()
                .zip(bars)
                .all(|((r, _, _), (b, _))| r == b);
        if same_bars && !force && self.overlays.iter().all(|(_, _, g)| (*g - growth).abs() < 0.002) {
            return;
        }
        if !same_bars {
            self.overlays.clear();
            for &(bar, _) in bars {
                self.overlays.push((bar, Overlay::new(3), -1.0));
            }
        }
        for ((bar, overlay, last_growth), &(_, backing_scale)) in
            self.overlays.iter_mut().zip(bars)
        {
            if !force && (*last_growth - growth).abs() < 0.002 {
                continue;
            }
            let s = dock_bank_scale(*bar);
            let width_pt = bar.width().max(1);
            let above_pt = (16. * s).ceil() as i32;
            let height_pt = above_pt + (3. * s).ceil() as i32;
            let bscale = backing_scale.round().clamp(1.0, 2.0);
            let px_w = (width_pt as f32 * bscale).round().max(1.) as u32;
            let px_h = (height_pt as f32 * bscale).round().max(1.) as u32;
            if let Some(mut pix) = Pixmap::new(px_w, px_h) {
                festive::drift(
                    &mut pix.as_mut(),
                    0.,
                    above_pt as f32 * bscale,
                    px_w as f32,
                    s * bscale,
                    growth,
                );
                overlay.submit(bar.left, bar.top - above_pt, width_pt, height_pt, &pix, bscale);
                *last_growth = growth;
            }
        }
    }
}

pub fn dock_bank_scale(bar: ScreenRect) -> f32 {
    if bar.height() < 16 {
        1.0
    } else {
        bank_scale(bar)
    }
}

pub struct SleighLayer {
    overlay: Option<Overlay>,
    pixmap: Option<Pixmap>,
}

impl Default for SleighLayer {
    fn default() -> Self {
        Self {
            overlay: None,
            pixmap: None,
        }
    }
}

impl SleighLayer {
    pub fn update(&mut self, screens: &[(ScreenRect, f32)], t: f32, toss_time: Option<f32>) -> bool {
        let rects: Vec<ScreenRect> = screens.iter().map(|&(r, _)| r).collect();
        let routes = itinerary(&rects);
        let Some((idx, &leg)) = routes
            .iter()
            .enumerate()
            .find(|(_, r)| t >= r.start && t < r.start + r.duration)
        else {
            self.overlay = None;
            return false;
        };

        let looking = toss_time.is_some_and(|toss| {
            let delta = t - toss;
            (-0.52..0.24).contains(&delta)
        });
        let bscale = screens
            .get(idx)
            .map_or(1.0, |&(_, sc)| sc)
            .round()
            .clamp(1.0, 2.0);

        let (x, y) = leg.sack(t);
        let s = leg.scale;
        let trail = (leg.width + 300. * s) / leg.duration / 1.8 + 30. * s;
        let width_pt = (trail + 280. * s).ceil() as i32;
        let height_pt = (180. * s).ceil() as i32;
        let left = (x - trail).floor() as i32;
        let top = (y - 48. * s).floor() as i32;

        let px_w = (width_pt as f32 * bscale).round().max(1.) as u32;
        let px_h = (height_pt as f32 * bscale).round().max(1.) as u32;
        if self
            .pixmap
            .as_ref()
            .is_none_or(|p| p.width() != px_w || p.height() != px_h)
        {
            self.pixmap = Pixmap::new(px_w, px_h);
        }
        let Some(pix) = self.pixmap.as_mut() else {
            return true;
        };
        pix.data_mut().fill(0);

        let local = effects::Route {
            left: (leg.left - left as f32) * bscale,
            top: (leg.top - top as f32) * bscale,
            width: leg.width * bscale,
            scale: leg.scale * bscale,
            ..leg
        };
        festive::sleigh(&mut pix.as_mut(), local, t, looking);

        let lo = (((leg.left - left as f32) * bscale).round() as i32).clamp(0, px_w as i32) as usize * 4;
        let hi = (((leg.left + leg.width - left as f32) * bscale).round() as i32)
            .clamp(0, px_w as i32) as usize
            * 4;
        if lo > 0 || hi < px_w as usize * 4 {
            for row in pix.data_mut().chunks_exact_mut(px_w as usize * 4) {
                row[..lo].fill(0);
                row[hi..].fill(0);
            }
        }

        let overlay = self.overlay.get_or_insert_with(|| Overlay::new(5));
        overlay.submit(left, top, width_pt, height_pt, pix, bscale);
        true
    }
}

pub struct PenguinLayer {
    clock: festive::SkateClock,
    bird: Option<Overlay>,
    bird_pix: Option<Pixmap>,
    cap: Option<Overlay>,
    cap_pix: Option<Pixmap>,
    bars: Vec<ScreenRect>,
}

impl Default for PenguinLayer {
    fn default() -> Self {
        Self {
            clock: festive::SkateClock::default(),
            bird: None,
            bird_pix: None,
            cap: None,
            cap_pix: None,
            bars: Vec::new(),
        }
    }
}

impl PenguinLayer {
    pub fn compute_intro(
        bars: &[ScreenRect],
        screens: &[ScreenRect],
        delivery: bool,
    ) -> Option<(effects::Route, f32)> {
        if !delivery || bars.is_empty() {
            return None;
        }
        let first = bars[0];
        let i = screens.iter().position(|m| {
            first.left >= m.left
                && first.right <= m.right
                && first.top >= m.top
                && first.bottom <= m.bottom
        })?;
        let leg = itinerary(screens)[i];
        let start = leg.release(first.left as f32 - 274. * leg.scale) + 0.38;
        Some((leg, start + 3.06))
    }

    pub fn update(
        &mut self,
        bars_with_scale: &[(ScreenRect, f32)],
        time: f64,
        seed: &RandomState,
        intro: Option<(effects::Route, f32)>,
        end: f32,
    ) {
        let bars: Vec<ScreenRect> = bars_with_scale.iter().map(|&(r, _)| r).collect();
        if bars.is_empty() {
            self.bird = None;
            self.cap = None;
            self.bars.clear();
            return;
        }
        if self.bars != bars {
            self.clock = festive::SkateClock::default();
            self.bars = bars.clone();
        }

        let s = bars.iter().copied().map(dock_bank_scale).fold(2.0_f32, f32::min);
        let width: i32 = bars.iter().map(|b| b.right - b.left).sum();
        if width < 100 {
            self.bird = None;
            self.cap = None;
            return;
        }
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
            self.bird = None;
            self.cap = None;
            return;
        }

        let elapsed = time - start as f64;
        let run = (catch - start) as f64;
        let clock_fn = |t: f64| {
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
        let seconds = clock_fn(elapsed.min(run)) + (elapsed - run).max(0.);
        let mut pose = if run > 0. && elapsed < run + 0.2 {
            let mut pose = festive::Skater::at(width as f32 / s, seconds);
            pose.intro(elapsed as f32, (elapsed - run) as f32);
            pose
        } else {
            self.clock
                .pose(width as f32 / s, seconds, seed, clock_fn(run) + 0.2)
        };
        pose.cap = festive::PenguinCap::pick(seed);
        let growth = (time as f32 / end).min(1.);

        // Draw penguin sprite
        let mut x = pose.x * s;
        let mut index = 0;
        while index + 1 < bars.len() && x >= (bars[index].right - bars[index].left) as f32 {
            x -= (bars[index].right - bars[index].left) as f32;
            index += 1;
        }
        let bar = bars[index];
        let bscale = bars_with_scale[index].1.round().clamp(1.0, 2.0);
        let adjacent = |a: ScreenRect, b: ScreenRect| a.right == b.left && a.top == b.top;
        let join_left = index > 0 && adjacent(bars[index - 1], bar);
        let join_right = index + 1 < bars.len() && adjacent(bar, bars[index + 1]);
        let span = (bar.right - bar.left) as f32;
        let depth = |b: ScreenRect, dx: f32| {
            let scale = dock_bank_scale(b);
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

        let size_pt = (88. * s).ceil() as i32;
        let height_pt = (116. * s).ceil() as i32;
        let px_w = (size_pt as f32 * bscale).round().max(1.) as u32;
        let px_h = (height_pt as f32 * bscale).round().max(1.) as u32;
        if self
            .bird_pix
            .as_ref()
            .is_none_or(|p| p.width() != px_w || p.height() != px_h)
        {
            self.bird_pix = Pixmap::new(px_w, px_h);
        }
        if let Some(pix) = self.bird_pix.as_mut() {
            pix.data_mut().fill(0);
            let left = (x - 44. * s).floor() as i32;
            pose.draw(
                &mut pix.as_mut(),
                (x - left as f32) * bscale,
                (height_pt as f32 - h * growth) * bscale,
                s * bscale,
            );
            let exit = if !join_left { x } else { span };
            let entry = if !join_right { span - x } else { span };
            let opacity = (exit.min(entry) / (42. * s)).clamp(0., 1.);
            if opacity < 1. {
                let w_us = px_w as usize;
                for (i, pixel) in pix.data_mut().chunks_exact_mut(4).enumerate() {
                    let dx = left + ((i % w_us) as f32 / bscale).floor() as i32;
                    if (!join_left && dx < 0) || (!join_right && dx >= bar.right - bar.left) {
                        pixel.fill(0);
                    } else {
                        for ch in pixel {
                            *ch = (*ch as f32 * opacity) as u8;
                        }
                    }
                }
            }
            let overlay = self.bird.get_or_insert_with(|| Overlay::new(3));
            overlay.submit(bar.left + left, bar.top - height_pt, size_pt, height_pt, pix, bscale);
        }

        // Draw loose / flying cap (during Santa's toss or penguin's cap chase)
        let loose = if let Some((sx, sy, u)) = gift {
            let dx = first.left as f32 + pose.x * s;
            let dy = first.top as f32 + (pose.y * growth - 34. - pose.lift) * s;
            let blend = u * u * (3. - 2. * u);
            Some((
                sx + (dx - sx) * blend + 54. * s * (u * std::f32::consts::PI).sin(),
                sy + (dy - sy) * u * u - 82. * s * u * (1. - u),
                22. * (u * std::f32::consts::TAU).sin(),
                1. + 0.65 * (1. - u),
                5, // Above sleigh/everything during toss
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
            let scale = dock_bank_scale(bar);
            Some((
                bar.left as f32 + offset,
                bar.top as f32
                    - festive::skating_depth(offset / scale) * scale * growth
                    - height * s,
                angle,
                1.,
                3,
            ))
        } else {
            None
        };

        if let Some((cx, cy, angle, zoom, level_kind)) = loose {
            let cap_pt = (84. * s).ceil() as i32;
            let cap_px = (cap_pt as f32 * bscale).round().max(1.) as u32;
            if self
                .cap_pix
                .as_ref()
                .is_none_or(|p| p.width() != cap_px || p.height() != cap_px)
            {
                self.cap_pix = Pixmap::new(cap_px, cap_px);
            }
            if let Some(pix) = self.cap_pix.as_mut() {
                pix.data_mut().fill(0);
                pose.cap.loose(
                    &mut pix.as_mut(),
                    cap_px as f32,
                    s * zoom * bscale,
                    angle,
                    pose.facing,
                );
                let overlay = self.cap.get_or_insert_with(|| Overlay::new(level_kind));
                overlay.set_level(level_kind);
                overlay.submit(
                    cx.round() as i32 - cap_pt / 2,
                    cy.round() as i32 - cap_pt / 2,
                    cap_pt,
                    cap_pt,
                    pix,
                    bscale,
                );
            }
        } else {
            self.cap = None;
        }
    }
}

pub struct WeatherLayer {
    handle: *mut c_void,
    monitors: Vec<ScreenRect>,
    delivery: bool,
}

impl Default for WeatherLayer {
    fn default() -> Self {
        Self {
            handle: std::ptr::null_mut(),
            monitors: Vec::new(),
            delivery: false,
        }
    }
}

impl Drop for WeatherLayer {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { ffi::ch_snow_destroy(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

impl WeatherLayer {
    pub fn ensure(
        &mut self,
        screens: &[(ScreenRect, f32)],
        seed: &RandomState,
        time: f64,
        delivery: bool,
    ) {
        let rects: Vec<ScreenRect> = screens.iter().map(|&(r, _)| r).collect();
        if !self.handle.is_null() && self.monitors == rects && self.delivery == delivery {
            return;
        }
        if !self.handle.is_null() {
            unsafe { ffi::ch_snow_destroy(self.handle) };
            self.handle = std::ptr::null_mut();
        }
        if rects.is_empty() {
            return;
        }

        let mut bounds = ScreenRect::default();
        for &r in &rects {
            bounds = bounds.union(r);
        }
        let routes = itinerary(&rects);
        let mut snow_screens = Vec::with_capacity(rects.len());
        let mut flake_specs = Vec::new();
        for (i, (&screen, route)) in rects.iter().zip(routes).enumerate() {
            let offset = flake_specs.len() as i32;
            let w = screen.width();
            let h = screen.height();
            for (x, y, depth, phase) in
                effects::flakes(w as f64, h as f64, time + 17. * i as f64, seed)
            {
                flake_specs.push(ffi::ChFlakeSpec { x, y, depth, phase });
            }
            let count = flake_specs.len() as i32 - offset;
            snow_screens.push(ffi::ChSnowScreen {
                left: screen.left,
                top: screen.top,
                width: w,
                height: h,
                clip_begin: route.release(screen.left as f32) as f64,
                clip_end: route.release(screen.right as f32) as f64,
                flake_offset: offset,
                flake_count: count,
            });
        }

        self.handle = unsafe {
            ffi::ch_snow_create(
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                snow_screens.as_ptr(),
                snow_screens.len() as i32,
                flake_specs.as_ptr(),
                time,
                delivery,
            )
        };
        self.monitors = rects;
        self.delivery = delivery;
    }
}
