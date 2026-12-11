# 把 NovaShell 发布到 GitHub（照 WinRust 的方式）

WinRust 的发布形态是：**源码仓库 + GitHub Actions 自动出 exe + Releases 挂一个 `WinRust.exe`**。
下面的步骤让 NovaShell 一模一样，只是名字不同。

> 文中 `<你的用户名>` 全部替换成你的 GitHub 用户名（例如 `gongmanna`）。

---

## 0. 准备

| 需要 | 说明 |
| --- | --- |
| GitHub 账号 | https://github.com/signup |
| Git | 本机 `git --version` 能出版本号；没有就装 https://git-scm.com/downloads |
| （可选）GitHub CLI | 装了就能用命令行建仓库、发 Release，省去网页点击：https://cli.github.com |

先设置提交身份（只需一次，写你自己的名字和邮箱）：

```bash
git config --global user.name "你的名字"
git config --global user.email "你的邮箱"
```

---

## 1. 本地仓库已经帮你建好了

项目目录 `NovaShell/` 里已经是一个完整的 git 仓库（含 1 次提交和 `v1.0.1` 标签）。
`.gitignore` 已经排除 `target/`（编译中间产物，几百 MB）和 `dist/`（本地打包目录）。

如果你拿到的是源码 zip 而不是带 `.git` 的仓库，执行：

```bash
cd NovaShell
git init -b main
git add .
git commit -m "feat: NovaShell 1.0.1 - native Windows shell suite in Rust"
```

看一眼要提交什么（应该只有源码、README、LICENSE、`res/`、`.github/`）：

```bash
git status
```

---

## 2. 在 GitHub 上建仓库

### 方式 A：网页（最直观）

1. 打开 https://github.com/new
2. **Repository name** 填 `NovaShell`
3. **Description** 填：
   `Windows shell replacement in Rust: topbar, file manager, NTFS search, task manager, disk cleaner, treemap, photo viewer. One 1.3MB exe.`
4. 选 **Public**（想私有就选 Private，但 Actions 分钟数有限额）
5. **不要**勾 "Add a README file" / ".gitignore" / "license"（我们本地都有了，勾了会冲突）
6. 点 **Create repository**

### 方式 B：命令行（gh CLI）

```bash
gh auth login          # 一次性登录，按提示选 GitHub.com → HTTPS → 浏览器授权
gh repo create NovaShell --public --source=. --remote=origin --push
```

这条命令会把仓库建好、remote 配好、代码直接推上去，跳到第 4 步。

---

## 3. 关联远程并推送

创建完仓库后，GitHub 会显示仓库地址，把它加进来：

```bash
git remote add origin https://github.com/<你的用户名>/NovaShell.git
git branch -M main
git push -u origin main
```

推送时要求认证，**不要用账号密码**（GitHub 早已不支持），两种方式二选一：

- **HTTPS + Token**：GitHub → Settings → Developer settings → Personal access tokens → Tokens(classic) → Generate new token，勾 `repo`（和 `workflow`），生成后当密码粘贴。
- **SSH**：`ssh-keygen -t ed25519 -C "你的邮箱"`，把 `~/.ssh/id_ed25519.pub` 内容贴到 GitHub → Settings → SSH and GPG keys，然后把地址换成 `git@github.com:<你的用户名>/NovaShell.git`。

推成功后刷新仓库页面，应该能看到 README 渲染出来（徽章图可能因为 `<你的用户名>` 占位而裂开，见第 5 步）。

---

## 4. 打标签 + 发第一个 Release（关键：exe 挂在这里）

WinRust 的做法就是「tag → Release 附件」。两种方式：

### 方式 A：命令行（推荐，最省事）

```bash
git tag -a v1.0.1 -m "NovaShell 1.0.1: 9 components, restore point before install, EULA"
git push origin v1.0.1
```

仓库里已经带了 `.github/workflows/build.yml`：**只要推上去以 `v` 开头的 tag，GitHub 就会自动在 Windows 机器上编译，并把 `NovaShell.exe` 和 `NovaShell-win64.zip` 直接挂到 Release 上**（用了 `softprops/action-gh-release`，还自动生成更新日志）。

第一次跑大约 3–6 分钟，在仓库的 **Actions** 标签页能看进度。

### 方式 B：网页手动

1. 仓库右侧 **Releases** → **Create a new release**
2. **Choose a tag** 输入 `v1.0.1` → 点 "Create new tag on publish"
3. **Release title**：`NovaShell 1.0.1`
4. 描述里写更新内容（可以直接复制下面这段）：

