//! 公共工具：路径、配置、格式化、日志、系统对话框。
#![allow(dead_code)]

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_NAME: &str = "NovaShell";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------- 字符串/宽字符

pub fn wide<S: AsRef<OsStr>>(s: S) -> Vec<u16> {
    let mut v: Vec<u16> = s.as_ref().encode_wide().collect();
    v.push(0);
    v
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn os_from_wide(buf: &[u16]) -> OsString {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end])
}

// ---------------------------------------------------------------- 数值格式化

pub fn fmt_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn fmt_count(n: usize) -> String {
    // 1234567 -> 1,234,567
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in bytes.iter().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*c as char);
    }
    out
}

pub fn fmt_duration_ms(ms: u128) -> String {
    if ms < 1000 {
        format!("{} ms", ms)
    } else {
        format!("{:.2} s", ms as f64 / 1000.0)
    }
}

/// 文件修改时间，本地时区 yyyy-MM-dd HH:mm
pub fn file_time_str(meta: &std::fs::Metadata) -> String {
    use winapi::shared::minwindef::FILETIME;
    use winapi::um::minwinbase::SYSTEMTIME;
    use winapi::um::fileapi::FileTimeToLocalFileTime;
    use winapi::um::timezoneapi::FileTimeToSystemTime;

    let modified = match meta.modified() {
        Ok(t) => t,
        Err(_) => return String::from("-"),
    };
    let since_epoch = match modified.duration_since(UNIX_EPOCH) {
        Ok(d) => d,
        Err(_) => return String::from("-"),
    };
    // 1601-01-01 到 1970-01-01 之间的 100ns 数
    const EPOCH_DIFF: u64 = 11_644_473_600 * 10_000_000;
    let ticks = since_epoch.as_nanos() as u64 / 100 + EPOCH_DIFF;
    let ft = FILETIME {
        dwLowDateTime: (ticks & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    unsafe {
        let mut local: FILETIME = std::mem::zeroed();
        let mut st: SYSTEMTIME = std::mem::zeroed();
        if FileTimeToLocalFileTime(&ft, &mut local) != 0 && FileTimeToSystemTime(&local, &mut st) != 0 {
            format!(
                "{:04}-{:02}-{:02} {:02}:{:02}",
                st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute
            )
        } else {
            String::from("-")
        }
    }
}

pub fn now_string() -> String {
    use winapi::um::minwinbase::SYSTEMTIME;
    use winapi::um::sysinfoapi::GetLocalTime;
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
        )
    }
}

// ---------------------------------------------------------------- 路径

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("NovaShell.exe"))
}

pub fn local_appdata() -> PathBuf {
    match std::env::var_os("LOCALAPPDATA") {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from("C:\\Users\\Public"),
    }
}

pub fn roaming_appdata() -> PathBuf {
    match std::env::var_os("APPDATA") {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from("C:\\Users\\Public"),
    }
}

pub fn data_dir() -> PathBuf {
    let dir = local_appdata().join(APP_NAME);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn config_path() -> PathBuf {
    data_dir().join("config.ini")
}

pub fn log_path() -> PathBuf {
    data_dir().join("nova.log")
}

pub fn installed_exe() -> PathBuf {
    data_dir().join("NovaShell.exe")
}

pub fn known_folder(id: i32) -> Option<PathBuf> {
    use winapi::um::shlobj::SHGetFolderPathW;
    use winapi::shared::minwindef::MAX_PATH;
    unsafe {
        let mut buf = [0u16; MAX_PATH as usize];
        let hr = SHGetFolderPathW(std::ptr::null_mut(), id, std::ptr::null_mut(), 0, buf.as_mut_ptr());
        if hr == 0 {
            Some(PathBuf::from(from_wide(&buf)))
        } else {
            None
        }
    }
}

pub fn desktop_dir() -> PathBuf {
    known_folder(0x0010).unwrap_or_else(|| local_appdata().join("Desktop"))
}

pub fn downloads_dir() -> PathBuf {
    let p = local_appdata().join("Downloads");
    if p.exists() {
        p
    } else {
        roaming_appdata().join("Downloads")
    }
}

pub fn appdata_roaming() -> PathBuf {
    roaming_appdata()
}

pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

// ---------------------------------------------------------------- 日志

pub fn log(msg: &str) {
    use std::io::Write;
    let line = format!("[{}] {}\r\n", now_string(), msg);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path())
    {
        let _ = f.write_all(line.as_bytes());
    }
}

// ---------------------------------------------------------------- 系统对话框

pub fn message(title: &str, text: &str) {
    use winapi::um::winuser::{MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND};
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(title).as_ptr(),
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND,
        );
    }
}

pub fn error_box(title: &str, text: &str) {
    use winapi::um::winuser::{MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND};
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(title).as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

pub fn confirm(title: &str, text: &str) -> bool {
    use winapi::um::winuser::{MessageBoxW, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO};
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(text).as_ptr(),
            wide(title).as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_SETFOREGROUND,
        ) == IDYES
    }
}

