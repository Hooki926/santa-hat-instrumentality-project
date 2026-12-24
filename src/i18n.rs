use std::{cell::Cell, fs, path::PathBuf};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Language {
    #[default]
    Zh,
    En,
}

impl Language {
    fn parse(code: &str) -> Self {
        match code.trim() {
            "en" => Self::En,
            _ => Self::Zh,
        }
    }
    fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh-CN",
            Self::En => "en",
        }
    }
    fn next(self) -> Self {
        match self {
            Self::Zh => Self::En,
            Self::En => Self::Zh,
        }
    }
}

thread_local! { static LANGUAGE: Cell<Language> = Cell::default(); }

fn preference() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let dir = home.join("Library/Application Support/ChristmasHat");
        let _ = fs::create_dir_all(&dir);
        Some(dir.join("language.txt"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Some(std::env::current_exe().ok()?.with_file_name("language.txt"))
    }
}

pub fn init() {
    let code = preference()
        .and_then(|p| fs::read_to_string(p).ok())
        .unwrap_or_default();
    LANGUAGE.set(Language::parse(&code));
}

pub fn switch() -> bool {
    let lang = LANGUAGE.get().next();
    LANGUAGE.set(lang);
    preference().is_some_and(|p| fs::write(p, lang.code()).is_ok())
}

// Each key requires both translations. Resolve keys on the UI thread.
macro_rules! catalog {
    ($($key:ident: $zh:literal, $en:literal;)*) => {
        #[allow(dead_code)]
        #[derive(Clone, Copy, Debug)]
        pub enum Msg { $($key,)* }
        fn translate(lang: Language, key: Msg) -> &'static str {
            match lang {
                Language::Zh => match key { $(Msg::$key => $zh,)* },
                Language::En => match key { $(Msg::$key => $en,)* },
            }
        }
    };
}

pub fn t(key: Msg) -> &'static str {
    translate(LANGUAGE.get(), key)
}

pub fn license() -> String {
    let text = include_str!("../LICENSE").replace("\r\n", "\n");
    let (zh, en) = text.split_once("\n---\n").expect("bilingual license");
    match LANGUAGE.get() {
        Language::Zh => zh,
        Language::En => en,
    }
    .trim()
    .to_owned()
}

// Explorer can report either title while the UI changes language.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub fn titles() -> [&'static str; 2] {
    [Language::Zh, Language::En].map(|lang| translate(lang, Msg::Title))
}

