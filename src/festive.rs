#[cfg(test)]
use crate::effects::FLIGHT;
use crate::effects::Route;
use std::sync::OnceLock;
use tiny_skia::*;

// The layered window uses premultiplied BGRA.
fn color(rgb: u32, alpha: u8) -> Color {
    Color::from_rgba8(rgb as u8, (rgb >> 8) as u8, (rgb >> 16) as u8, alpha)
}

fn fill(canvas: &mut PixmapMut, path: &Path, c: Color) {
    let mut paint = Paint::default();
    paint.set_color(c);
    canvas.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
}

fn dot(canvas: &mut PixmapMut, x: f32, y: f32, r: f32, c: Color) {
    fill(canvas, &PathBuilder::from_circle(x, y, r).unwrap(), c);
}

fn decode(bytes: &[u8]) -> Pixmap {
    let mut p = Pixmap::decode_png(bytes).unwrap();
    for px in p.data_mut().chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    p
}

pub fn sleigh(canvas: &mut PixmapMut, route: Route, time: f32, looking: bool) {
    if !(route.start..route.start + route.duration).contains(&time) {
        return;
    }
    static IMAGE: OnceLock<Pixmap> = OnceLock::new();
    static LOOK: OnceLock<Pixmap> = OnceLock::new();
    let sprite = if looking {
        LOOK.get_or_init(|| decode(include_bytes!(concat!(env!("OUT_DIR"), "/sleigh-look.png"))))
    } else {
        IMAGE.get_or_init(|| decode(include_bytes!(concat!(env!("OUT_DIR"), "/sleigh.png"))))
    };
    let (x, y) = route.sack(time);
    let s = route.scale;
    for i in 0..30 {
        let age = (time * 1.8 + i as f32 / 30.).fract();
        let (px, py) = route.sack(time - age / 1.8);
        let py = py + s * (36. + age * (18. + 26. * (i as f32 * 7.).sin()));
        let r = s * (1. - age) * (if i % 4 == 0 { 3.6 } else { 1.9 });
        if r < 0.25 {
            continue;
        }
        let c = color(0xffe483, (255. * (1. - age)) as u8);
        dot(canvas, px, py, r, c);
        if i % 4 == 0 {
            for (w, h) in [(r * 4., r * 0.7), (r * 0.7, r * 5.)] {
                // Use path coverage for subpixel sparkles to avoid the hairline rect rasterizer.
                let rect = Rect::from_xywh(px - w / 2., py - h / 2., w, h).unwrap();
                fill(canvas, &PathBuilder::from_rect(rect), c);
            }
        }
    }
    canvas.draw_pixmap(
        0,
        0,
        sprite.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bilinear,
            ..Default::default()
        },
        Transform::from_scale(s / 2., s / 2.).post_translate(x - 26. * s, y - 45. * s),
        None,
    );
}

// The lower blue edge stays just inside the top of the taskbar.
fn snow_depth(u: f32) -> f32 {
    7. + 2.6 * (u * 0.032).sin() + 1.6 * (u * 0.092).cos() + 0.8 * (u * 0.21).sin()
}

// Average the snow under both blades instead of following every small ridge.
pub fn skating_depth(x: f32) -> f32 {
    0.25 * (snow_depth(x - 13.) + 2. * snow_depth(x) + snow_depth(x + 13.))
}

pub fn drift(canvas: &mut PixmapMut, x: f32, y: f32, width: f32, scale: f32, growth: f32) {
    if growth <= 0. {
        return;
    }
    let n = (width / (6. * scale)).ceil() as usize;
    for (offset, rgb) in [(2., 0x94c7eb), (0., 0xe0f4ff), (-2., 0xffffff)] {
        let mut path = PathBuilder::new();
        path.move_to(x, y + offset * scale);
        for i in 0..=n {
            let dx = width * i as f32 / n as f32;
            let u = dx / scale;
            let depth = snow_depth(u);
            path.line_to(x + dx, y + (offset - depth * growth) * scale);
        }
        path.line_to(x + width, y + offset * scale);
        path.close();
        fill(
            canvas,
            &path.finish().unwrap(),
            color(rgb, (growth * 255.).min(245.) as u8),
        );
    }
}