pub fn open_path(path: &Path) {
    use winapi::um::shellapi::ShellExecuteW;
    use winapi::um::winuser::SW_SHOWNORMAL;
    let op = wide("open");
    let file = wide(path);
    unsafe {
        let _ = ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn reveal_in_explorer(path: &Path) {
    use winapi::um::shellapi::ShellExecuteW;
    use winapi::um::winuser::SW_SHOWNORMAL;
    let op = wide("open");
    let exe = wide("explorer.exe");
    let params = wide(format!("/select,\"{}\"", path.display()));
    unsafe {
        let _ = ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            exe.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}

// ---------------------------------------------------------------- 进程

/// 以指定模式启动一个新的 NovaShell 实例
pub fn spawn_mode(mode: &str, arg: Option<&Path>) -> bool {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    let exe = exe_path();
    let mut cmd = Command::new(&exe);
    cmd.arg(mode);
    if let Some(a) = arg {
        cmd.arg(a);
    }
    cmd.creation_flags(0x0800_0000); // CREATE_UNICODE_ENVIRONMENT, 避免弹出控制台
    match cmd.spawn() {
        Ok(_) => true,
        Err(e) => {
            log(&format!("spawn {} failed: {}", mode, e));
            false
        }
    }
}

pub fn is_elevated() -> bool {
    use winapi::shared::minwindef::DWORD;
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::{GetCurrentProcess, OpenProcessToken};
    use winapi::um::securitybaseapi::GetTokenInformation;
    use winapi::um::winnt::{TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let mut elevation: TOKEN_ELEVATION = std::mem::zeroed();
        let mut len: DWORD = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as DWORD,
            &mut len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

pub fn relaunch_as_admin(mode: &str) -> bool {
    use winapi::um::shellapi::ShellExecuteW;
    use winapi::um::winuser::SW_SHOWNORMAL;
    let exe = exe_path();
    let op = wide("runas");
    let file = wide(&exe);
    let params = wide(mode);
    unsafe {
        let r = ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            params.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        ) as isize;
        r > 32
    }
}

// ---------------------------------------------------------------- 配置

#[derive(Clone, Debug)]
pub struct Config {
    pub theme: String,          // "dark" | "light"
    pub accent: String,         // "violet" | "cyan" | "green" | "amber"
    pub autostart: bool,
    pub hide_system_taskbar: bool,
    pub shell_replace: bool,
    pub topbar_show_stats: bool,
    pub search_usn: bool,
    pub install_dir_ready: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: "dark".to_string(),
            accent: "violet".to_string(),
            autostart: false,
            hide_system_taskbar: false,
            shell_replace: false,
            topbar_show_stats: true,
            search_usn: true,
            install_dir_ready: false,
        }
    }
}

impl Config {
    pub fn load() -> Config {
        let mut cfg = Config::default();
        if let Ok(text) = std::fs::read_to_string(config_path()) {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                    continue;
                }
                let mut it = line.splitn(2, '=');
                let k = it.next().unwrap_or("").trim();
                let v = it.next().unwrap_or("").trim();
                match k {
                    "theme" => cfg.theme = v.to_string(),
                    "accent" => cfg.accent = v.to_string(),
                    "autostart" => cfg.autostart = v == "1",
                    "hide_system_taskbar" => cfg.hide_system_taskbar = v == "1",
                    "shell_replace" => cfg.shell_replace = v == "1",
                    "topbar_show_stats" => cfg.topbar_show_stats = v == "1",
                    "search_usn" => cfg.search_usn = v == "1",
                    "install_dir_ready" => cfg.install_dir_ready = v == "1",
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn save(&self) -> bool {
        let text = format!(
            "; NovaShell configuration\r\ntheme={}\r\naccent={}\r\nautostart={}\r\nhide_system_taskbar={}\r\nshell_replace={}\r\ntopbar_show_stats={}\r\nsearch_usn={}\r\ninstall_dir_ready={}\r\n",
            self.theme,
            self.accent,
            self.autostart as u8,
            self.hide_system_taskbar as u8,
            self.shell_replace as u8,
            self.topbar_show_stats as u8,
            self.search_usn as u8,
            self.install_dir_ready as u8
        );
        std::fs::write(config_path(), text).is_ok()
    }
}

// ---------------------------------------------------------------- 单实例

pub struct MutexGuard {
    handle: winapi::shared::ntdef::HANDLE,
}

impl Drop for MutexGuard {
    fn drop(&mut self) {
        unsafe {
            winapi::um::handleapi::CloseHandle(self.handle);
        }
    }
}

/// 返回 None 表示已经有一个同类实例在运行
pub fn single_instance(name: &str) -> Option<MutexGuard> {
    use winapi::um::errhandlingapi::GetLastError;
    use winapi::um::synchapi::CreateMutexW;
    use winapi::shared::winerror::ERROR_ALREADY_EXISTS;
    let n = wide(name);
    unsafe {
        let h = CreateMutexW(std::ptr::null_mut(), 0, n.as_ptr());
        if h.is_null() {
            return Some(MutexGuard { handle: h });
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            winapi::um::handleapi::CloseHandle(h);
            None
        } else {
            Some(MutexGuard { handle: h })
        }
    }
}

// ---------------------------------------------------------------- 时间工具

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}