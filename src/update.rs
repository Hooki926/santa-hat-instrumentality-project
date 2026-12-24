use super::*;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, RsaPublicKeyComponents};
use semver::Version;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Instant,
};

const BASE: &str = "https://r2.biexiaozhi.cn/christmas-hat";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const INVALID: M = M::Invalid;
const NETWORK: M = M::Network;
type Outcome<T> = std::result::Result<T, M>;

struct Release {
    version: Version,
    size: usize,
    hash: String,
    url: String,
    notes: String,
}
fn parse(bytes: &[u8], current: &str) -> Outcome<Option<Release>> {
    let m: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    let field = |k: &str| m[k].as_str().ok_or(INVALID);
    let version = Version::parse(field("version")?).map_err(|_| INVALID)?;
    if !version.pre.is_empty() || !version.build.is_empty() {
        return Err(INVALID);
    }
    if version <= Version::parse(current).map_err(|_| INVALID)? {
        return Ok(None);
    }
    let url = format!("{BASE}/releases/{version}/christmas_hat.exe");
    let size = m["size"]
        .as_u64()
        .filter(|s| (1..=64 * 1024 * 1024).contains(s))
        .ok_or(INVALID)? as usize;
    let hash = field("sha256")?;
    let notes = m["changelog"]
        .as_array()
        .ok_or(INVALID)?
        .iter()
        .map(|x| x.as_str().ok_or(INVALID))
        .collect::<Outcome<Vec<_>>>()?
        .join("\n");
    let sig = field("signature")?;
    if field("url")? != url
        || hash.len() != 64
        || !hash.bytes().all(|x| x.is_ascii_hexdigit())
        || sig.len() != 768
        || !sig.is_ascii()
        || notes.contains('\0')
    {
        return Err(INVALID);
    }
    let signature = (0..sig.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&sig[i..i + 2], 16).map_err(|_| INVALID))
        .collect::<Outcome<Vec<_>>>()?;
    let payload = format!("christmas-hat\n{version}\n{size}\n{hash}\n{notes}");
    RsaPublicKeyComponents {
        n: &include_bytes!("update.modulus")[..],
        e: &[1u8, 0, 1][..],
    }
    .verify(&RSA_PKCS1_2048_8192_SHA256, payload.as_bytes(), &signature)
    .map_err(|_| INVALID)?;
    Ok(Some(Release {
        version,
        size,
        hash: hash.into(),
        url,
        notes,
    }))
}