#[test]
fn sleigh_exits_and_snow_builds() {
    let route = Route {
        start: 0.,
        duration: FLIGHT,
        left: 0.,
        top: 0.,
        width: 800.,
        scale: 1.,
    };
    let mut image = Pixmap::new(800, 240).unwrap();
    sleigh(&mut image.as_mut(), route, FLIGHT, false);
    assert!(image.data().iter().all(|&b| b == 0));
    sleigh(&mut image.as_mut(), route, 2.25, false);
    assert!(image.pixel(330, 90).unwrap().alpha() > 0);
    let mut bank = Pixmap::new(800, 40).unwrap();
    let mut previous = 0;
    for growth in [0.25, 0.5, 1.] {
        bank.fill(Color::TRANSPARENT);
        drift(&mut bank.as_mut(), 0., 32., 800., 1., growth);
        let area = bank.pixels().iter().filter(|p| p.alpha() > 0).count();
        assert!(area > previous);
        previous = area;
    }
    if let Some(path) = std::env::var_os("CHRISTMAS_PREVIEW") {
        image.draw_pixmap(
            0,
            188,
            bank.as_ref(),
            &Default::default(),
            Transform::identity(),
            None,
        );
        for p in image.data_mut().chunks_exact_mut(4) {
            p.swap(0, 2);
            let bg = 255 - p[3] as u16;
            for (ch, v) in p.iter_mut().zip([17u16, 35, 62]) {
                *ch += (v * bg / 255) as u8;
            }
            p[3] = 255;
        }
        image.save_png(path).unwrap();
    }
}

// All indices except Gold match the SVG brim coordinates in paint.rs.
#[derive(Clone, Copy, PartialEq)]
pub enum PenguinCap {
    Red,
    Elf,
    Deer,
    Moon,
    Candy,
    Bunny,
    Pine,
    Pudding,
    Cat,
    Bow,
    Gold,
}

impl PenguinCap {
    pub fn pick(seed: &std::hash::RandomState) -> Self {
        use std::hash::BuildHasher;
        // The app replaces this seed only when starting a new decoration session.
        match seed.hash_one("penguin-cap") % 100 {
            0..=23 => Self::Red,
            24..=43 => Self::Deer,
            44..=58 => Self::Elf,
            59..=63 => Self::Bunny,
            64..=68 => Self::Pine,
            69..=73 => Self::Pudding,
            74..=78 => Self::Cat,
            79..=83 => Self::Bow,
            84..=93 => Self::Candy,
            94..=98 => Self::Moon,
            _ => Self::Gold,
        }
    }

    fn image(self) -> &'static Pixmap {
        const COUNT: usize = PenguinCap::Gold as usize + 1;
        static CACHE: [OnceLock<Pixmap>; COUNT] = [const { OnceLock::new() }; COUNT];
        static DATA: [&[u8]; COUNT] = include!(concat!(env!("OUT_DIR"), "/caps.rs"));
        CACHE[self as usize].get_or_init(|| decode(DATA[self as usize]))
    }

    // Local origin is the middle of the brim. Use the same art for the flying
    // cap and both body poses, including the mirrored return trip.
    fn brim(self) -> Transform {
        let (x, y, slope) = if self == Self::Gold {
            (111., 109., 0.)
        } else {
            crate::paint::BRIMS[self as usize]
        };
        let scale = match self {
            Self::Deer => 0.31,
            Self::Gold => 0.35,
            _ => 0.34,
        };
        Transform::from_translate(-x / 2., -y / 2.)
            .post_scale(scale, scale)
            .post_rotate(-slope)
    }

    pub fn loose(self, canvas: &mut PixmapMut, size: f32, s: f32, angle: f32, facing: f32) {
        let tr = self
            .brim()
            .post_translate(0., 2.)
            .post_scale(facing * s, s)
            .post_rotate(angle * facing)
            .post_translate(size / 2., size / 2.);
        canvas.draw_pixmap(
            0,
            0,
            self.image().as_ref(),
            &PixmapPaint {
                quality: FilterQuality::Bilinear,
                ..Default::default()
            },
            tr,
            None,
        );
    }

    fn worn(self, prone: bool, body: Transform) -> Transform {
        let (x, y, angle) = if prone {
            (46., 21., 7.)
        } else {
            (26., 15., -3.)
        };
        self.brim()
            .post_rotate(angle)
            .post_translate(x, y)
            .post_scale(3., 3.)
            .post_concat(body)
    }
}

