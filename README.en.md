# 🎅 Santa Hats for Every Icon (macOS Fork)

[简体中文](./README.md) | **English**

> **Fork Notice**: This repository is a **macOS fork** of [biexiaozhi/santa-hat-instrumentality-project](https://github.com/biexiaozhi/santa-hat-instrumentality-project) by original author **别小枝 (biexiaozhi)**. It adds native macOS support while keeping the Windows implementation and original assets intact, under the original [Non-Commercial License Agreement](./LICENSE).

Maybe every creature deserves a Santa hat, even if it’s just an icon.

## macOS download, build & usage

Supports macOS 12.0+ (Apple Silicon & Intel):

- **Prebuilt release**: Download the latest `.dmg` or `.zip` from [GitHub Releases](https://github.com/Hooki926/santa-hat-instrumentality-project/releases) and drag `Christmas Hat.app` to Applications.
- **Build from source**:

```bash
# Build and run directly
cargo run --release

# Build clickable macOS .app / .zip / .dmg (outputs under dist/)
./bundle_macos.sh
open "dist/Christmas Hat.app"
```

- **Decorated areas**: Desktop icons (Finder via Accessibility), Dock icons (via Accessibility), and top-right Menu Bar icons (works immediately without extra permissions).
- **Effects**: Santa sleigh hat delivery, GPU-composited snowfall via Core Animation, Dock / bottom-edge snowbank, and skating penguin (all 11 caps including rare Gold, front-flips, belly slides, and cap chases).
- **Permissions**: Click **Grant Accessibility** in the control panel and enable `Christmas Hat` in System Settings → Privacy & Security → Accessibility to decorate Desktop and Dock icons. If Gatekeeper warns about an unsigned app, click **Open Anyway** in System Settings → Privacy & Security.
- **Language**: Click **English** or **简体中文** on the right side of the status bar. Windows saves the choice in `language.txt` next to the executable; macOS saves it in `~/Library/Application Support/ChristmasHat/language.txt`.

## Changes from upstream

Per the license requirement to identify changes made in modified copies:

1. Extracted shared brim geometry, sprite rasterization, and multi-display Santa flight itinerary logic into `src/art.rs`, and scoped Windows dependencies under `cfg(target_os = "windows")`.
2. Added `src/macos/` (Rust + Objective-C Cocoa/QuartzCore/CoreGraphics/Accessibility bridge) implementing Desktop/Dock/Menu Bar icon detection, click-through overlay windows, Core Animation GPU snowfall, snowbank, skating penguin, Menu Bar status item, and native control panel.
3. Updated `build.rs` for macOS icon generation & bridge compilation, and added `bundle_macos.sh` to package `.app`, `.zip`, and `.dmg` artifacts.

# Tech stack

The app uses Rust (2024 Edition) to locate icons, calculate animations, and draw desktop effects.

| Task | Windows | macOS |
| --- | --- | --- |
| Finding icons | `windows` crate (Shell `IFolderView2`, MSAA, UI Automation) | Accessibility (`AXUIElement`) for Finder Desktop & Dock, `CGWindowList` for Menu Bar items, `NSWorkspace` for 32×32 icon crowns |
| Drawing hats | `resvg` at build time + `tiny-skia` at runtime | Shared `resvg` + `tiny-skia` core with native Retina 2x rendering |
| Desktop overlays | Win32 layered windows + GDI bitmaps | Click-through borderless `NSWindow` + `CALayer` (desktop hats sit above desktop icons and behind normal app windows) |
| Snowfall across all screens | Direct3D 11 + DirectComposition (software fallback) | Core Animation (`CALayer` + `CABasicAnimation`/`CAKeyframeAnimation`) GPU compositing |
| Software updates / Tray | `semver` + `serde_json` + `ring` + `sha2` | Native Menu Bar app (`NSStatusItem`) |

## How do you put a hat on an icon?

To put a hat on the Recycle Bin, you first have to figure out where its head is.

1. **Find the icons.** A background thread uses `IFolderView2` to read desktop icon positions and sizes, and MSAA to get the bounds of taskbar and system tray buttons. If those interfaces miss an icon, the app tries UI Automation.
2. **Measure the head.** The app asks Windows for a 32 × 32 image of the desktop icon and scans its alpha channel from top to bottom. It looks for the first row with at least eight pixels whose alpha values are 128 or higher. Starting with that row, it uses eight rows to estimate the center, width, and tilt of the icon’s top edge. This filters out most shadows and small protrusions. For taskbar and tray icons, or when the outline is unavailable, the app estimates the fit from the icon’s dimensions.
3. **Line up the brim.** Each hat design specifies the center and angle of its brim. The app scales and rotates the hat around the brim’s center, then aligns it with the top of the icon. If the icon is near the top of the screen, the app shrinks the hat a little.
4. **Draw the overlay.** The app draws all hats for a given host window onto a single transparent bitmap and sends it to a layered window via `UpdateLayeredWindow`. Mouse clicks pass through the overlay, and it never takes focus. Taking the hats off is as simple as removing the overlay. The original icons stay untouched.

## Performance and resource use

Once the hats settle, the app reuses the last bitmap until the icon layout, display configuration, or decoration settings change. The penguin has its own animation layer, so when it takes a tumble, the app can leave every hat on the desktop right where it is.

| Metric | Value | Basis |
| --- | --- | --- |
| Release executable size | About 2.15 MiB | Local v0.2.1 build, 2,257,920 bytes |
| Icon scan interval | 950 ms | The app waits after sending each set of results. Scan time is extra. Each scan reuses cached outlines from the previous scan. |
| Snowflakes with hardware compositing | 129 per 1080p screen, 518 per 4K UHD screen | One snowflake per 16,000 pixels, rounded down and limited to 24–600 per screen |
| Time from Santa handing out hats to the hats settling | About 6.87 seconds on one screen, 10.17 seconds on two | Calculated from the animation timeline. The two-screen setup assumes side-by-side displays with their top edges aligned. |

The opening animation uses `DwmFlush` to stay in sync with the desktop compositor. When hardware compositing is available, Windows keeps the snow falling without the app having to redraw the entire screen every frame. The table does not include measured frame rates, CPU usage, or memory usage.

## Contributors

- **[@biexiaozhi](https://github.com/biexiaozhi) (别小枝)** — Original author (Windows version, core animation & rendering engine, all original SVG assets)
- **Antigravity (Google DeepMind)** — Native macOS port (Rust + Cocoa / Core Animation / Accessibility bridge & Universal Binary packaging)
- **[@Hooki926](https://github.com/Hooki926) (Hooki)** — macOS fork initiator, testing & release maintenance

Open **About** for the author’s Bilibili profile and the [Non-Commercial License Agreement](./LICENSE). Commercial use requires prior written permission.