catalog! {
    Title: "圣诞帽", "Christmas Hat";
    Subtitle: "CHRISTMAS HAT", "DESKTOP DECORATIONS";
    Switch: "English", "简体中文";
    Start: "启动", "Start";
    Pause: "暂停", "Pause";
    Paused: "已暂停", "Paused";
    Choose: "请至少选择一个装饰区域", "Select at least one area";
    Areas: "装饰区域", "Decorate";
    Effects: "动画效果", "Effects";
    Icons: "桌面图标", "Desktop icons";
    Taskbar: "任务栏", "Taskbar";
    Tray: "右侧托盘", "System tray";
    Auto: "自动检查更新", "Auto-check updates";
    Santa: "圣诞老人发帽", "Santa delivers hats";
    Snow: "全局飘雪", "Snowfall";
    Drift: "任务栏积雪", "Taskbar snow";
    Penguin: "企鹅滑冰", "Skating penguin";
    Background: "关闭面板后仍在托盘运行", "Closing hides the panel";
    Hint: "右键托盘圣诞帽可退出", "Right-click the tray icon to quit";
    Github: "GitHub 仓库", "GitHub";
    About: "关于", "About";
    Author: "作者", "Author";
    Bili: "Bilibili 主页", "Bilibili profile";
    Close: "关闭", "Close";
    Updates: "检查更新", "Updates";
    Check: "检查更新", "Check for updates";
    Open: "打开面板", "Open panel";
    Exit: "退出圣诞帽", "Exit Christmas Hat";
    Tip: "左键打开面板，右键查看菜单", "Click to open, right-click for options";
    Search: "正在查找图标…", "Finding icons…";
    Failed: "定位失败，请重新开启", "Unable to find icons. Start again.";
    Startup: "圣诞帽启动失败", "Christmas Hat failed to start";
    Desktop: "桌面", "Desktop";
    Unavailable: "不可用", "N/A";
    Global: "全局特效", "Effects";
    Primary: "主屏任务栏", "Taskbar";
    Secondary: "副屏任务栏", "2nd taskbar";
    Retry: "自动重试中", "Retrying";
    Position: "定位窗口", "Position";
    Create: "创建窗口", "Create";
    Allocate: "分配位图", "Allocate";
    Submit: "提交位图", "Draw";
    Order: "调整层级", "Z-order";
    Invalid: "更新清单无效或签名验证失败，已停止更新。", "Update stopped. The manifest or signature is invalid.";
    Network: "无法下载更新，请检查网络后重试。", "Download failed. Check your connection and try again.";
    Verify: "下载文件校验失败，原程序未更改。", "File verification failed. The original app is unchanged.";
    SaveAuto: "无法保存自动检查设置。", "Could not save the automatic update setting.";
    SaveLang: "无法保存语言偏好，本次切换仅在退出前有效。", "Could not save the language. This choice applies only to this session.";
    UpdateTitle: "圣诞帽 · 软件更新", "Christmas Hat · Software update";
    Checking: "检查中…", "Checking…";
    Download: "下载 ", "↓ ";
    Available: "发现新版", "New version";
    Current: "当前版本", "Current version";
    Prompt: "是否下载并重启？\n选“否”跳过此版本，选“取消”稍后提醒。", "Download and restart?\nChoose No to skip this version or Cancel to be reminded later.";
    Latest: "暂无更新", "Up to date";
    Backup: "备份文件已存在", "A backup already exists";
    Restore: "请从以下位置恢复旧版", "Restore the previous version from";
    Rollback: "新版启动失败，已还原旧版", "The new version failed to start. The previous version was restored.";
    UpdateFailed: "更新失败", "Update failed";
    Permissions: "请检查目录写入权限后重新启动。", "Check folder write permissions and restart.";
    Dock: "程序坞", "Dock";
    MenuBar: "菜单栏", "Menu bar";
    DockDrift: "底部积雪", "Dock snow";
    MacBackground: "关闭面板后仍在菜单栏运行", "Closing hides the panel";
    MacHint: "点击菜单栏圣诞帽可打开或退出", "Click the menu bar hat for options";
    MacTip: "圣诞帽 · 点击查看菜单", "Christmas Hat · Click for options";
    GrantAccessibility: "授权辅助功能", "Grant Accessibility";
    AccessibilityHint: "授权辅助功能后可为桌面图标和程序坞戴帽", "Grant Accessibility for Desktop & Dock hats";
    AccessibilityGranted: "辅助功能已授权", "Accessibility enabled";
    MacPortNote: "macOS Fork 适配版（上游：biexiaozhi/santa-hat-instrumentality-project）", "macOS Fork (upstream: biexiaozhi/santa-hat-instrumentality-project)";
}

#[test]
fn language_round_trip() {
    #[cfg(not(target_os = "macos"))]
    {
        let exe = std::env::current_exe().unwrap();
        assert_eq!(
            preference().unwrap(),
            exe.parent().unwrap().join("language.txt")
        );
    }
    #[cfg(target_os = "macos")]
    assert!(preference().unwrap().ends_with("ChristmasHat/language.txt"));
    for lang in [Language::Zh, Language::En] {
        assert_eq!(Language::parse(lang.code()), lang);
        assert_eq!(lang.next().next(), lang);
    }
    assert_eq!(Language::parse("unknown"), Language::Zh);
    assert_eq!(translate(Language::En, Msg::Pause), "Pause");
    assert_eq!(translate(Language::Zh, Msg::Pause), "暂停");
}
