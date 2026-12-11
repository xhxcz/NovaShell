# NovaShell 诺瓦桌面

![build](https://github.com/xhxcz/NovaShell/actions/workflows/build.yml/badge.svg)
![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)
![platform](https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-7C5CFF)
![size](https://img.shields.io/badge/exe-1.3MB-success)
![lang](https://img.shields.io/badge/Rust-2021-orange)

> 用 Rust 重写的 Windows 桌面外壳套件。**一个 exe，9 个组件，零运行时依赖**（不依赖 .NET / Electron / WebView2）。

[**项目主页**](https://xhxcz.github.io/NovaShell/) · [**下载最新版**](https://github.com/xhxcz/NovaShell/releases/latest) · [**问题反馈**](https://github.com/xhxcz/NovaShell/issues)

NovaShell 是一个"把 Windows 换成更轻的外壳"的工具：用原生 Win32 + GDI 自绘的顶栏与文件管理器替代资源管理器和系统任务栏，并提供全盘搜索、任务管理器、磁盘清理、空间地图、看图与统一设置中心。

作者：**xhxcz**（cuhan2026@163.com）

本项目在功能覆盖面与安全机制上对标同类作品（如 GitHub 上的 WinRust），并做了**16 项针对性优化**（见下文"相比同类项目的优化"）。项目名、可执行文件名、配置目录、注册表键名均独立为 **NovaShell**，与任何其他项目无代码关联。


## 0. 下载与安装

到 [**Releases**](https://github.com/xhxcz/NovaShell/releases/latest) 下载 `NovaShell.exe`（约 1.3MB，免安装）。

- 单文件、绿色：放到任意目录双击即可用。
- 首次运行可能出现 SmartScreen 提示（未签名），点「更多信息 → 仍要运行」。
- 想接管任务栏/桌面，请在控制中心里「安装到本机」→ 阅读并同意用户协议 → 程序会**自动创建系统还原点**再安装。

---

## 1. 它长什么样

| 组件 | 命令 | 说明 |
| --- | --- | --- |
| 控制中心 / 设置 | `NovaShell.exe` 或 `NovaShell.exe settings` | 总览、组件开关、接管与恢复、外观主题 |
| 顶栏（替代任务栏） | `NovaShell.exe topbar` | 42px 顶栏：开始菜单、窗口按钮、CPU/内存、时钟 |
| 文件管理器 | `NovaShell.exe explorer` | 标签式、四列可排序、右键菜单、新建/重命名/删除 |
| 全盘搜索 | `NovaShell.exe search` | NTFS MFT 直读，毫秒级；无权限时自动多线程遍历 |
| 任务管理器 | `NovaShell.exe taskmgr` | 进程列表 + 性能曲线 + 启动项管理 |
| 磁盘清理 | `NovaShell.exe clean` | 8 类垃圾扫描，先看大小再清理 |
| 磁盘空间地图 | `NovaShell.exe diskmap` | 矩形树图，点击下钻，一眼看出谁在吃盘 |
| 看图 | `NovaShell.exe photos [文件]` | PNG/JPEG/BMP/GIF/WebP/TIFF，缩放旋转幻灯片 |
| 版本信息 | `NovaShell.exe --version` | 打印版本号 |

单文件交付：所有组件都在同一个 `NovaShell.exe` 里，靠参数分派，**不需要安装、不需要 DLL、不需要管理员就能先用起来**（接管系统外壳时才需要提权）。

---

## 2. 快速开始（3 步）

1. 把 `NovaShell.exe` 放到一个固定目录（例如 `D:\Tools\NovaShell\`），双击运行。
2. 在「组件」页勾选你要用的组件，点 **安装到本机（自动创建还原点）** → 弹出**用户协议与免责声明**，读完后勾选「我已阅读并理解」→ 点「同意并继续安装」。
   - 安装前会**自动创建系统还原点**「NovaShell 安装前自动创建」（需管理员 + 系统保护开启；失败会明确提示并由你决定是否继续）。
   - 同意后会把程序复制到 `%LOCALAPPDATA%\NovaShell\NovaShell.exe`，并可选开机自启。
3. 在「接管与恢复」页按需开启：
   - **隐藏系统任务栏** —— 用顶栏替代；随时可一键恢复。
   - **替换 Winlogon Shell** —— 登录后直接进入 NovaShell（进阶，需管理员，详见第 5 节风险说明）。

不想接管也完全可用：所有组件都能当独立小工具直接双击/建快捷方式使用。

---

## 3. 相比同类项目的优化

| # | 优化点 | 说明 |
| --- | --- | --- |
| 1 | 组件更多 | 9 个（多出**设置中心**与**磁盘空间地图**），单文件仍是同一个 exe |
| 2 | 命令即入口 | 一个 exe + 子命令分派，全组件共享同一套主题、日志与配置，体积不重复膨胀 |
| 3 | 配置集中 | `%LOCALAPPDATA%\NovaShell\config.ini`，纯文本可手改，损坏自动重建 |
| 4 | 主题化 | 深/浅两套 + 4 种强调色，GDI 自绘统一取色，切换即时生效 |
| 5 | 安装前自动创建还原点 | 安装流程内置 **Windows 系统还原点**（`SRSetRestorePointW`，名称「NovaShell 安装前自动创建」），失败时给出错误码与常见原因，而不是静默跳过 |
| 5.1 | 用户协议与免责 | 安装前强制阅读并手动勾选同意；协议全文落盘到 `%LOCALAPPDATA%\NovaShell\用户协议.txt`，明确「数据丢失等风险由使用者自负」 |
| 5.2 | 安全接管 | 改写 Winlogon Shell 前**自动备份原值**到 `winlogon_shell_backup.txt`，并提供「一键恢复系统」 |
| 6 | 可逆卸载 | 「一键恢复系统」会还原 Shell、恢复任务栏、结束所有 NovaShell 进程、拉起 explorer.exe |
| 7 | 搜索双引擎 | 管理员时走 NTFS MFT（`FSCTL_ENUM_USN_DATA`，内存建索引）；失败自动退化到 2–8 线程并行遍历，保证任何权限下都能搜 |
| 8 | 搜索体验 | 实时流式出结果（不等全盘扫完）、可随时停止、最多 2 万条、双击直接打开、结果带大小与修改时间 |
| 9 | 清理更透明 | 先扫描再显示每项体积与文件数，勾选后清理；占用中的文件跳过不报错；回收站走系统 API |
| 10 | 空间可视化 | 矩形树图按扩展名着色，悬停看路径/大小，点击下钻，右侧 Top 40 排行 |
| 11 | 单实例保护 | 每个组件用命名互斥体，重复启动只唤起已有窗口，不会叠出一堆进程 |
| 12 | 无控制台闪窗 | 子进程统一 `CREATE_NO_WINDOW`，`--windows-subsystem=windows`，全程无黑框 |
| 13 | 极致体积 | release 开启 `opt-level="z"` + LTO + `codegen-units=1` + `strip` + `panic=abort` |
| 14 | 依赖极简 | 只有 `native-windows-gui` / `winapi` / `image` 三个 crate，全部编译进 exe |

---

## 4. 各组件使用要点

### 用户协议（安装前必读）

点「安装到本机」或「查看用户协议 / 免责声明」都会打开协议窗口。要点：

1. 软件按「现状」提供，不附带任何担保；
2. **使用本软件造成的任何数据丢失、文件损坏、系统异常、工作中断等损失，由使用者自行承担，与本软件作者无关**；
3. 安装前会自动尝试创建系统还原点，创建失败会提示原因，是否继续由你决定；
4. 磁盘清理不可恢复、Shell 接管可能导致无桌面（有一键恢复）、结束进程可能丢工作；
5. 软件不联网、不上传数据、无遥测。

不勾选同意就无法继续安装（这是有意为之）。

### 顶栏（topbar）
- 左：**开始**按钮 → 开始菜单（可搜索本机已安装程序，扫描 `ProgramData` 与 `APPDATA` 下开始菜单快捷方式，递归 4 层，自动过滤卸载/说明类条目）。
- 中：所有可见窗口按钮，单击切换/最小化，右键关闭该窗口。
- 右：CPU 与内存占用小条（可在外观页关闭）、时钟/日期/星期、`≡` 打开控制中心。
- 顶栏通过 `SHAppBarMessage` 注册为 AppBar，会**预留桌面工作区**，最大化窗口不会盖住它；每 5 秒自愈一次位置（防止被其他程序挤走）。
- 退出顶栏会自动恢复系统任务栏（不会把你留在"没有任务栏"的状态）。

### 文件管理器（explorer）
- 最多 5 个标签，各自保留前进/后退历史。
- 地址栏可直接输入路径回车跳转；左侧「位置」树含此电脑、各磁盘、桌面、下载、用户目录、临时文件。
- 列头点击排序（名称/大小/类型/时间），状态栏显示项目数、文件夹数、合计大小。
- 内联输入栏完成**新建文件夹 / 重命名**（回车提交，Esc 取消）。
- 右键：打开、在新标签打开、重命名、删除到回收站（二次确认）、复制完整路径、刷新。
- 支持窗口缩放，布局自动重排。

### 全盘搜索（search）
- 输入关键词，选范围（所有驱动器或某个盘），勾「同时搜索文件夹」可按需扩大结果。
- 管理员运行时用 MFT 直读：**不遍历目录**，几秒内建立全盘索引，匹配在内存完成。
- 普通权限时自动切并行遍历引擎，状态栏会显示当前引擎与扫描对象数。
- 双击结果直接打开；结果过多时最多展示 2 万条。

### 任务管理器（taskmgr）
- 进程页：名称/PID/CPU%/内存/线程数，可按列排序，搜索过滤，结束进程（二次确认）。
- 性能页：CPU 与内存历史曲线（1 秒采样，保留最近 60 点），磁盘占用一览。
- 启动项页：读取 `HKCU\...\Run` 与 `HKLM\...\Run`，可禁用/启用（写回注册表，需权限的项会提示）。

### 磁盘清理（clean）
覆盖 8 类目标：用户临时文件、系统临时文件、回收站、Windows 更新缓存、缩略图与图标缓存、Chrome 缓存、Edge 缓存、Windows 日志。
带 `*` 的需要管理员权限。清理前会二次确认并给出预计释放体积；清理后自动重新扫描显示结果。

### 磁盘空间地图（diskmap）
选盘 → 扫描 → 矩形树图。方块面积 = 体积占比，颜色按类型（视频红、图片黄、压缩包紫、程序蓝、文档绿、音频粉）。
悬停显示完整路径，单击文件夹进入下一层，「返回上级」回退，右侧列表可双击进入。

### 看图（photos）
打开图片后自动收集同目录图片，`←`/`→`（或空格）切换，`+`/`-` 缩放，`F` 适应窗口，`R` 旋转 90°，幻灯片每 3 秒自动下一张。
透明图片有棋盘格底衬。

---

## 5. 接管系统外壳：风险与恢复（请务必读）

**隐藏系统任务栏**：安全，随时可恢复。点「应用接管」后 NovaShell 会先启动顶栏，再隐藏 `Shell_TrayWnd` / `Shell_SecondaryTrayWnd`。退出顶栏或点「一键恢复系统」即恢复。

**替换 Winlogon Shell**（`HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon\Shell`）：
- 需要管理员权限，程序会二次确认。
- 改写前会把**原值备份**到 `%LOCALAPPDATA%\NovaShell\winlogon_shell_backup.txt`。
- 若出现异常（例如顶栏没起来、桌面空白），恢复方式三选一：
  1. 重新运行 `NovaShell.exe` →「接管与恢复」→ **一键恢复系统**；
  2. 任务管理器（Ctrl+Shift+Esc）→ 运行新任务 → `explorer.exe`；
  3. 安全模式把 `Shell` 值改回 `explorer.exe`（备份文件里就是原值）。
**关于还原点**：安装流程会**自动创建**一个系统还原点（`NovaShell 安装前自动创建`）。它只覆盖安装前的状态；`替换 Winlogon Shell`、`磁盘清理` 等高风险操作**不会**再次创建还原点。所以：
- 首次试玩接管前，建议自己再手动建一个还原点（`系统属性 → 系统保护 → 创建`）；
- 清理磁盘前请确认勾选项，删除的缓存不进入回收站，还原点也无法恢复被清理的文件内容（还原点恢复的是系统文件与注册表）。

**卸载**：控制中心「组件」页 → **卸载**。会删除安装目录文件、移除开机自启项、恢复系统任务栏；`config.ini` 与备份文件保留在 `%LOCALAPPDATA%\NovaShell\`，确认无误后可整个文件夹删掉。

---

## 6. 系统要求

- Windows 10 / 11，x64（Windows 7/8 未测试）。
- 无运行库要求：不需要 .NET、不需要 VC++ 运行库（Rust 静态链接）。
- 未签名 exe 首次运行可能被 SmartScreen 拦截：点「更多信息 → 仍要运行」。企业环境可用自签名证书重新签名。
- 建议 4GB 内存以上；顶栏常驻内存约 15–30MB。

---

## 7. 从源码构建

需要 Rust 1.75+ 与 **MSVC 或 MinGW** 工具链。

```powershell
# 方式一：MSVC（推荐，需安装 Visual Studio Build Tools 的 C++ 组件）
rustup target add x86_64-pc-windows-msvc
cargo build --release --target x86_64-pc-windows-msvc
# 产物：target\x86_64-pc-windows-msvc\release\NovaShell.exe

# 方式二：MinGW（无需 VS）
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

在 Linux 上交叉编译（本项目即如此产出）：

```bash
sudo apt install gcc-mingw-w64-x86-64
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
```

仓库内的 `build.bat` / `build.ps1` 会一键完成 release 构建并打印产物路径。

源码结构：

```
src/
  main.rs      入口与子命令分派
  util.rs      路径/配置/日志/系统对话框/单实例
  sys.rs       Win32 封装：进程、磁盘、注册表、回收站、AppBar
  theme.rs     调色板 + GDI 绘制助手（抗锯齿文本、圆角、位图）
  launcher.rs  控制中心（安装/接管/恢复/外观）
  topbar.rs    顶栏 + 开始菜单
  explorer.rs  标签式文件管理器
  search.rs    MFT + 并行遍历双引擎搜索
  taskmgr.rs   进程 / 性能 / 启动项
  clean.rs     磁盘清理
  diskmap.rs   矩形树图空间地图
  photos.rs    看图
```

---

## 8. 已知限制

- 文件列表暂不显示系统文件图标（nwg 未暴露从 HICON 构造 `Icon` 的接口），改用类型文字与大小列区分。
- 顶栏的窗口按钮列表每 2 秒刷新一次，新开窗口最多 2 秒后才出现。
- 搜索的 MFT 引擎需要管理员权限；非管理员时速度取决于磁盘数量与文件数。
- 没有代码签名证书，首次运行会有 SmartScreen 提示。
- 主题色目前作用于 NovaShell 自绘区域；系统对话框（如打开文件）仍跟随系统主题。

---

## 9. 许可

MIT OR Apache-2.0，见 `LICENSE-MIT` / `LICENSE-APACHE`。

第三方依赖：`native-windows-gui`(MIT)、`winapi`(MIT/Apache-2.0)、`image`(MIT/Apache-2.0)。

---

## 10. 致谢

界面范式参考了 Windows 自身与 GitHub 上若干"Rust 重写 Windows 外壳"的公开作品（例如 WinRust），本项目为其思路的**独立实现**，代码全部重新编写，并在组件数量、搜索双引擎、清理透明度、空间地图、接管可逆性等方面做了增强。特此致谢开源社区。