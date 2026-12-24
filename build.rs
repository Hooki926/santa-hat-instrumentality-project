use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg,
};
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let svg = fs::read_to_string("assets/hat.svg").unwrap();
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        embed_icon(&out, &svg);
    } else if target_os == "macos" {
        build_macos(&out, &svg);
    }
    let sleigh = include_str!("assets/sleigh.svg");
    let panel = include_str!("assets/panel.svg").replace(
        "<!-- sleigh -->",
        sleigh
            .split_once('>')
            .unwrap()
            .1
            .trim()
            .trim_end_matches("</svg>"),
    );
    let glance = sleigh
        .replace(
            r#"id="santa-head""#,
            r#"transform="translate(130 0) scale(-1 1) rotate(-12 65 35)""#,
        )
        .replace(
            r#"id="santa-arm""#,
            r#"transform="translate(128 0) scale(-1 1) rotate(22 80 55)""#,
        );
    let bird = include_str!("assets/penguin.svg");
    let belly = include_str!("assets/penguin-slide.svg");
    let bare = |svg: &str| svg.replace(r#"id="cap""#, r#"display="none""#);
    let calling = bare(bird)
        .replace(r#"class="rest""#, r#"display="none""#)
        .replace(r#"id="calling" display="none""#, r#"id="calling""#);
    for (name, svg, scale) in [
        ("panel", panel.as_str(), 3),
        ("calling", calling.as_str(), 3),
        ("sleigh", sleigh, 2),
        ("sleigh-look", glance.as_str(), 2),
        ("bare", &bare(bird), 3),
        ("bare-slide", &bare(belly), 3),
    ] {
        let tree = usvg::Tree::from_str(svg, &Default::default()).unwrap();
        let size = tree.size().to_int_size();
        let mut image = Pixmap::new(size.width() * scale, size.height() * scale).unwrap();
        resvg::render(
            &tree,
            Transform::from_scale(scale as f32, scale as f32),
            &mut image.as_mut(),
        );
        image.save_png(out.join(format!("{name}.png"))).unwrap();
    }
    let styles = [
        "hat", "elf", "reindeer", "moon", "candy", "bunny", "pine", "pudding", "cat", "bow",
    ];
    // The bonus cap is deliberately outside the icon sheets and their style count.
    let mut caps = String::from("[");
    for style in styles.into_iter().chain(["penguin-gold"]) {
        let svg = fs::read_to_string(format!("assets/{style}.svg"))
            .unwrap()
            .replace(r#"id="detail""#, r#"display="none""#);
        let tree = usvg::Tree::from_str(&svg, &usvg::Options::default()).unwrap();
        let mut tile = Pixmap::new(100, 75).unwrap();
        resvg::render(&tree, Transform::from_scale(0.5, 0.5), &mut tile.as_mut());
        tile.save_png(out.join(format!("cap-{style}.png"))).unwrap();
        caps.push_str(&format!(r#"include_bytes!("cap-{style}.png"),"#));
    }
    caps.push(']');
    fs::write(out.join("caps.rs"), caps).unwrap();
    fs::write(out.join("count.rs"), styles.len().to_string()).unwrap();
    for (name, width) in [("hat", 256u32), ("mini", 96)] {
        let height = width * 3 / 4;
        let mut atlas = Pixmap::new(width * 3, height * (styles.len() as u32).div_ceil(3)).unwrap();
        for (i, style) in styles.iter().enumerate() {
            let mut source = fs::read_to_string(format!("assets/{style}.svg")).unwrap();
            if name == "mini" {
                source = source.replace("id=\"detail\"", "display=\"none\"");
            }
            let tree = usvg::Tree::from_str(&source, &usvg::Options::default()).unwrap();
            let scale = width as f32 / 200.;
            let mut tile = Pixmap::new(width, height).unwrap();
            resvg::render(
                &tree,
                Transform::from_scale(scale, scale),
                &mut tile.as_mut(),
            );
            atlas.draw_pixmap(
                (i as i32 % 3) * width as i32,
                (i as i32 / 3) * height as i32,
                tile.as_ref(),
                &Default::default(),
                Transform::identity(),
                None,
            );
        }
        atlas.save_png(out.join(format!("{name}.png"))).unwrap();
    }
}

fn embed_icon(out: &std::path::Path, svg: &str) {
    let full = usvg::Tree::from_str(svg, &Default::default()).unwrap();
    let small = usvg::Tree::from_str(
        &svg.replace("id=\"detail\"", "display=\"none\""),
        &Default::default(),
    )
    .unwrap();
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
    // ICO directory followed by one transparent PNG per Windows display size.
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for side in sizes {
        let mut pix = Pixmap::new(side, side).unwrap();
        let scale = side as f32 / 200.;
        let transform = Transform::from_row(scale, 0., 0., scale, 0., side as f32 / 8.);
        resvg::render(
            if side < 30 { &small } else { &full },
            transform,
            &mut pix.as_mut(),
        );
        let png = pix.encode_png().unwrap();
        let offset = 6 + 16 * sizes.len() + data.len();
        ico.extend([side as u8, side as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        data.extend(png);
    }
    ico.extend(data);
    fs::write(out.join("christmas_hat.ico"), ico).unwrap();
    fs::write(
        out.join("app.rc"),
        r#"
101 ICON "christmas_hat.ico"

102 DIALOGEX 0, 0, 272, 202
STYLE 0x80C808C0
FONT 9, "Microsoft YaHei UI"
BEGIN
    CONTROL "", 104, "STATIC", 0x00000003, 12, 11, 20, 20
    LTEXT "", 100, 42, 8, 132, 12
    LTEXT "", 101, 42, 22, 132, 12
    CONTROL "", 102, "BUTTON", 0x0001000B, 178, 10, 82, 22
    CONTROL "", 103, "EDIT", 0x00210844, 12, 42, 248, 122
    CONTROL "", 1, "BUTTON", 0x0001000B, 200, 172, 60, 20
END
"#,
    )
    .unwrap();
    let compiler = env::var_os("RC")
        .map(PathBuf::from)
        .or_else(|| {
            let kits = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
            let arch = if env::consts::ARCH == "aarch64" {
                "arm64"
            } else {
                "x64"
            };
            fs::read_dir(kits)
                .ok()?
                .flatten()
                .map(|e| e.path().join(arch).join("rc.exe"))
                .filter(|p| p.is_file())
                .max()
        })
        .unwrap_or_else(|| "rc.exe".into());
    println!("cargo:rerun-if-env-changed=RC");
    let status = std::process::Command::new(compiler)
        .current_dir(out)
        .args(["/nologo", "/fo", "app.res", "app.rc"])
        .status()
        .expect("Windows SDK rc.exe required");
    assert!(status.success(), "Windows resource compilation failed");
    println!(
        "cargo:rustc-link-arg-bin=christmas_hat={}",
        out.join("app.res").display()
    );
}

fn build_macos(out: &std::path::Path, svg: &str) {
    let full = usvg::Tree::from_str(svg, &Default::default()).unwrap();
    let small = usvg::Tree::from_str(
        &svg.replace("id=\"detail\"", "display=\"none\""),
        &Default::default(),
    )
    .unwrap();
    for (name, side, use_small) in [
        ("tray-icon.png", 44u32, true),
        ("app-icon.png", 256u32, false),
    ] {
        let mut pix = Pixmap::new(side, side).unwrap();
        let scale = side as f32 / 200.;
        let transform = Transform::from_row(scale, 0., 0., scale, 0., side as f32 / 8.);
        resvg::render(
            if use_small { &small } else { &full },
            transform,
            &mut pix.as_mut(),
        );
        pix.save_png(out.join(name)).unwrap();
    }

    println!("cargo:rerun-if-changed=src/macos/bridge.m");
    let obj = out.join("macos_bridge.o");
    let lib = out.join("libmacos_bridge.a");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        _ => "arm64",
    };
    let status = std::process::Command::new("clang")
        .args([
            "-arch",
            arch,
            "-mmacosx-version-min=12.0",
            "-fobjc-arc",
            "-O2",
            "-Wall",
            "-Wextra",
            "-Wno-unused-parameter",
            "-c",
            "src/macos/bridge.m",
            "-o",
        ])
        .arg(&obj)
        .status()
        .expect("macOS clang required");
    assert!(status.success(), "Objective-C compilation failed");

    let _ = fs::remove_file(&lib);
    let status = std::process::Command::new("ar")
        .args(["rcs"])
        .arg(&lib)
        .arg(&obj)
        .status()
        .expect("macOS ar required");
    assert!(status.success(), "Static archive creation failed");

    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=macos_bridge");
    for framework in ["Cocoa", "QuartzCore", "CoreGraphics", "ApplicationServices"] {
        println!("cargo:rustc-link-lib=framework={framework}");
    }
}