const LANDING_TIME: f32 = 1.18;
const BOOST_SECONDS: f64 = 3.0;
const RAMP_SECONDS: f64 = 0.35;
const EXTRA_SPEED: f64 = 0.65;

// Integrate the speed boost into distance only. The landing animation and the
// three-second timer stay on real time, even when crossing monitor boundaries.
#[derive(Default)]
pub struct SkateClock {
    extra: f64,
    landing: Option<f64>,
    clear_until: f64,
}

impl SkateClock {
    pub fn pose(
        &mut self,
        width: f32,
        seconds: f64,
        seed: &std::hash::RandomState,
        intro_end: f64,
    ) -> Skater {
        if let Some(landing) = self.landing {
            let t = (seconds - landing).max(0.);
            if t < BOOST_SECONDS {
                let ramp = |v: f64| {
                    let u = v.clamp(0., RAMP_SECONDS);
                    u * u / (2. * RAMP_SECONDS) + (v - RAMP_SECONDS).max(0.)
                };
                let gain = EXTRA_SPEED * (ramp(t) - ramp(t - BOOST_SECONDS + RAMP_SECONDS));
                let mut pose = Skater::at(width, seconds + self.extra + gain);
                pose.boost = (t.min(BOOST_SECONDS - t) / RAMP_SECONDS).min(1.) as f32;
                if t < 1.30 {
                    pose.front_flip(LANDING_TIME + t as f32, false);
                }
                pose.wobble += 0.24 * pose.boost;
                return pose;
            }
            self.extra += EXTRA_SPEED * (BOOST_SECONDS - RAMP_SECONDS);
            self.clear_until = landing + BOOST_SECONDS + self.extra;
            self.landing = None;
        }
        let travel = seconds + self.extra;
        let mut pose = Skater::at(width, travel);
        pose.skating_action(travel, seed, intro_end, self.clear_until.max(intro_end));
        if let Some(age) = pose.landed {
            self.landing = Some(seconds - age as f64);
        }
        pose
    }
}

pub struct Skater {
    pub cap: PenguinCap,
    landed: Option<f32>,
    boost: f32,
    pub x: f32,
    pub y: f32,
    pub facing: f32,
    pub bare: bool,
    pub chase: Option<(f32, f32, f32)>,
    stride: f32,
    sparkle: f32,
    call: f32,
    crouch: f32,
    kick: f32,
    jump: f32,
    phase: f32,
    leg_duration: f64,
    pub lift: f32,
    roll: f32,
    spray: f32,
    tilt: f32,
    slide: f32,
    impact: f32,
    wobble: f32,
}

impl Skater {
    // Coordinates are in snowbank units, relative to the top left of the taskbar.
    pub fn at(width: f32, seconds: f64) -> Self {
        let span = width - 88.;
        let duration = (span / 145.).max(2.) as f64;
        let t = (seconds % (2. * duration)) / duration;
        let facing = if t < 1. { 1. } else { -1. };
        let u = t.fract() as f32;
        // Brake at the ends and hop through the reversal.
        let ramp = (0.55 / duration) as f32;
        let edge = u.min(1. - u);
        let d = if edge < ramp {
            edge * edge / (2. * ramp)
        } else {
            edge - ramp / 2.
        };
        let d = d / (1. - ramp);
        let x = 44.
            + span
                * if (u < 0.5) == (facing > 0.) {
                    d
                } else {
                    1. - d
                };
        let jump = (1. - (edge * duration as f32 / 0.29).powi(2)).max(0.);
        let phase = (seconds % 1.12 / 1.12) as f32;
        let kick = (phase * std::f32::consts::TAU).sin().max(0.).powi(2);
        Self {
            x,
            y: -skating_depth(x),
            cap: PenguinCap::Red,
            landed: None,
            boost: 0.,
            facing,
            bare: false,
            chase: None,
            stride: 0.,
            sparkle: 0.,
            call: 0.,
            crouch: 0.,
            kick,
            jump,
            phase,
            leg_duration: duration,
            lift: 0.,
            roll: 0.,
            spray: 0.,
            tilt: 0.,
            slide: 0.,
            impact: 0.,
            wobble: 0.,
        }
    }