fn fetch(url: &str, limit: usize, mut progress: impl FnMut(usize)) -> Outcome<Vec<u8>> {
    let curl = PathBuf::from(env::var_os("SystemRoot").ok_or(NETWORK)?).join("System32/curl.exe");
    let mut child = Command::new(curl)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--connect-timeout",
            "8",
            "--max-time",
            "90",
            "--proto",
            "=https",
            url,
        ])
        .creation_flags(0x08000000)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .spawn()
        .map_err(|_| NETWORK)?;
    let mut pipe = child.stdout.take().unwrap();
    let mut data = Vec::new();
    let mut buf = [0; 32768];
    loop {
        match pipe.read(&mut buf) {
            Ok(0) => break,
            Ok(n) if data.len() + n <= limit => {
                data.extend_from_slice(&buf[..n]);
                progress(data.len());
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(NETWORK);
            }
        }
    }
    if !child.wait().map_err(|_| NETWORK)?.success() {
        return Err(NETWORK);
    }
    Ok(data)
}
fn verify(data: &[u8], r: &Release) -> Outcome<()> {
    if data.len() != r.size || format!("{:x}", Sha256::digest(data)) != r.hash {
        return Err(M::Verify);
    }
    Ok(())
}
enum Event {
    Checked(Outcome<Option<Release>>),
    Progress(usize),
    Downloaded(Outcome<Vec<u8>>),
}
#[derive(Default)]
struct State {
    rx: Option<mpsc::Receiver<Event>>,
    manual: bool,
    busy: bool,
    progress: Option<usize>,
    ready: Option<Vec<u8>>,
    options: String,
}
thread_local! { static STATE: RefCell<State>=RefCell::default(); }
fn local(name: &str) -> Option<PathBuf> {
    let dir = PathBuf::from(env::var_os("LOCALAPPDATA")?).join("ChristmasHat");
    fs::create_dir_all(&dir).ok()?;
    Some(dir.join(name))
}
pub fn enabled() -> bool {
    !local("automatic-off").is_some_and(|p| p.exists())
}
pub unsafe fn toggle(win: HWND, button: HWND) {
    let on = SendMessageW(button, BM_GETCHECK, None, None).0 == 1;
    let ok = local("automatic-off").is_some_and(|p| {
        if on {
            !p.exists() || fs::remove_file(p).is_ok()
        } else {
            fs::write(p, b"").is_ok()
        }
    });
    if !ok {
        SendMessageW(button, BM_SETCHECK, Some(WPARAM(enabled() as usize)), None);
        notify(win, t(M::SaveAuto), MB_ICONWARNING);
    }
}
fn recent() -> bool {
    local("last-check")
        .and_then(|p| fs::metadata(p).ok()?.modified().ok()?.elapsed().ok())
        .is_some_and(|t| t < Duration::from_secs(86400))
}
pub unsafe fn refresh_label(win: HWND) {
    let text = STATE.with_borrow(|s| match s.progress {
        Some(p) => format!("{}{p}%", t(M::Download)),
        None if s.busy => t(M::Checking).to_owned(),
        None => t(M::Updates).to_owned(),
    });
    if let Ok(button) = GetDlgItem(Some(win), 11) {
        let _ = SetWindowTextW(button, &HSTRING::from(text.as_str()));
        let _ = InvalidateRect(Some(button), None, false);
    }
}
unsafe fn notify(win: HWND, text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    MessageBoxW(
        Some(win),
        &HSTRING::from(text),
        &HSTRING::from(t(M::UpdateTitle)),
        style | MB_SETFOREGROUND,
    )
}
pub unsafe fn check(win: HWND, manual: bool) {
    if STATE.with_borrow_mut(|s| {
        s.manual |= manual;
        s.busy
    }) {
        return;
    }
    if !manual && (!enabled() || recent()) {
        return;
    }
    let (tx, rx) = mpsc::channel();
    STATE.with_borrow_mut(|s| {
        s.busy = true;
        s.rx = Some(rx);
    });
    refresh_label(win);
    thread::spawn(move || {
        let result =
            fetch(&format!("{BASE}/latest.json"), 65536, |_| {}).and_then(|v| parse(&v, CURRENT));
        if result.is_ok()
            && let Some(p) = local("last-check")
        {
            let _ = fs::write(p, CURRENT);
        }
        let _ = tx.send(Event::Checked(result));
    });
}
pub unsafe fn poll(win: HWND) {
    let event = STATE.with_borrow(|s| s.rx.as_ref()?.try_recv().ok());
    let Some(mut event) = event else { return };
    while let Event::Progress(p) = event {
        STATE.with_borrow_mut(|s| s.progress = Some(p));
        refresh_label(win);
        if let Some(next) = STATE.with_borrow(|s| s.rx.as_ref()?.try_recv().ok()) {
            event = next;
        } else {
            return;
        }
    }
    let manual = STATE.with_borrow_mut(|s| {
        s.rx = None;
        s.manual
    });
    if !manual && matches!(event, Event::Checked(_)) && !enabled() {
        STATE.with_borrow_mut(|s| *s = State::default());
        refresh_label(win);
        return;
    }
    match event {
        Event::Checked(Ok(Some(r))) => {
            let skipped = local("skip").and_then(|f| fs::read_to_string(f).ok());
            if manual || skipped.as_deref() != Some(&r.version.to_string()) {
                let msg = format!(
                    "{} v{} ({:.2} MB)\n{} v{CURRENT}\n\n{}\n\n{}",
                    t(M::Available),
                    r.version,
                    r.size as f64 / 1048576.,
                    t(M::Current),
                    r.notes,
                    t(M::Prompt)
                );
                match notify(
                    win,
                    &msg,
                    MB_YESNOCANCEL | MB_ICONINFORMATION | MB_DEFBUTTON3,
                ) {
                    IDYES => {
                        tray::restore(win);
                        let (tx, rx) = mpsc::channel();
                        STATE.with_borrow_mut(|s| s.rx = Some(rx));
                        STATE.with_borrow_mut(|s| s.progress = Some(0));
                        refresh_label(win);
                        thread::spawn(move || {
                            let mut last = 0;
                            let result = fetch(&r.url, r.size, |n| {
                                let p = n * 100 / r.size;
                                if p != last {
                                    last = p;
                                    let _ = tx.send(Event::Progress(p));
                                }
                            })
                            .and_then(|v| {
                                verify(&v, &r)?;
                                Ok(v)
                            });
                            let _ = tx.send(Event::Downloaded(result));
                        });
                        return;
                    }
                    IDNO => {
                        if let Some(p) = local("skip") {
                            let _ = fs::write(p, r.version.to_string());
                        }
                    }
                    _ => {}
                }
            }
        }
        Event::Checked(Ok(None)) if manual => {
            notify(
                win,
                &format!("{} v{CURRENT} · {}", t(M::Current), t(M::Latest)),
                MB_ICONINFORMATION,
            );
        }
        Event::Checked(Err(e)) if manual => {
            notify(win, t(e), MB_ICONWARNING);
        }
        Event::Downloaded(Err(e)) => {
            notify(win, t(e), MB_ICONWARNING);
        }
        Event::Downloaded(Ok(data)) => {
            let options = APP.with_borrow(|a| {
                [
                    a.selected[0],
                    a.selected[1],
                    a.selected[2],
                    a.snow,
                    a.santa,
                    a.drift,
                    a.penguin,
                    a.rx.is_some(),
                ]
                .map(|v| if v { '1' } else { '0' })
                .into_iter()
                .collect()
            });
            STATE.with_borrow_mut(|s| {
                s.ready = Some(data);
                s.options = options
            });
            let _ = DestroyWindow(win);
            return;
        }
        _ => {}
    }
    STATE.with_borrow_mut(|s| *s = State::default());
    refresh_label(win);
}

