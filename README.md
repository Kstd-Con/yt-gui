# YTGui · 多平台原画下载器

基于 **Tauri 2 + yt-dlp** 的桌面视频下载器。粘贴链接即可批量解析、原画级下载，并把标题、作者、简介、上传日期、封面链接等完整元数据落到本地 SQLite，随时可查、可重试、可打开文件位置。

> 图形界面只是外壳，真正的解析与下载全部交给 yt-dlp 内核 —— 因此它天然支持 YouTube、Bilibili、X/Twitter、TikTok、Vimeo、Instagram 等上千个站点，站点增加新支持时无需等 App 更新。

![platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-4b5563)
![tauri](https://img.shields.io/badge/Tauri-2-24C8DB)
![yt--dlp](https://img.shields.io/badge/powered%20by-yt--dlp-red)
![version](https://img.shields.io/badge/version-1.0.1-blue)
[![release](https://img.shields.io/badge/下载-Windows%20安装包-2ea44f)](https://github.com/Kstd-Con/yt-gui/releases/latest)

---

## 界面

应用分三个页面，左侧深色侧边栏导航：

| 页面 | 作用 |
| --- | --- |
| **下载** | 粘贴链接（每行一个）→ 批量解析出标题/封面/时长 → 勾选后加入下载队列，实时进度、速度、剩余时间 |
| **下载结果** | 全部任务的状态与完整元数据，支持按状态筛选、展开简介、打开文件位置、重试、删除记录或连同文件一起删除 |
| **设置** | 核心组件安装与更新、下载目录、优先分辨率、并发数、Cookie 登录态、语言、自定义参数 |

---

## 功能

### 下载能力
- **原画级画质**：`-f bv*+ba/b` 自动挑选该视频可用的最佳视频流 + 最佳音轨，再用 ffmpeg 合并为 mp4/mkv；也可锁定 2160P / 1080P / 720P。
- **批量解析**：一次粘贴多行链接，逐条推送解析结果，单条失败不阻塞整批。
- **批量入队**：解析结果带勾选框，可全选或挑着下。
- **并发队列**：默认 2 路并发（可调 1–8），超出部分排队等待，不会把带宽挤死。
- **真实进度**：解析 yt-dlp 的 `--progress-template`，进度、速度、ETA 逐帧同步；下载完成后由 `--print-to-file after_move` 回写真实文件路径与大小。
- **可取消 / 可重试**：任意任务可中途取消并杀掉子进程，失败任务一键重试。

### 元数据
每条记录都会持久化：标题、作者/UP 主、简介、上传日期、封面链接、时长、播放量、来源站点、分辨率、本地路径、文件大小、任务状态与时间戳。

- 结果页直接展示全部字段，简介可展开/收起，封面链接与网页链接可复制。
- 设置里可勾选「同时写出 `.info.json` 元数据文件」，让原始元数据跟着视频文件一起落地。
- 全部写入本地 SQLite（`downloads` 表），关掉应用不丢，重开即恢复。

### 核心组件托管（无需懂命令行）
- 首次启动检测 yt-dlp / ffmpeg，缺失时顶部出现「一键安装核心组件」引导条。
- **一键下载** yt-dlp 官方发行版，国内网络自动切换镜像（`ghfast.top` / `gh-proxy.com` / `ghproxy.net`）重试。
- **版本检测与一键更新**：读取 GitHub 最新 tag 与本地版本比较，有新版时顶栏出现更新徽标。
- **ffmpeg 一键安装**：Windows 自动拉取 BtbN 静态构建并解压（走系统自带 `tar.exe`），macOS 提供 `brew install ffmpeg` 提示，Linux 走静态包。
- 安装过程逐字节进度、原子替换（先落 `.part` 再改名），断电或重复点击都不会留下半截二进制。

### 网络与登录态
- **系统代理自动注入**：macOS 下读取 `scutil --proxy`，把系统 HTTP/SOCKS 代理转成 `HTTP_PROXY`/`HTTPS_PROXY` 环境变量传给子进程 —— 因为 yt-dlp 不会自己读系统代理，GUI 进程也拿不到 shell 里的代理变量。
- **Cookie 三选一**：不使用 / 直接复用浏览器登录态（Chrome、Edge、Firefox、Safari…） / 指定 `cookies.txt`。会员视频、需登录的站点靠这个解决。
- **自定义参数**：任意追加 yt-dlp 参数（如 `--proxy http://127.0.0.1:7890`、限速、字幕、代理），空格分隔即可。

### 体验
- 深色卡片式 UI，中文 / English / 跟随系统。
- 解析过程有占位行与计时，长任务不会看起来像卡死（探测走异步 + 阻塞线程池，主线程从不阻塞，70s 超时兜底）。
- 记录可「打开文件位置」（Finder / 资源管理器直接定位）。
- 自带诊断入口：`YTGui --probe <url>`、`YTGui --install-core all`，命令行可复现真实报错。

---

## 快速开始

### 方式一：下载安装包（推荐，普通用户）

1. 到 [Releases](https://github.com/Kstd-Con/yt-gui/releases/latest) 下载对应平台安装包：
   - **Windows**：`YTGui_1.0.1_x64-setup.exe`（当前系统用户安装，不弹 UAC）或免安装 `YTGui-Windows-x64-v1.0.1.zip`
   - **macOS**：`YTGui_1.0.1_universal.dmg`（Intel + Apple 芯片通用，macOS 10.15+）或 `YTGui_1.0.1_universal.zip`
   - **Linux**：自行从源码构建（见下）
2. 安装：
   - Windows 双击 exe；若提示「已保护你的电脑」，点「更多信息」→「仍要运行」（未购买代码签名证书，非病毒）。
   - macOS 双击 dmg，把 YTGui 拖进 Applications。首次打开会被 Gatekeeper 拦：
     macOS 14 及更早 **右键 →「打开」→ 再点「打开」**；macOS 15 及更新去 **系统设置 → 隐私与安全性 →「仍要打开」**。
     若提示「已损坏」（未公证的统一话术），执行 `xattr -dr com.apple.quarantine /Applications/YTGui.app`。
     详见 Release 里的 `macOS-README.txt`。
3. 打开后在顶部引导条点 **一键安装**，自动装好 yt-dlp 与 ffmpeg 即可使用。
   > macOS 的 ffmpeg 暂需自行 `brew install ffmpeg`，设置页会给出检测与提示。

### 方式二：从源码运行（开发者）

环境要求：Node.js 18+、Rust 1.77+，以及各平台的 Tauri 依赖（Windows 需 WebView2 与 MSVC 构建工具；macOS 需 Xcode Command Line Tools；Linux 需 `webkit2gtk-4.1`、`libappindicator` 等）。

```bash
git clone https://github.com/Kstd-Con/yt-gui.git
cd yt-gui
npm install
npm run tauri dev      # 开发调试
npm run tauri build    # 打包本平台安装包
```

产物位于 `src-tauri/target/release/bundle/`。

---

## 技术栈

| 层 | 选型 |
| --- | --- |
| 外壳 | Tauri 2（Rust） |
| 前端 | React 19 + TypeScript + Vite |
| 存储 | rusqlite（bundled SQLite），自管 `downloads` / `settings` 两张表 |
| 内核 | yt-dlp 子进程 + ffmpeg 合并 |
| 网络 | reqwest（rustls）下载组件、查询版本 |
| 打包 | NSIS（Windows）、dmg + zip（macOS，universal）、AppImage / deb（Linux，未发布） |

### 架构要点

```
src-tauri/src/
├── lib.rs          命令层：detect_tools / install_core / probe_urls / 任务 CRUD / 目录选择
├── downloader.rs   下载引擎：并发队列 pump、子进程流式解析、事件推送、代理注入
├── tools.rs        组件托管：探测路径与版本、镜像下载、原子替换、ffmpeg 安装
├── db.rs           SQLite：建表、行映射、增删查改
├── models.rs       数据模型：VideoMeta / DownloadRecord / Settings / ToolsStatus
└── main.rs         入口 + 诊断 CLI（--probe / --install-core）
```

- **并发模型**：`Engine` 用 `Arc::new_cyclic` + `Weak<Self>` 实现队列自调度，`AtomicUsize` 控制同时运行数；任务完成自动触发下一轮 pump。
- **不卡界面**：所有调用外部的命令都是 `async fn` + `tauri::async_runtime::spawn_blocking`，阻塞 IO 不占 IPC 主线程。
- **流式进度**：子进程逐行走 stdout，`__P__` 分隔的进度模板被解析成结构化事件，经 `download://update` 节流 320ms 推给前端。
- **事件总线**：`download://update`（进度）、`tool://install`（组件安装进度）、`probe://start` / `probe://item`（解析逐条返回）。

---

## 数据与文件位置

| 内容 | Windows | macOS | Linux |
| --- | --- | --- | --- |
| 数据库、设置、组件二进制 | `%APPDATA%\com.ytgui.desktop\` | `~/Library/Application Support/com.ytgui.desktop/` | `~/.local/share/com.ytgui.desktop/` |
| 默认下载目录 | `%USERPROFILE%\Movies\YTGui` | `~/Movies/YTGui` | `~/Movies/YTGui` |

yt-dlp / ffmpeg 会装在数据目录下的 `bin/`，不污染系统 PATH。

---

## Windows 打包说明

仓库内置两条路径：

1. **GitHub Actions（推荐）**：`.github/workflows/build-windows.yml`。在 Actions 页面手动 Run，或推送 `v*` 标签自动构建并挂 Release。
2. **macOS 交叉编译**：用 llvm-mingw + NSIS 在非 Windows 机器上产出 `.exe`。要点：
   - target 用 `x86_64-pc-windows-gnullvm`（lld-link 可直接吃 MSVC 的 `.lib`）；
   - `Cargo.toml` 里 `crate-type` 必须是 `["rlib"]` —— `cdylib` 在 Windows 上会导出 11 万+ 符号，超过 PE 的 65535 上限直接链接失败；
   - `bundle.resources` 必须带上 `WebView2Loader.dll` 与 `libunwind.dll`，否则装完启动即闪退；
   - `productName` 与 `[[bin]] name` 需保持一致，否则 bundler 找不到 exe。

---

## macOS 打包说明

```bash
rustup target add aarch64-apple-darwin          # 只装一次
npx tauri build --target universal-apple-darwin --bundles app,dmg
```

要点：

- **必须做 ad-hoc 签名**。Apple 芯片要求所有可执行文件至少带签名，完全未签名的 app 在 M 系列机器上是直接 `Killed: 9`，连报错都没有。`tauri.conf.json` 里 `bundle.macOS.signingIdentity = "-"` 即走 ad-hoc 签名，无需开发者证书。
- **dmg 打包会失败，用 `hdiutil` 自己打**。Tauri 的 `bundle_dmg.sh` 在按设备名查找临时镜像时把 `/dev/disk5s1` 当正则传给 BSD `grep`，报 `brackets ([ ]) not balanced` 并中断；同时会残留挂载的 `/Volumes/dmg.*`。绕过方式：

  ```bash
  hdiutil attach …                                   # 失败后先清理残留
  hdiutil create -volname "YTGui 1.0.1" \
    -srcfolder /tmp/ytgui-dmg -ov -format UDZO \
    dist-mac/YTGui_1.0.1_universal.dmg
  ```
  其中 `/tmp/ytgui-dmg` 需含 `YTGui.app` 与指向 `/Applications` 的符号链接（拖拽安装体验）。
- **未公证**：没有 Developer ID 证书就无法 notarize，首次打开必被 Gatekeeper 拦一次，属预期行为，不处理。
- **校验**：`lipo -archs` 应为 `x86_64 arm64`；`codesign --verify --deep --strict` 通过；`hdiutil verify` 报 `checksum VALID`；`spctl -a` 报 `rejected` 是正常的（未公证）。

---

## 常见问题

**装完打开白屏？**
Win10 缺 WebView2 运行时，去微软官网装一次；Win11 自带无需处理。

**下载失败 / 只出低画质？**
多数是站点要求登录：设置 → Cookie 改成「浏览器登录态」，选平时看视频的浏览器再试。低画质通常是缺 ffmpeg，装好才能合并音轨。

**解析一直转圈？**
国内网络访问 YouTube / TikTok 需要代理。设置 → 自定义参数填 `--proxy http://127.0.0.1:7890`（改成你的端口）；应用也会自动读取 macOS 系统代理。

**组件下载卡住或失败？**
内置镜像轮换，会自动重试；仍失败可在命令行跑 `YTGui --install-core all` 看真实报错。

**想彻底清干净？**
删掉程序目录，再删上表中的数据目录（内含下载记录与组件二进制）。

---

## 更新日志

### v1.0.1
- **新增**：macOS 安装包（universal，Intel / Apple 芯片通用，ad-hoc 签名可直接运行）。
- **修复**：Windows 上标题含特殊符号 / emoji 或较长的视频会下载失败（`Unable to download video: [Errno 22] Invalid argument`）。目录改由 `--paths` 传递、模板只保留文件名，命中路径类错误时自动以纯 `ID` 重跑一次。
- **新增**：失败任务卡片上的「查看日志」，完整命令行与 yt-dlp 输出写入数据目录下的 `logs/<id>.log`。
- **改进**：标题按 80 字节截断并加 `--trim-filenames 100`，规避 Windows 260 字符路径上限。

### v1.0.0
- 首个版本：批量解析、原画下载、完整元数据、本地 SQLite、组件一键安装与更新。

---

## 免责声明

本项目仅为学习与技术研究用途，请勿用于任何商业用途。使用时请遵守目标网站的服务条款与当地法律法规，仅下载你拥有版权或已获授权的内容。任何因使用本工具产生的版权纠纷与法律责任，由使用者自行承担。

yt-dlp 与 ffmpeg 分属各自作者，遵循其原有许可证；本仓库不分发这两个二进制文件，仅在运行时按需下载官方发行版。