    pub fn intro(&mut self, time: f32, catch: f32) {
        self.run(time, catch);
        // The last apex is the cue for Santa to look back, 0.52 s before release.
        let delta = catch + 1.43;
        if delta < -1.88 {
            // Shorter strides and a falling cadence share the slowdown in paint.rs.
            let tired = ((time - 0.26) / 0.84).clamp(0., 1.);
            let phase = 17. * time - 4. * 0.84 * tired * tired;
            self.stride = phase.sin() * (1. - tired);
            self.lift = 2.5 * self.stride.abs();
            let breath = ((time - 0.72) / 0.46).clamp(0., 1.);
            let sag = (std::f32::consts::PI * breath).sin();
            self.crouch = 0.46 * sag;
            let look_up = ((time - 1.02) / 0.16).clamp(0., 1.);
            self.wobble =
                (0.12 + 0.09 * self.stride + 0.51 * sag) * (1. - look_up) - 0.33 * look_up;
            return;
        }
        if delta > -0.10 {
            let resume = ((delta + 0.10) / 0.30).clamp(0., 1.);
            self.stride *= resume;
            self.lift *= resume;
            self.wobble = -0.33 + (self.wobble + 0.33) * resume;
            return;
        }
        self.stride = 0.;
        self.lift = 0.;
        self.wobble = -0.33;
        for (apex, half, height) in [(-1.58, 0.18, 12.), (-1.115, 0.205, 21.), (-0.52, 0.28, 32.)] {
            let u = (delta - apex) / half;
            let arc = (1. - u * u).max(0.);
            let edge = (delta - apex).abs() - half;
            self.crouch = self
                .crouch
                .max((1. - ((edge - 0.035) / 0.075).abs()).max(0.));
            if arc > 0. {
                self.lift = height * arc;
                self.call = arc * height / 32.;
                self.wobble = -0.33 - 0.40 * arc;
                self.stride = 0.65 * arc;
            }
            let landed = delta - apex - half;
            if (0.0..0.15).contains(&landed) {
                self.spray = landed;
            }
        }
    }

    pub fn run(&mut self, time: f32, catch: f32) {
        self.bare = catch < 0.;
        if catch >= 0. {
            self.sparkle = (1. - catch / 0.20).max(0.);
        }
        let u = (catch / 0.20).clamp(0., 1.);
        let glide = u * u * (3. - 2. * u);
        self.stride = (time * 22.).sin() * (1. - glide);
        self.kick *= glide;
        self.wobble = -0.26 * (1. - glide) + 0.12 * self.stride;
        self.lift = 3. * self.stride.abs() + 9. * (1. - (catch / 0.19).powi(2)).max(0.).powi(2);
    }

    fn front_flip(&mut self, t: f32, failed: bool) {
        let ease = |v: f32| {
            let u = v.clamp(0., 1.);
            u * u * (3. - 2. * u)
        };
        let arc = |v: f32| (4. * v * (1. - v)).max(0.);
        let flight = ((t - 0.34) / 0.84).clamp(0., 1.);
        let landed = t - LANDING_TIME;
        let takeoff = ease(t / 0.28);
        self.crouch = takeoff * (1. - ease((t - 0.25) / 0.11));
        let normal_kick = self.kick;
        self.kick *= 1. - takeoff;
        self.lift = 39. * arc(flight);
        self.roll = 360. * ease(flight);
        self.wobble = 0.38 * self.crouch;
        self.spray = if landed < 0. { t - 0.34 } else { landed };
        if failed {
            // Too much forward momentum: pitch past the blades and land belly first.
            let rise = 2.56;
            self.tilt = ease((flight - 0.71) / 0.29) * (1. - ease((t - rise) / 0.48));
            self.slide = ease((self.tilt - 0.62) / 0.36);
            self.impact = (1. - ((landed - 0.04) / 0.12).abs()).max(0.);
            self.lift += 5. * arc((landed - 0.06) / 0.25) + 3. * arc((t - rise) / 0.46);
        } else if landed >= 0. {
            self.landed = Some(landed);
            // Absorb the landing, then hold a one-foot glide.
            self.crouch = 0.72 * arc(landed / 0.24);
            self.sparkle = (1. - landed / 0.46).max(0.);
            let glide = ease(landed / 0.27) * (1. - ease((landed - 0.76) / 0.31));
            self.kick = glide;
            self.wobble = 0.35 * glide;
        }
        let recover = ease((t - if failed { 3.04 } else { 2.25 }) / 0.22);
        self.kick += recover * normal_kick;
    }

