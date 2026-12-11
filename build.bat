@echo off
chcp 65001 >nul
setlocal
echo ============================================
echo   NovaShell 一键构建（release）
echo ============================================
where cargo >nul 2>nul
if errorlevel 1 (
  echo [错误] 未找到 cargo，请先安装 Rust: https://rustup.rs
  pause
  exit /b 1
)
if not exist "Cargo.toml" (
  echo [错误] 请在项目根目录（含 Cargo.toml）运行本脚本
  pause
  exit /b 1
)
echo [1/2] 编译中（首次编译约 2-5 分钟）...
cargo build --release
if errorlevel 1 (
  echo [错误] 编译失败，请查看上方报错
  pause
  exit /b 1
)
echo [2/2] 完成
set OUT=target\release\NovaShell.exe
for %%F in ("%OUT%") do echo 产物: %%~fF  (%%~zF 字节)
echo.
echo 双击该 exe 即可启动控制中心。接管系统外壳请以管理员身份运行。
pause
