use crate::{effects, fit};
use std::{
    hash::{BuildHasher, RandomState},
    sync::OnceLock,
};
use tiny_skia::Pixmap;

pub const STYLES: usize = include!(concat!(env!("OUT_DIR"), "/count.rs"));

// Brim centers and built-in slopes in the 200 x 150 SVGs (build.rs order).
pub const BRIMS: [(f32, f32, f32); STYLES] = [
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }
    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
    pub fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
    pub fn intersect(self, other: Self) -> Option<Self> {
        let r = Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        };
        (!r.is_empty()).then_some(r)
    }
    pub fn contains_point(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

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

    pub fn fit(x: i32, y: i32, size: i32, crown: fit::Crown, screen_top: i32) -> Self {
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

pub fn style_for(h: Hat, seed: &RandomState) -> usize {
    (seed.hash_one((h.x, h.y, "style")) % STYLES as u64) as usize
}

// Decode each embedded sheet once. Downsample premultiplied pixels so
// translucent edge colors stay correct even at notification/menu bar sizes.
pub fn draw_style(pixels: &mut [u32], stride: usize, hat: Hat, style: usize) {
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

pub fn sprite(h: Hat, style: usize) -> Pixmap {
    let mut pixels = vec![0; (h.width * h.height()) as usize];
    draw_style(&mut pixels, h.width as _, Hat { x: 0, y: 0, ..h }, style);
    // Keep premultiplied BGRA byte order (matches both Win32 DIB and macOS 32Little|PremultipliedFirst).
    let mut image = Pixmap::new(h.width as _, h.height() as _).unwrap();
    for (dst, src) in image.data_mut().chunks_exact_mut(4).zip(pixels) {
        dst.copy_from_slice(&src.to_le_bytes());
    }
    image
}

pub fn route_for_rect(r: ScreenRect, left: i32, top: i32) -> effects::Route {
    effects::Route {
        start: 0.,
        duration: effects::FLIGHT,
        left: (r.left - left) as f32,
        top: (r.top - top) as f32,
        width: (r.right - r.left) as f32,
        scale: ((r.bottom - r.top) as f32 / 1080.).clamp(0.65, 2.),
    }
}

// Each screen maps to its flight leg. Neighbouring screens sharing a top
// edge form a continuous strip, with no exit/re-entry at the seam.
pub fn itinerary(screens: &[ScreenRect]) -> Vec<effects::Route> {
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
            ..route_for_rect(span, 0, 0)
        };
        routes.resize(j, leg);
        start += duration;
        i = j;
    }
    routes
}

pub fn intro_end(delivery: bool, screens: &[ScreenRect]) -> f32 {
    if !delivery {
        return effects::END;
    }
    itinerary(screens)
        .last()
        .map_or(effects::END, |r| r.start + r.duration + effects::LANDING)
}

pub fn bank_scale(bar: ScreenRect) -> f32 {
    ((bar.bottom - bar.top) as f32 / 44.).clamp(0.6, 2.)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            draw_style(&mut p, width as _, hat, 0);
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
    fn joined_and_stacked_displays_share_one_timeline() {
        let left = ScreenRect {
            left: -1920,
            top: 0,
            right: 0,
            bottom: 1080,
        };
        let right = ScreenRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let below = ScreenRect {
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
}