    fn skating_action(
        &mut self,
        seconds: f64,
        seed: &std::hash::RandomState,
        intro_end: f64,
        clear_until: f64,
    ) {
        use std::hash::BuildHasher;
        // Schedule complete tricks within each crossing so a turn never cuts a roll short.
        let slots = (self.leg_duration / 9.).round().max(1.);
        let interval = self.leg_duration / slots;
        if interval < 4.5 {
            return;
        }
        let slot = (seconds / interval).floor() as u64;
        let bits = seed.hash_one(("penguin", slot));
        // Choose the action and its outcome once per slot, never once per frame.
        if seed.hash_one(("front-flip", slot)) % 100 < 40 {
            let failed = seed.hash_one(("flip-landing", slot)) % 100 < 30;
            // Keep the chosen takeoff fixed after a boost, even in a long slot.
            let earliest = (intro_end - slot as f64 * interval).max(0.55);
            // Prefer enough runway after both outcomes, without biasing the failure rate.
            let runway = LANDING_TIME as f64
                + BOOST_SECONDS
                + EXTRA_SPEED * (BOOST_SECONDS - RAMP_SECONDS)
                + 0.55;
            let latest = (interval - runway).max(earliest).min(interval - 3.85);
            if earliest <= latest {
                let start = earliest + (latest - earliest) * (bits & 255) as f64 / 255.;
                if slot as f64 * interval + start < clear_until {
                    return;
                }
                let t = (seconds % interval - start) as f32;
                if (0.0..=3.26).contains(&t) {
                    self.front_flip(t, failed);
                }
            }
            return;
        }
        let unit = |shift: u32| ((bits >> shift) & 255) as f32 / 255.;
        let loses_cap = unit(32) < 0.08;
        let tumble = !loses_cap && unit(16) < 0.38;
        let landing = if tumble { 1.56 } else { 0.86 };
        let rise = if loses_cap {
            2.85
        } else {
            (landing + 1.15 + 1.4 * unit(8)).min(interval as f32 - 1.6)
        };
        let start = 0.55 + (interval as f32 - rise - 1.6).max(0.) * unit(0);
        let t = (seconds % interval) as f32 - start;
        if t < 0. || t > rise + 0.52 || seconds - (t as f64) < clear_until {
            return;
        }
        let ease = |v: f32| {
            let u = v.clamp(0., 1.);
            u * u * (3. - 2. * u)
        };
        let arc = |v: f32| (4. * v * (1. - v)).max(0.);
        let flight = (t - 0.36) / 0.50;
        let get_up = if loses_cap { 1.18 } else { rise };
        let recover = ease((t - get_up) / 0.52);
        self.wobble = (t * 24.).sin() * ease(t / 0.09) * (1. - ease(flight * 3.));
        self.tilt = ease(flight) * (1. - recover);
        self.slide = ease((self.tilt - 0.67) / 0.31);
        self.kick = (self.kick + self.wobble.abs() + arc(flight)).min(1.) * (1. - self.tilt);

        // Low ballistic hop, then a small rebound on the belly. The first impact
        // can carry the skater through a full forward roll before settling.
        let contact = t - 0.86;
        let after = t - landing;
        self.lift = (12. + 5. * unit(24)) * arc(flight)
            + 5. * arc((after - 0.06) / 0.24)
            + 3. * arc((t - get_up) / 0.48);
        if tumble {
            let u = ((contact - 0.05) / 0.65).clamp(0., 1.);
            self.roll = 360. * (0.65 * u + 0.35 * ease(u));
            // Raise the rotation centre as the long axis approaches vertical.
            self.lift += 11. * self.roll.to_radians().sin().abs() + 3. * arc(u);
        }
        let squash = |age: f32| (1. - ((age - 0.035) / 0.105).abs()).max(0.);
        self.impact = squash(contact).max(squash(after));
        self.spray = if after >= 0. { after } else { contact };
        if loses_cap && contact >= 0. {
            let catch = 3.02;
            let close = ease((t - 1.64) / (catch - 1.64));
            // Lose speed on impact, then regain that distance during the sprint.
            self.x -= self.facing * 64. * ease(contact / 0.8) * (1. - close);
            self.y = -skating_depth(self.x);
            self.bare = t < catch;
            if t >= 1.70 && t < catch + 0.20 {
                self.run(t, t - catch);
            }
            if self.bare {
                let fly = ease(contact / 0.88);
                let gap = (14. + 107. * fly) * (1. - close);
                let height = 26.
                    + 37. * arc(contact / 0.88)
                    + 6. * (contact * 9.).sin() * fly * (1. - close)
                    + (8. + self.lift) * close;
                self.chase = Some((
                    gap,
                    height,
                    360. * fly + 18. * (contact * 9.).sin() * (1. - close),
                ));
            }
        }
    }

