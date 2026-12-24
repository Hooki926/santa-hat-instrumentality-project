# 🎅 圣诞帽（macOS 适配 Fork 版）

**简体中文** | [English](./README.en.md)

> **Fork 声明**：本仓库基于原作者 **别小枝** 的 [biexiaozhi/santa-hat-instrumentality-project](https://github.com/biexiaozhi/santa-hat-instrumentality-project) Fork 而来，新增原生 **macOS** 版本支持（同时完整保留原 Windows 版本代码与所有原创素材）。遵循原项目的[非商业使用许可协议](./LICENSE)，仅供非商业用途使用。

或许每个生物都需要一顶圣诞帽，甚至他只是一个图标~

## macOS 版本下载、使用与构建

支持 macOS 12.0+（Apple Silicon & Intel）：

- **直接下载安装包**：前往 [Releases 页面](https://github.com/Hooki926/santa-hat-instrumentality-project/releases) 下载最新的 `.dmg` 或 `.zip`，拖入 `应用程序` 即可运行。
- **从源码构建**：

```bash
# 直接构建并运行
cargo run --release

# 打包为可双击运行的 macOS .app / .zip / .dmg（输出至 dist/）
./bundle_macos.sh
open "dist/Christmas Hat.app"
```

- **装饰区域**：桌面图标（Finder 辅助功能）、程序坞 Dock（辅助功能）、顶部菜单栏右侧图标（无需权限即可生效）。
- **动画效果**：圣诞老人发帽、Core Animation GPU 硬件合成全局飘雪、程序坞/屏幕底部积雪、企鹅滑冰（11 款帽子含稀有金帽、前空翻、肚皮滑行与丢帽追帽）。
- **权限说明**：首次为桌面图标和程序坞戴帽时，点击面板中的 **授权辅助功能**，在「系统设置 → 隐私与安全性 → 辅助功能」中勾选 `Christmas Hat` 即可实时生效；如果系统提示来自未识别开发者，请在「系统设置 → 隐私与安全性」中点击 **仍要打开**。
- **语言设置**：点击面板状态栏右侧的 **English** 或 **简体中文** 即可切换语言。Windows 保存在程序同目录的 `language.txt`，macOS 保存在 `~/Library/Application Support/ChristmasHat/language.txt`。

## 相对原版的修改说明

按原许可协议要求，本 Fork 相对上游 `biexiaozhi/santa-hat-instrumentality-project` 所做修改如下：

1. 将跨平台共享的帽檐几何、精灵渲染与多屏圣诞老人航线逻辑抽离至 `src/art.rs`，并将 Windows 平台依赖限定在 `cfg(target_os = "windows")`。
2. 新增 `src/macos/`（Rust + Objective-C Cocoa/QuartzCore/CoreGraphics/Accessibility 桥接），实现原生 macOS 桌面图标/程序坞/菜单栏定位、无边框点击穿透覆盖层、Core Animation 硬件飘雪、底部积雪、滑冰企鹅、菜单栏常驻与原生控制面板。
3. 更新 `build.rs` 以支持 macOS 图标生成与静态桥接编译，并新增 `bundle_macos.sh` 用于打包 `.app` / `.zip` / `.dmg`。

# 技术栈

Rust（2024 Edition）负责定位图标、计算动画和绘制桌面特效。

| 用途 | Windows | macOS |
| --- | --- | --- |
| 图标定位 | `windows` 调用 Shell (`IFolderView2`)、MSAA 和 UI Automation | Accessibility (`AXUIElement`) 定位 Finder 桌面与 Dock，`CGWindowList` 定位菜单栏图标，`NSWorkspace` 读取 32×32 轮廓 |
| 素材绘制 | 构建时 `resvg` 渲染 SVG，运行时 `tiny-skia` 缩放、旋转与绘制 | 与 Windows 共享同一套 `resvg` + `tiny-skia` 核心（原生支持 Retina 2x 渲染） |
| 桌面叠加 | Win32 分层窗口 + GDI 位图 | 无边框点击穿透 `NSWindow` + `CALayer`（桌面帽位于桌面图标层之上、普通窗口之下） |
| 全局飘雪 | Direct3D 11 + DirectComposition（不可用时软件回退） | Core Animation (`CALayer` + `CABasicAnimation`/`CAKeyframeAnimation`) 硬件合成 |
| 软件更新 | `semver` + `serde_json` + `ring` + `sha2` | 菜单栏常驻应用（`NSStatusItem`） |

## 怎么给图标戴帽子？

给回收站戴帽子，得先知道它的头在哪儿。

1. **找图标。** 后台线程通过 `IFolderView2` 读取桌面图标的位置和尺寸，通过 MSAA 获取任务栏和托盘按钮的边界。常规接口找不到图标时，再用 UI Automation 尝试定位。
2. **量头围。** 程序向 Windows 请求一张 32 × 32 的桌面图标，沿着透明通道从上往下扫描。找到第一行至少有 8 个像素的透明度值达到 128 的位置，再取从这一行开始的 8 行，估算顶部的中心、宽度和倾角。这样能避开大部分阴影和细小突起。任务栏、托盘和读不到轮廓的图标按尺寸估算。
3. **对帽檐。** 每款帽子都标好了帽檐中心和倾角。绘制时以帽檐为轴缩放、旋转，再把它对准图标顶部。图标贴近屏幕上沿时，帽子还会缩小一点。
4. **叠上去。** 同一宿主窗口的帽子画在一张透明位图上，通过 `UpdateLayeredWindow` 提交到分层窗口。鼠标可以穿透，窗口也不会抢焦点。摘下帽子时移除覆盖层就行，原图标从头到尾都没改过。

## 性能与开销

帽子落稳后，只要图标布局、显示器和装饰设置没变，程序就会复用上一张位图。企鹅有独立的动画层，摔一跤也不用把全桌面的帽子重画一遍。

| 指标 | 数值 | 依据 |
| --- | --- | --- |
| Release 可执行文件 | 约 2.15 MiB | 本地 v0.2.1 构建，2,257,920 字节 |
| 图标扫描间隔 | 950 ms | 每轮扫描结果发送后等待，扫描耗时另计；复用上一轮的轮廓缓存 |
| 硬件合成时的雪花数量 | 1080p 每屏 129 片，4K UHD 每屏 518 片 | 每 16,000 像素生成一片，向下取整，每屏限制在 24～600 片 |
| 圣诞老人发帽到落稳 | 单屏约 6.87 秒，双屏约 10.17 秒 | 按动画时间轴计算，双屏指顶部对齐且水平相邻的两块屏幕 |

开场动画通过 `DwmFlush` 跟随桌面合成节奏。硬件合成可用时，Windows 负责持续播放飘雪动画，应用无需逐帧重绘整屏。上表未包含实测帧率、CPU 占用或内存占用。

## 贡献者（Contributors）

- **[@biexiaozhi](https://github.com/biexiaozhi)（别小枝）** — 原项目作者（Windows 版本、核心动画与渲染引擎、全部原创 SVG 素材）
- **Antigravity（Google DeepMind）** — macOS 原生适配开发（Rust + Cocoa / Core Animation / Accessibility 桥接与 Universal Binary 打包）
- **[@Hooki926](https://github.com/Hooki926)（Hooki）** — macOS Fork 发起、测试验证与发布维护

在 **关于** 中可查看作者别小枝的 Bilibili 主页和[非商业使用许可协议](./LICENSE)。未经事先书面许可，禁止商用。
