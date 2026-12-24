use crate::art::Hat;
use std::hash::{BuildHasher, RandomState};
use tiny_skia::PixmapMut;

use std::time::Instant;

const DELAY: f32 = 0.45;
const FALL: f32 = 2.0;
const SPREAD: f32 = 0.65;
pub const END: f32 = DELAY + FALL + SPREAD + 0.52;

pub const FLIGHT: f32 = 4.5;
pub const LANDING: f32 = 1.85 + 0.52;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Route {
    pub start: f32,
    pub duration: f32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub scale: f32,
}
impl Route {
    // The sack sits 26 units from the left edge of the 300-unit sleigh.
    pub fn release(self, x: f32) -> f32 {
        self.start
            + self.duration
                * ((x - self.left + 274. * self.scale) / (self.width + 300. * self.scale))
                    .clamp(0., 1.)
    }
    pub fn sack(self, t: f32) -> (f32, f32) {
        let u = (t - self.start) / self.duration;
        (
            self.left - 274. * self.scale + u * (self.width + 300. * self.scale),
            self.top + (94. + 17. * ((t - self.start) * 12. / FLIGHT).sin()) * self.scale,
        )
    }
}

// Consume at most 50 ms per rendered frame. Never accumulate catch-up debt
// when capture or the compositor blocks the UI thread.
#[derive(Default)]
pub struct Clock {
    previous: Option<Instant>,
    pub seconds: f64,
}
impl Clock {
    pub fn tick(&mut self, now: Instant) {
        if let Some(previous) = self.previous.replace(now) {
            let dt = now.duration_since(previous).as_secs_f64();
            // Once the intro has finished, the idle timer may run at 5 Hz.
            self.seconds += if self.seconds >= END as f64 {
                dt
            } else {
                dt.min(0.05)
            };
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub angle: f32,
    pub scale: f32,
}

fn unit(bits: u64, shift: u32) -> f32 {
    ((bits >> shift) & 255) as f32 / 255.0
}

// Anchor at the brim so varying the scale keeps the hat on the icon.
pub fn pose(h: Hat, top: i32, time: f32, seed: &RandomState, route: Option<Route>) -> Pose {
    let bits = seed.hash_one((h.x, h.y));
    let width = h.width as f32;
    let x = h.x as f32 + width * 0.5;
    let y = h.y as f32 + h.height() as f32 * 0.75;
    let delay = DELAY * unit(bits, 16);
    let duration = FALL + SPREAD * unit(bits, 24);
    let (delay, duration, origin) = if let Some(route) = route {
        let delay = route.release(x);
        (delay, 1.25 + 0.6 * unit(bits, 24), route.sack(delay).1)
    } else {
        (delay, duration, top as f32 - width)
    };
    let t = time - delay;
    let progress = (t / duration).clamp(0., 1.);
    // Cubic Hermite easing keeps some impact speed for the first bounce.
    let air = (1. - progress) * (1. + progress * (0.55 - 1.25 * progress));
    let bounce = |phase: f32| {
        let u = phase.clamp(0., 1.);
        4. * u * (1. - u)
    };
    let landed = t - duration;
    let lift = 0.34 * bounce(landed / 0.32) + 0.12 * bounce((landed - 0.32) / 0.2);
    let spin = 2. * unit(bits, 32) - 1.;
    Pose {
        x: x + spin * width * (progress * std::f32::consts::PI).sin() * air,
        y: y - (y - origin) * air - width * lift,
        angle: h.tilt
            + (unit(bits, 0) - 0.5) * if h.width < 20 { 8. } else { 14. }
            + spin * (145. * air - 24. * lift),
        scale: (0.96 + 0.08 * unit(bits, 8))
            * if route.is_some() {
                (t / 0.28).clamp(0., 1.)
            } else {
                1.
            },
    }
}

pub fn flakes(
    w: f64,
    h: f64,
    time: f64,
    seed: &RandomState,
) -> impl Iterator<Item = (f32, f32, f32, f32)> {
    (0..((w * h / 16000.) as usize).clamp(24, 600)).map(move |i| {
        let bits = seed.hash_one(i);
        let depth = unit(bits, 0) as f64;
        let phase = unit(bits, 8) as f64 * std::f64::consts::TAU;
        let phase = (time * (0.55 + depth * 0.4) + phase).rem_euclid(std::f64::consts::TAU);
        let wind = phase.sin() * (14. + depth * 25.);
        let x =
            ((bits >> 32) as f64 / u32::MAX as f64 * w + wind + time * 7.).rem_euclid(w + 8.) - 4.;
        let y = (((bits >> 16) & 65535) as f64 / 65535. * h + time * (32. + depth * 65.))
            .rem_euclid(h + 8.)
            - 4.;
        (x as f32, y as f32, depth as f32, phase as f32)
    })
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
#[derive(Default)]
pub struct Snow {
    saved: Vec<(usize, [u8; 4])>,
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
impl Snow {
    pub fn restore(&mut self, canvas: &mut PixmapMut<'_>) {
        let pixels = canvas.data_mut();
        // Overlapping flakes must be undone in reverse draw order.
        for (offset, color) in self.saved.drain(..).rev() {
            pixels[offset..offset + 4].copy_from_slice(&color);
        }
    }

    pub fn draw(
        &mut self,
        canvas: &mut PixmapMut<'_>,
        time: f64,
        seed: &RandomState,
        opacity: f32,
        visible: impl Fn(f32, f32) -> bool,
    ) {
        let w = canvas.width() as f64;
        let h = canvas.height() as f64;
        let pixels = canvas.data_mut();
        for (x, y, depth, _) in flakes(w, h, time, seed) {
            if !visible(x, y) {
                continue;
            }
            // Fractional pixel coverage avoids snapping tiny flakes to the
            // rasterizer's sampling grid. Blend into the premultiplied BGRA DIB.
            let radius = 1. + 2.2 * depth;
            let alpha = (95. + depth * 145.) * opacity;
            for row in
                ((y - radius).floor() as i32).max(0)..((y + radius).ceil() as i32).min(h as i32)
            {
                let dy = row as f32 + 0.5 - y;
                for col in
                    ((x - radius).floor() as i32).max(0)..((x + radius).ceil() as i32).min(w as i32)
                {
                    let dx = col as f32 + 0.5 - x;
                    let coverage = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                    let a = (alpha * coverage).round() as u32;
                    let offset = (row as usize * w as usize + col as usize) * 4;
                    if a == 0 {
                        continue;
                    }
                    self.saved
                        .push((offset, pixels[offset..offset + 4].try_into().unwrap()));
                    for (dst, color) in pixels[offset..offset + 4]
                        .iter_mut()
                        .zip([255, 250, 244, 255])
                    {
                        *dst = ((color * a + *dst as u32 * (255 - a) + 127) / 255) as u8;
                    }
                }
            }
        }
    }
}

#[test]
fn snow_restores_background() {
    let mut image = tiny_skia::Pixmap::new(32, 32).unwrap();
    image.data_mut().fill(80);
    let seed = RandomState::new();
    let mut snow = Snow::default();
    for t in 1..=10 {
        snow.draw(&mut image.as_mut(), t as f64, &seed, 1., |_, _| true);
        assert!(image.data().iter().any(|&x| x != 80));
        snow.restore(&mut image.as_mut());
        assert!(image.data().iter().all(|&x| x == 80));
    }
}

#[test]
fn lands_and_stays_on_the_brim() {
    let seed = RandomState::new();
    for x in -50..50 {
        let h = Hat {
            x,
            y: -200,
            width: 40,
            tilt: 0.,
        };
        assert!(pose(h, -900, 0., &seed, None).y < -900.);
        let p = pose(h, -900, END, &seed, None);
        assert_eq!(p, pose(h, -900, 100., &seed, None));
        assert_eq!(p.x, x as f32 + 20.);
        assert_eq!(p.y, -177.5);
        assert!(p.angle.abs() <= 12. && (0.92..=1.08).contains(&p.scale));
    }
}

#[test]
fn snow_moves() {
    let seed = RandomState::new();
    let frame = |time| {
        let mut image = tiny_skia::Pixmap::new(320, 240).unwrap();
        Snow::default().draw(&mut image.as_mut(), time, &seed, 1., |_, _| true);
        image.take()
    };
    assert_ne!(frame(0.), frame(0.1));
    // A high-refresh frame must still advance after days on the desktop.
    assert_ne!(frame(172800.), frame(172800. + 1. / 144.));
}

#[test]
fn two_bounces_decay_after_impact() {
    let seed = RandomState::new();
    let h = Hat {
        x: 14,
        y: 300,
        width: 40,
        tilt: 0.,
    };
    let y = |t| pose(h, 0, t, &seed, None).y;
    let mut peaks = vec![];
    for i in 1..(END * 1000.) as i32 {
        let t = i as f32 / 1000.;
        if y(t) < y(t - 0.001) && y(t) <= y(t + 0.001) {
            peaks.push(y(END) - y(t));
        }
    }
    assert_eq!(peaks.len(), 2);
    assert!(peaks[0] > peaks[1] && peaks[1] > 0.);
}

#[test]
fn recording_stall_does_not_skip_the_fall() {
    use std::time::Duration;
    let start = Instant::now();
    let mut clock = Clock::default();
    for ms in [0, 25, 3025, 3050] {
        clock.tick(start + Duration::from_millis(ms));
    }
    assert!((clock.seconds - 0.1).abs() < 0.0001);
    for i in 1..=80 {
        clock.tick(start + Duration::from_millis(3050 + i * 100));
        if i < 37 {
            assert!(clock.seconds < FALL as f64);
        }
    }
    assert!(clock.seconds >= END as f64);
}

#[test]
fn delivery_follows_the_sack_and_finishes_on_time() {
    let seed = RandomState::new();
    let route = Route {
        start: 0.,
        duration: FLIGHT,
        left: -1920.,
        top: -200.,
        width: 1920.,
        scale: 1.,
    };
    for x in [-1920, -980, -40] {
        let h = Hat {
            x,
            y: 560,
            width: 40,
            tilt: 0.,
        };
        let t = route.release(x as f32 + 20.);
        let p = |time| pose(h, -200, time, &seed, Some(route));
        assert_eq!(p(t - 0.01).scale, 0.);
        assert!((p(t).x - route.sack(t).0).abs() < 0.001);
        assert!((p(t).y - route.sack(t).1).abs() < 0.001);
        assert!(p(t + 0.2).scale > 0.);
        assert_eq!(
            p(FLIGHT + LANDING),
            pose(h, -200, FLIGHT + LANDING, &seed, None)
        );
    }
}