    fn cap_trail(&self, canvas: &mut PixmapMut, x: f32, feet: f32, s: f32) {
        use PenguinCap::*;
        if self.bare {
            return;
        }
        let rolling = self.roll > 0. && self.roll < 360.;
        let (rgb, power) = match self.cap {
            Gold => (0xffd43b, 1.),
            Moon => (0xd2a2ff, 0.95),
            Bunny => (0xff99c9, 0.9),
            Pine => (0x86ffcc, 0.9),
            Pudding => (0xffb86c, self.boost),
            Cat => (0xffcf75, 0.9),
            Bow => (0xff5471, 0.9),
            Elf => (0x64ff99, self.boost),
            Deer => (
                0xffd761,
                if rolling || self.sparkle > 0. {
                    1.
                } else {
                    self.boost
                },
            ),
            Candy if rolling => (0xff4055, 1.),
            _ => return,
        };
        if power < 0.02 {
            return;
        }
        for i in 0..5 {
            let u = (self.phase * 2. + i as f32 / 5.).fract();
            let dx = x - self.facing * s * (13. + 26. * u);
            let dy = feet - s * (9. + 6. * (i % 3) as f32 + 10. * u);
            let pulse = (std::f32::consts::PI * u).sin() * power;
            if pulse < 0.04 {
                continue;
            }
            let alpha = (pulse * 250.) as u8;
            let r = (1.6 + pulse * 1.6) * s;
            let c = color(rgb, alpha);
            match self.cap {
                Elf | Pudding => dot(canvas, dx, dy, r * 0.65, c),
                Candy => {
                    for side in [-1., 1.] {
                        dot(canvas, dx + side * r, dy, r * 0.51, c);
                    }
                    dot(canvas, dx, dy, r * 0.85, color(0xfff9e8, alpha));
                    dot(canvas, dx, dy, r * 0.5, c);
                }
                Bunny | Bow => {
                    for j in 0..6 {
                        let a = j as f32 * std::f32::consts::PI / 3. + u * 2.;
                        dot(
                            canvas,
                            dx + r * 0.68 * a.cos(),
                            dy + r * 0.68 * a.sin(),
                            r * 0.28,
                            c,
                        );
                    }
                    dot(canvas, dx, dy, r * 0.43, color(0xffffff, alpha));
                }
                _ => {
                    let mut star = PathBuilder::new();
                    star.move_to(dx, dy - r * 1.35);
                    for (a, b) in [
                        (0.3, -0.3),
                        (1., 0.),
                        (0.3, 0.3),
                        (0., 1.35),
                        (-0.3, 0.3),
                        (-1., 0.),
                        (-0.3, -0.3),
                    ] {
                        star.line_to(dx + r * a, dy + r * b);
                    }
                    star.close();
                    fill(canvas, &star.finish().unwrap(), c);
                    dot(canvas, dx, dy, r * 0.28, color(0xfffbe2, alpha));
                }
            }
        }
    }

