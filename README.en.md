# 🎅 Santa Hats for Every Icon

[简体中文](./README.md) | **English**

Maybe every creature deserves a Santa hat, even if it’s just an icon.

I don’t have a Mac, so the app is Windows-only for now.

Click **English** or **简体中文** on the right side of the status bar to switch languages. The app defaults to Simplified Chinese and saves your choice in `language.txt` next to the executable.

# Tech stack

The app uses Rust (2024 Edition) to locate icons, calculate animations, and draw desktop effects.

| Task | Technology |
| --- | --- |
| Finding icons | The `windows` crate provides access to the Windows Shell, MSAA, and UI Automation to locate icons on the desktop, taskbar, and system tray. |
| Drawing hats | At build time, `resvg` renders SVGs into bitmaps that are embedded in the executable. At runtime, `tiny-skia` scales, rotates, and draws the hats. |
| Desktop overlays | Win32 layered windows and GDI bitmaps provide per-pixel alpha blending. |
| Snowfall across all screens | Direct3D 11 and DirectComposition animate the snow, with software rendering as a fallback when hardware compositing is unavailable. |
| Software updates | `semver` compares versions, `serde_json` parses the update manifest, `ring` verifies signatures, and `sha2` checks downloaded files against their hashes. |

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

Open **About** for the author’s Bilibili profile and the [Non-Commercial License Agreement](./LICENSE). Commercial use requires prior written permission.
