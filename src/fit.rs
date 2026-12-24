#[cfg(target_os = "windows")]
use super::*;

// Normalized measurements of the upper part of the visible icon.
#[derive(Clone, Copy, Debug)]
pub struct Crown {
    pub center: f32,
    pub top: f32,
    pub span: f32,
    pub tilt: f32,
}

impl Default for Crown {
    fn default() -> Self {
        Self {
            center: 0.5,
            top: 0.04,
            span: 0.86,
            tilt: 0.,
        }
    }
}

pub const N: usize = 32;
pub fn measure(pixels: &[u32; N * N]) -> Option<Crown> {
    // Ignore shadows and thin protrusions. Sample a band below the first
    // substantial row so round icons have a useful supporting width.
    let solid = |x: usize, y: usize| pixels[y * N + x] >> 24 >= 128;
    let top = (0..=16).find(|&y| (0..N).filter(|&x| solid(x, y)).count() >= 8)?;
    let supported = |&x: &usize| (top..=top + 7).filter(|&y| solid(x, y)).count() >= 2;
    let left = (0..N).find(supported)?;
    let right = (0..N).rfind(supported)?;
    let span = right + 1 - left;
    if span < 8 {
        return None;
    }
    // Compare the two shoulders, averaging over a few columns per side.
    let shoulder = |x: usize| {
        (x - 1..=x + 1)
            .map(|i| (top..top + 8).find(|&y| solid(i, y)).unwrap_or(top + 8) as f32)
            .sum::<f32>()
            / 3.
    };
    let a = left + span / 4;
    let b = right - span / 4;
    let slope = (shoulder(b) - shoulder(a)) / (b - a) as f32;
    Some(Crown {
        center: ((left + right + 1) as f32 / 64.).clamp(0.32, 0.68),
        top: top as f32 / 32.,
        span: span as f32 / 32.,
        tilt: slope.atan().to_degrees().clamp(-10., 10.),
    })
}

// The desktop is the Shell namespace root, so its child PIDLs are absolute.
#[cfg(target_os = "windows")]
unsafe fn read_icon(p: *const Common::ITEMIDLIST) -> Option<Crown> {
    let factory: IShellItemImageFactory = SHCreateItemFromIDList(p).ok()?;
    let side = N as i32;
    let bmp = factory
        .GetImage(SIZE { cx: side, cy: side }, SIIGBF_ICONONLY)
        .ok()?;
    let mut data = [0u32; N * N];
    let mut meta = BITMAP::default();
    let mut info = BITMAPINFO::default();
    let mut result = None;
    if GetObjectW(
        bmp.into(),
        size_of::<BITMAP>() as _,
        Some((&raw mut meta).cast()),
    ) != 0
        && meta.bmWidth == side
        && meta.bmHeight == side
        && meta.bmBitsPixel == 32
    {
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: side,
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        if !dc.is_invalid() {
            if GetDIBits(
                dc,
                bmp,
                0,
                N as _,
                Some(data.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            ) == side
            {
                result = measure(&data);
            }
            let _ = DeleteDC(dc);
        }
    }
    let _ = DeleteObject(bmp.into());
    result
}

#[cfg(target_os = "windows")]
#[derive(Default)]
pub struct Cache(HashMap<Vec<u8>, Option<Crown>>);
#[cfg(target_os = "windows")]
impl Cache {
    #[cfg(test)]
    pub fn measured(&self) -> usize {
        self.0.values().flatten().count()
    }
    pub unsafe fn lookup(&mut self, previous: &Self, p: *const Common::ITEMIDLIST) -> Crown {
        let key = std::slice::from_raw_parts(p.cast::<u8>(), ILGetSize(Some(p)) as usize);
        let crown = previous.0.get(key).copied().unwrap_or_else(|| read_icon(p));
        self.0.insert(key.to_vec(), crown);
        crown.unwrap_or_default()
    }
}

#[cfg(target_os = "macos")]
#[derive(Default)]
pub struct Cache(std::collections::HashMap<String, Option<Crown>>);
#[cfg(target_os = "macos")]
impl Cache {
    pub fn lookup(
        &mut self,
        previous: &Self,
        key: &str,
        loader: impl FnOnce(&str) -> Option<[u32; N * N]>,
    ) -> Crown {
        if key.is_empty() {
            return Crown::default();
        }
        let crown = previous
            .0
            .get(key)
            .copied()
            .unwrap_or_else(|| loader(key).and_then(|px| measure(&px)));
        self.0.insert(key.to_owned(), crown);
        crown.unwrap_or_default()
    }
}

#[test]
fn ignores_shadows_and_tracks_sloping_icons() {
    let mut pixels = [0x40000000; N * N];
    assert!(measure(&pixels).is_none());
    for x in 4..20 {
        for y in 5 + (x - 4) / 4..N {
            pixels[y * N + x] = 0xff000000;
        }
    }
    pixels[10] = 0xff000000;
    let c = measure(&pixels).unwrap();
    assert_eq!(c.top, 6. / 32.);
    assert_eq!(c.center, 0.375);
    assert_eq!(c.span, 0.5);
    assert!(c.tilt > 0. && c.tilt <= 10.);
}

#[test]
fn round_icon_is_centered() {
    let mut pixels = [0; N * N];
    for y in 0..32i32 {
        for x in 0..32i32 {
            if (2 * x - 31).pow(2) + (2 * y - 31).pow(2) <= 26 * 26 {
                pixels[(y * 32 + x) as usize] = 0xff000000;
            }
        }
    }
    let c = measure(&pixels).unwrap();
    assert_eq!(c.center, 0.5);
    assert_eq!(c.tilt, 0.);
    assert!((0.6..0.85).contains(&c.span));
    assert!((0.09..0.15).contains(&c.top));
}