```
第一个公开版本。

组件（9 个，单文件 exe）
- topbar       顶栏任务栏 + 可搜索开始菜单（AppBar 预留工作区）
- explorer     标签式文件管理器（5 标签、四列排序、新建/重命名/回收站删除）
- search       全盘搜索：管理员走 NTFS MFT，普通权限自动多线程遍历
- taskmgr      进程 / 性能曲线 / 启动项
- clean        磁盘清理（8 类目标，先扫描后清理）
- diskmap      磁盘空间矩形树图（悬停看路径，点击下钻）
- photos       看图（PNG/JPEG/BMP/GIF/WebP/TIFF，缩放旋转幻灯片）
- settings     控制中心（安装、接管、恢复、主题）

安全机制
- 安装前自动创建系统还原点（SRSetRestorePointW）
- 安装前强制阅读用户协议与免责声明
- 接管 Winlogon Shell 前自动备份原值，支持一键恢复

要求：Windows 10/11 x64，无需 .NET / VC++ 运行库。
```

5. 把 `dist/NovaShell.exe` 拖到 **Attach binaries** 区域
6. 点 **Publish release**

> 注意：Release 里挂 exe 是「分发二进制」，**不要**把 `target/` 或 `dist/` 提交进 git，否则仓库会变成几百 MB。

---

## 5. 把占位符换成你自己的

搜索并替换这几处 `<你的用户名>`：

| 文件 | 位置 |
| --- | --- |
| `README.md` | 顶部 build 徽章、第 0 节 Releases 链接 |
| `Cargo.toml` | 建议补上 `repository = "https://github.com/<你的用户名>/NovaShell"` |
| `.github/workflows/build.yml` | 不需要改（用的是相对路径） |

改完再提交推送：

```bash
git add -A
git commit -m "docs: 替换仓库链接占位符"
git push
```

---

## 6. 仓库门面（WinRust 那种"看起来是个正经项目"的感觉）

1. **About 区**（仓库首页右上齿轮）：
   - Description：同第 2 步那句英文
   - Website：可留空
   - **Topics**（影响被搜到）：`rust` `windows` `shell` `taskbar` `file-manager` `task-manager` `ntfs` `win32` `desktop` `native`
2. **License**：仓库里已有 `LICENSE-MIT` + `LICENSE-APACHE`，GitHub 会自动识别为 "MIT OR Apache-2.0"。
3. **截图/动图**：WinRust README 顶部放了几张界面图，这是转化率最高的东西。建议跑起来后截图（顶栏 / 文件管理器 / 搜索 / 空间地图 / 清理 / 协议窗口），放到 `docs/screenshots/`，在 README 里这样插：

   ```markdown
   ![topbar](docs/screenshots/topbar.png)
   ```

   动图用 ScreenToGif 录 5 秒，转成 gif 或 mp4 放进去。
4. **Issues 模板**（可选，显得专业）：`.github/ISSUE_TEMPLATE/bug_report.md`，让人按「系统版本 / 复现步骤 / 报错截图」提 issue。
5. **分支保护**（可选）：Settings → Branches → 保护 `main`，要求 PR 才能合并。

---

## 7. 后续发版（每次改完代码）

```bash
git add -A
git commit -m "fix: 修复搜索双击打不开"
git push
git tag -a v1.0.2 -m "NovaShell 1.0.2"
git push origin v1.0.2
```

推 tag 后 Actions 自动构建并发布新 Release —— 这就是 WinRust 每次更新的流程，不用本地打包。

---

## 8. 常见坑

| 现象 | 原因 / 解决 |
| --- | --- |
| 下载 exe 被杀软/SmartScreen 拦 | 未签名。说明里写清「点更多信息→仍要运行」，或后续买代码签名证书 / 用自签名 |
| Actions 报 `Resource file compilation failed` | 只影响资源编译；workflow 用 MSVC 目标，会自动找 `rc.exe`。若本地 gnu 构建报错，装 mingw 的 `windres` 即可 |
| 推送被拒 `rejected (fetch first)` | 远程有 README 等文件，先 `git pull --rebase origin main` 再推 |
| 仓库几 GB / 推送极慢 | 把 `target/`、`dist/` 提交进去了，`git rm -r --cached target dist` 后提交 |
| Actions 不触发 | 仓库 Settings → Actions → General 里要允许；tag 必须是 `v` 开头才发 Release |
| 中文在 Issue/Release 里乱码 | 文件都按 UTF-8 保存；`.gitattributes` 已配好换行符 |
| 别人 clone 后编译报错 | 让对方装 Rust 1.75+；Windows 上直接 `cargo build --release`（MSVC 需要 VS Build Tools 的 C++ 组件） |

---

## 9. 发布前检查清单

- [ ] `README.md` 里没有 `<你的用户名>` 残留
- [ ] `cargo build --release` 本地能过
- [ ] `git status` 干净，`target/`、`dist/` 没被跟踪
- [ ] 打 tag 前版本号一致：`Cargo.toml` 的 `version`、`res/res.rc` 的 `FILEVERSION`、tag 名
- [ ] Release 附件里有 `NovaShell.exe`，大小约 1.3MB
- [ ] README 第 0 节能点开 Releases 链接
- [ ] 有至少一张真实截图
