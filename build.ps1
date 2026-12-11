# NovaShell 一键构建（release）
$ErrorActionPreference = "Stop"
Write-Host "==== NovaShell release build ====" -ForegroundColor Cyan
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "[错误] 未找到 cargo，请先安装 Rust: https://rustup.rs" -ForegroundColor Red
    exit 1
}
if (-not (Test-Path "Cargo.toml")) {
    Write-Host "[错误] 请在项目根目录（含 Cargo.toml）运行本脚本" -ForegroundColor Red
    exit 1
}
cargo build --release
if ($LASTEXITCODE -ne 0) { Write-Host "[错误] 编译失败" -ForegroundColor Red; exit 1 }
$out = Join-Path (Get-Location) "target\release\NovaShell.exe"
$f = Get-Item $out
Write-Host ("产物: {0}  ({1:N0} 字节)" -f $f.FullName, $f.Length) -ForegroundColor Green
