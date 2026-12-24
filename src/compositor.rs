use super::*;
use std::hash::RandomState;
use windows::Win32::Graphics::{
    Direct3D::D3D_DRIVER_TYPE_HARDWARE,
    Direct3D11::*,
    DirectComposition::*,
    Dxgi::{Common::*, IDXGIDevice, IDXGISurface},
};

pub struct Flakes {
    window: HWND,
    target: IDCompositionTarget,
    device: IDCompositionDevice,
}

// Play the remaining part of the first pass, then repeat complete passes.
// Both ends are outside the viewport so wrapping is invisible.
unsafe fn drift(
    device: &IDCompositionDevice,
    pos: f32,
    size: i32,
    speed: f32,
) -> Result<IDCompositionAnimation> {
    let animation = device.CreateAnimation()?;
    let period = (size as f64 + 8.) / speed as f64;
    let remaining = ((size as f64 - pos as f64) / speed as f64).max(0.001);
    animation.AddCubic(0., pos, speed, 0., 0.)?;
    animation.AddCubic(remaining, -8., speed, 0., 0.)?;
    animation.AddRepeat(remaining + period, period)?;
    Ok(animation)
}

impl Drop for Flakes {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.window);
        }
    }
}

unsafe fn sprite(
    device: &IDCompositionDevice,
    ctx: &ID3D11DeviceContext,
    depth: f32,
) -> Result<IDCompositionSurface> {
    let surface = device.CreateSurface(
        8,
        8,
        DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_ALPHA_MODE_PREMULTIPLIED,
    )?;
    let mut pixels = [0u8; 256];
    for (i, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = (i % 8) as f32 - 3.5;
        let y = (i / 8) as f32 - 3.5;
        let coverage = (1.5 + 2.2 * depth - x.hypot(y)).clamp(0., 1.);
        let alpha = (95. + depth * 145.) * coverage / 255.;
        pixel.copy_from_slice(&[255., 250., 244., 255.].map(|c| (c * alpha).round() as u8));
    }
    let mut pos = POINT::default();
    let tex: IDXGISurface = surface.BeginDraw(None, &mut pos)?;
    let resource: ID3D11Resource = tex.cast()?;
    let area = D3D11_BOX {
        left: pos.x as _,
        top: pos.y as _,
        right: (pos.x + 8) as _,
        bottom: (pos.y + 8) as _,
        front: 0,
        back: 1,
    };
    ctx.UpdateSubresource(&resource, 0, Some(&area), pixels.as_ptr().cast(), 32, 0);
    drop(resource);
    drop(tex);
    surface.EndDraw()?;
    Ok(surface)
}
impl Flakes {
    pub unsafe fn new(
        screens: &[RECT],
        seed: &RandomState,
        time: f64,
        delivery: bool,
    ) -> Result<Self> {
        let mut bounds = RECT::default();
        for r in screens {
            let old = bounds;
            UnionRect(&mut bounds, &old, r).ok()?;
        }
        let width = bounds.right - bounds.left;
        let height = bounds.bottom - bounds.top;
        let mut d3d = None;
        let mut ctx = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut d3d),
            None,
            Some(&mut ctx),
        )?;
        let dxgi: IDXGIDevice = d3d.unwrap().cast()?;
        let ctx = ctx.unwrap();
        let device: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
        let root = device.CreateVisual()?;
        let fade = device.CreateEffectGroup()?;
        root.SetEffect(&fade)?;
        root.SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR)?;
        let opacity = device.CreateAnimation()?;
        opacity.AddCubic(0., 0., 1. / 0.55, 0., 0.)?;
        opacity.End(0.55, 1.)?;
        fade.SetOpacity(&opacity)?;
        let mut sprites = HashMap::new();
        // Each monitor has its own animated clip, including staggered screens.
        for (i, (screen, route)) in screens.iter().zip(paint::itinerary(screens)).enumerate() {
            let field = device.CreateVisual()?;
            let width = screen.right - screen.left;
            let height = screen.bottom - screen.top;
            field.SetOffsetX2((screen.left - bounds.left) as f32)?;
            field.SetOffsetY2((screen.top - bounds.top) as f32)?;
            let clip = device.CreateRectangleClip()?;
            clip.SetLeft2(0.)?;
            clip.SetTop2(0.)?;
            clip.SetBottom2(height as f32)?;
            let begin = route.release(screen.left as f32) as f64;
            let end = route.release(screen.right as f32) as f64;
            if delivery && time < end {
                let edge = device.CreateAnimation()?;
                let speed = width as f32 / (end - begin) as f32;
                if time < begin {
                    edge.AddCubic(0., 0., 0., 0., 0.)?;
                }
                edge.AddCubic(
                    (begin - time).max(0.),
                    (time - begin).max(0.) as f32 * speed,
                    speed,
                    0.,
                    0.,
                )?;
                edge.End(end - time, width as f32)?;
                clip.SetRight(&edge)?;
            } else {
                clip.SetRight2(width as f32)?;
            }
            field.SetClip(&clip)?;
            root.AddVisual(&field, true, None)?;
            for (x, y, depth, phase) in
                effects::flakes(width as _, height as _, time + 17. * i as f64, seed)
            {
                let key = (depth * 63.).round() as u8;
                if let std::collections::hash_map::Entry::Vacant(slot) = sprites.entry(key) {
                    slot.insert(sprite(&device, &ctx, key as f32 / 63.)?);
                }
                let visual = device.CreateVisual()?;
                visual.SetContent(&sprites[&key])?;
                let track = device.CreateVisual()?;
                let wind = device.CreateAnimation()?;
                let amplitude = 14. + depth * 25.;
                wind.AddSinusoidal(
                    0.,
                    0.,
                    amplitude,
                    (0.55 + depth * 0.4) / std::f32::consts::TAU,
                    phase,
                )?;
                visual.SetOffsetX(&wind)?;
                track.SetOffsetX(&drift(
                    &device,
                    (x + 4. - amplitude * phase.sin()).rem_euclid(width as f32 + 8.) - 8.,
                    width,
                    7.,
                )?)?;
                track.SetOffsetY(&drift(&device, y - 4., height, 32. + depth * 65.)?)?;
                track.AddVisual(&visual, true, None)?;
                field.AddVisual(&track, true, None)?;
            }
        }
        let window = CreateWindowExW(
            WS_EX_LAYERED
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_TRANSPARENT
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW,
            w!("ChristmasHat.Flakes"),
            None,
            WS_POPUP,
            bounds.left,
            bounds.top,
            width,
            height,
            None,
            None,
            None,
            None,
        )?;
        let target = match device.CreateTargetForHwnd(window, true) {
            Ok(t) => t,
            Err(e) => {
                let _ = DestroyWindow(window);
                return Err(e);
            }
        };
        let layer = Self {
            window,
            target: target,
            device,
        };
        layer.target.SetRoot(&root)?;
        SetLayeredWindowAttributes(window, COLORREF(0), 255, LWA_ALPHA)?;
        SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOMOVE | SWP_NOSIZE,
        )?;
        layer.device.Commit()?;
        Ok(layer)
    }
    pub unsafe fn valid(&self) -> bool {
        IsWindow(Some(self.window)).as_bool()
            && self.device.CheckDeviceState().is_ok_and(|v| v.as_bool())
    }
}