pub unsafe fn restore_options(win: HWND) -> bool {
    let Ok(options) = env::var("CHRISTMAS_HAT_OPTIONS") else {
        return true;
    };
    if options.len() != 8 || !options.bytes().all(|b| matches!(b, b'0' | b'1')) {
        return true;
    }
    for (i, b) in options.bytes().take(7).enumerate() {
        if b == b'0'
            && let Ok(h) = GetDlgItem(Some(win), i as i32 + 2)
        {
            SendMessageW(h, BM_CLICK, None, None);
        }
    }
    options.ends_with('1')
}
fn marker(exe: &Path, pid: u32) -> PathBuf {
    exe.with_extension(format!("update-{pid}.ready"))
}
pub fn started() {
    if let Ok(pid) = env::var("CHRISTMAS_HAT_PARENT")
        && let Ok(pid) = pid.parse()
        && let Ok(exe) = env::current_exe()
    {
        let _ = fs::File::create_new(marker(&exe, pid));
    }
}
fn replace(exe: &Path, bytes: &[u8], launch: impl FnOnce(&Path) -> bool) -> std::io::Result<()> {
    use std::io::Write;
    let pid = std::process::id();
    let staged = exe.with_extension(format!("update-{pid}.tmp"));
    let backup = exe.with_extension(format!("previous-{pid}.bak"));
    if backup.exists() {
        return Err(std::io::Error::other(t(M::Backup)));
    }
    let mut f = fs::File::create_new(&staged)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(exe, &backup)?;
        let installed = fs::rename(&staged, exe);
        if installed.is_ok() && launch(exe) {
            return Ok(());
        }
        if let Err(e) = fs::rename(&backup, exe) {
            return Err(std::io::Error::other(format!(
                "{} {}: {e}",
                t(M::Restore),
                backup.display()
            )));
        }
        installed?;
        Err(std::io::Error::other(t(M::Rollback)))
    })();
    let _ = fs::remove_file(staged);
    result
}
fn launch(exe: &Path) -> bool {
    let pid = std::process::id();
    let ready = marker(exe, pid);
    if ready.exists() {
        return false;
    }
    let mut command = Command::new(exe);
    #[cfg(test)]
    command.args(["--exact", "update::tests::startup_signal", "--ignored"]);
    let Ok(mut child) = command
        .env("CHRISTMAS_HAT_PARENT", pid.to_string())
        .env(
            "CHRISTMAS_HAT_OPTIONS",
            STATE.with_borrow(|s| s.options.clone()),
        )
        .spawn()
    else {
        return false;
    };
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(25) {
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
        if ready.is_file() {
            let _ = fs::remove_file(ready);
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}
pub unsafe fn finish() {
    if let Some(data) = STATE.with_borrow_mut(|s| s.ready.take())
        && let Err(e) = env::current_exe().and_then(|exe| replace(&exe, &data, launch))
    {
        MessageBoxW(
            None,
            &HSTRING::from(format!(
                "{}: {e}\n{}",
                t(M::UpdateFailed),
                t(M::Permissions)
            )),
            &HSTRING::from(t(M::Title)),
            MB_ICONERROR,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "subprocess for startup handshake"]
    fn startup_signal() {
        if env::var_os("CHRISTMAS_HAT_PARENT").is_some() {
            started();
            thread::sleep(Duration::from_millis(500));
        }
    }
    #[test]
    #[ignore = "requires access to the public R2 endpoint"]
    fn public_manifest() {
        let bytes = fetch(&format!("{BASE}/latest.json"), 65536, |_| {}).unwrap();
        parse(&bytes, CURRENT).unwrap();
    }
    #[test]
    fn reject_untrusted_and_old() {
        assert!(parse(br#"{"version":"0.1.0"}"#, CURRENT).unwrap().is_none());
        assert!(parse(br#"{"version":"8.0.0"}"#, CURRENT).is_err());
        assert!(parse(br#"{"version":"8.0.0-rc.1"}"#, CURRENT).is_err());
    }
    #[test]
    #[ignore = "run after signed publish.ps1 preview"]
    fn signed_preview() {
        let data = fs::read("target/latest.json").unwrap();
        let r = parse(&data, "0.1.0").unwrap().unwrap();
        let mut exe = fs::read("target/release/christmas_hat.exe").unwrap();
        verify(&exe, &r).unwrap();
        exe[0] ^= 1;
        assert!(verify(&exe, &r).is_err());
        let original: serde_json::Value = serde_json::from_slice(&data).unwrap();
        for k in ["url", "signature", "sha256", "changelog"] {
            let mut m = original.clone();
            m[k] = match k {
                "changelog" => serde_json::json!(["tampered"]),
                "url" => serde_json::json!("https://example.com/bad.exe"),
                "signature" => serde_json::json!("00".repeat(384)),
                _ => serde_json::json!("f".repeat(64)),
            };
            assert!(parse(&serde_json::to_vec(&m).unwrap(), "0.1.0").is_err());
        }
    }
    #[test]
    fn running_exe_rollback() {
        if env::var_os("HAT_TEST_COPY").as_deref() == Some(env::current_exe().unwrap().as_os_str())
        {
            let exe = env::current_exe().unwrap();
            let old = fs::read(&exe).unwrap();
            let mut called = false;
            let result = replace(&exe, b"test", |p| {
                called = true;
                assert_eq!(fs::read(p).unwrap(), b"test");
                false
            });
            assert!(called && result.is_err());
            assert_eq!(fs::read(&exe).unwrap(), old);
            replace(&exe, &old, launch).unwrap();
            assert_eq!(fs::read(&exe).unwrap(), old);
            return;
        }
        let dir = env::temp_dir().join(format!(
            "hat-update-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let exe = dir.join("测试 程序.exe");
        fs::copy(env::current_exe().unwrap(), &exe).unwrap();
        let mut child = Command::new(&exe)
            .env("HAT_TEST_COPY", &exe)
            .args(["--exact", "update::tests::running_exe_rollback"])
            .spawn()
            .unwrap();
        let pid = child.id();
        assert!(child.wait().unwrap().success());
        thread::sleep(Duration::from_millis(700));
        fs::remove_file(exe.with_extension(format!("previous-{pid}.bak"))).unwrap();
        fs::remove_file(exe).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