    pub fn draw(&self, canvas: &mut PixmapMut, x: f32, y: f32, s: f32) {
        static BARE: OnceLock<Pixmap> = OnceLock::new();
        static PRONE: OnceLock<Pixmap> = OnceLock::new();
        static CALLING: OnceLock<Pixmap> = OnceLock::new();
        let body = if self.call > 0.05 {
            CALLING.get_or_init(|| decode(include_bytes!(concat!(env!("OUT_DIR"), "/calling.png"))))
        } else {
            BARE.get_or_init(|| decode(include_bytes!(concat!(env!("OUT_DIR"), "/bare.png"))))
        };
        let dir = self.facing * s;
        let feet = y - s * (11. * self.jump + self.lift);
        // Keep boots and body together for both upright flips and belly rolls.
        let pivot = feet - (22. - 6. * self.slide) * s;
        let spin = Transform::from_translate(-x, -pivot)
            .post_rotate(self.facing * self.roll)
            .post_translate(x, pivot);
        let oval = |canvas: &mut PixmapMut, cx: f32, cy: f32, w: f32, h: f32, c| {
            let rect = Rect::from_xywh(cx - w * s, cy - h * s, 2. * w * s, 2. * h * s).unwrap();
            fill(canvas, &PathBuilder::from_oval(rect).unwrap(), c);
        };
        oval(
            canvas,
            x,
            y,
            15. - 5. * self.jump + 7. * self.slide - 0.35 * self.lift,
            1.7,
            color(0x518ac1, 105),
        );
        // Keep each snow particle on its own trajectory as the spray thickens.
        self.cap_trail(canvas, x, feet, s);
        if self.boost > 0.001 {
            for i in 0..3 {
                let u = (self.phase * 4. + i as f32 / 3.).fract();
                let trail = 16. + 17. * u;
                let alpha = 185. * self.boost * (std::f32::consts::PI * u).sin();
                oval(
                    canvas,
                    x - dir * trail,
                    feet - s * (7. + i as f32 * 6.),
                    (5. + 4. * u) * self.boost,
                    0.85,
                    color(0xb9edff, alpha as u8),
                );
            }
        }
        let flakes = 6. + self.slide * 5. + self.impact * 12. + self.boost * 5.;
        for i in 0..flakes.ceil() as usize {
            let strength = (flakes - i as f32).min(1.);
            let a = (self.phase * 2. + i as f32 * 0.618034).fract();
            dot(
                canvas,
                x - dir * (11. + 26. * a + self.slide * 9. * (1. - a)),
                y - s * (2. + a * (1. - a) * (18. + 6. * (i % 6) as f32 + self.impact * 49.)),
                s * (1.6 - a),
                color(0xe2faff, (230. * strength * (1. - a)) as u8),
            );
        }
        if (0.0..0.36).contains(&self.spray) && self.spray > 0. {
            for i in 0..16 {
                let u = (self.spray / (0.23 + 0.04 * (i % 4) as f32)).min(1.);
                let side = if i % 2 == 0 { -1. } else { 1. };
                let travel = 13. + (14. + (i % 5) as f32 * 3.) * u;
                let height = 4. * u * (1. - u) * (8. + (i % 7) as f32 * 2.5);
                dot(
                    canvas,
                    x + dir * side * travel,
                    y - s * (2. + height),
                    s * (2.1 - u),
                    color(0xf1fbff, (245. * (1. - u)) as u8),
                );
            }
        }
        let boot = |canvas: &mut PixmapMut, cx: f32, cy: f32, w: f32, h: f32, rgb| {
            let rect = Rect::from_xywh(cx - w * s, cy - h * s, 2. * w * s, 2. * h * s).unwrap();
            let shape = PathBuilder::from_oval(rect)
                .unwrap()
                .transform(spin)
                .unwrap();
            fill(canvas, &shape, color(rgb, 255));
        };
        for (dx, lift) in [(-6. - 6. * self.kick, 6. * self.kick), (7., 0.)] {
            let step = dx.signum() * self.stride;
            let dx = dx + 7. * step;
            let lift = lift + 5. * (-step).max(0.);
            let wiggle = (self.phase * std::f32::consts::TAU * 2.).sin();
            let bx = x + dir * (dx * (1. - self.tilt) - (21. - dx * 0.24) * self.tilt);
            let by = feet - s * (lift + self.tilt * (4. + dx.signum() * (3. + wiggle * 2.)));
            boot(canvas, bx, by - s, 7., 1.25, 0x41658a);
            boot(canvas, bx, by - 3.9 * s, 5.8, 2.7, 0xffa122);
            boot(canvas, bx + 6. * dir, by - 2. * s, 1.25, 1.25, 0x41658a);
        }
        let draw = |canvas: &mut PixmapMut, image: &Pixmap, tr, opacity| {
            canvas.draw_pixmap(
                0,
                0,
                image.as_ref(),
                &PixmapPaint {
                    quality: FilterQuality::Bilinear,
                    opacity,
                    ..Default::default()
                },
                tr,
                None,
            );
        };
        if self.slide < 1. {
            let angle = 5. * self.kick - 9. * self.jump + self.wobble * 24. + 76. * self.tilt;
            let sx = dir * (1. + 0.14 * self.crouch);
            let sy = s * (1. - 0.23 * self.crouch);
            let tr = Transform::from_scale(sx / 3., sy / 3.)
                .post_translate(-24. * sx, -25. * sy)
                .post_rotate(self.facing * angle)
                .post_translate(x, feet - 22. * sy + s * (-self.kick + 7. * self.tilt))
                .post_concat(spin);
            draw(canvas, body, tr, 1. - self.slide);
            if !self.bare {
                draw(
                    canvas,
                    self.cap.image(),
                    self.cap.worn(false, tr),
                    1. - self.slide,
                );
            }
        }
        if self.slide > 0. {
            let belly = PRONE.get_or_init(|| {
                decode(include_bytes!(concat!(env!("OUT_DIR"), "/bare-slide.png")))
            });
            let bob = (self.phase * std::f32::consts::TAU).sin();
            let sy = s * (1. - 0.26 * self.impact + 0.022 * bob);
            let tr = Transform::from_scale(dir * (1. + 0.12 * self.impact) / 3., sy / 3.)
                .post_translate(-32. * dir * (1. + 0.12 * self.impact), -47. * sy)
                .post_rotate(self.facing * (bob * 2. + 5. * self.impact))
                .post_translate(x, feet)
                .post_concat(spin);
            draw(canvas, belly, tr, self.slide);
            if !self.bare {
                draw(
                    canvas,
                    self.cap.image(),
                    self.cap.worn(true, tr),
                    self.slide,
                );
            }
        }
        if self.call > 0.05 {
            // Three outlined golden accents, readable on light and dark wallpapers.
            for (dx, dy) in [(0.03_f32, -1.0_f32), (0.61, -0.80), (0.94, -0.34)] {
                let reach = 8. + 5. * self.call;
                let x0 = x + (10. + dx * reach) * dir;
                let y0 = feet - (35. - dy * reach) * s;
                let len = 4. + 7. * self.call;
                let mut ray = PathBuilder::new();
                ray.move_to(x0, y0);
                ray.line_to(x0 + len * dx * dir, y0 + len * dy * s);
                let ray = ray.finish().unwrap();
                for (width, rgb) in [(4.6, 0x70331d), (2.7, 0xffdc50)] {
                    let mut paint = Paint::default();
                    paint.set_color(color(rgb, (255. * (self.call * 4.).min(1.)) as u8));
                    canvas.stroke_path(
                        &ray,
                        &paint,
                        &Stroke {
                            width: s * width,
                            line_cap: LineCap::Round,
                            ..Default::default()
                        },
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
        if self.sparkle > 0. {
            let r = 3.5 * self.sparkle.sqrt();
            for (dx, dy) in [(-21., 40.), (4., 51.), (22., 37.)] {
                let cx = x + dx * dir * (1.3 - 0.3 * self.sparkle);
                let cy = feet - (dy + 6. * (1. - self.sparkle)) * s;
                let gold = color(0xffe071, (255. * self.sparkle.sqrt()) as u8);
                oval(canvas, cx, cy, r, r * 0.28, gold);
                oval(canvas, cx, cy, r * 0.28, r * 1.3, gold);
            }
        }
    }
}

#[test]
fn penguin_skates_both_ways_and_returns() {
    let width = 523.;
    let start = Skater::at(width, 0.);
    let turn = Skater::at(width, 3.);
    assert_eq!(start.facing, -turn.facing);
    assert_eq!(turn.jump, 1.);
    assert_eq!(start.x, Skater::at(width, 6.).x);
    let preview = std::env::var_os("PENGUIN_PREVIEW");
    for i in 0..180 {
        let pose = Skater::at(width, i as f64 / 30.);
        assert!((44.0..=width - 44.).contains(&pose.x));
        let mut sprite = Pixmap::new(88, 88).unwrap();
        pose.draw(&mut sprite.as_mut(), 44., 88. + pose.y, 1.);
        assert!(sprite.pixels().iter().filter(|p| p.alpha() > 128).count() > 500);
        assert!(sprite.pixels()[..88].iter().all(|p| p.alpha() == 0));
        if let Some(dir) = &preview {
            let mut frame = Pixmap::new(1046, 220).unwrap();
            frame.fill(color(0x152b4b, 255));
            drift(&mut frame.as_mut(), 0., 194., 1046., 2., 1.);
            pose.draw(&mut frame.as_mut(), pose.x * 2., 194. + pose.y * 2., 2.);
            for pixel in frame.data_mut().chunks_exact_mut(4) {
                pixel.swap(0, 2);
            }
            frame
                .save_png(std::path::Path::new(dir).join(format!("{i:03}.png")))
                .unwrap();
        }
    }
}
