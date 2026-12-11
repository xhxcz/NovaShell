//! 系统信息与 Windows 集成（进程、磁盘、任务栏、开机自启、Shell 接管）。
#![allow(dead_code)]

use crate::util::{from_wide, wide};
use std::path::PathBuf;

// ---------------------------------------------------------------- CPU

pub struct CpuMeter {
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    pub usage: f32,
    pub cores: u32,
}

impl CpuMeter {
    pub fn new() -> CpuMeter {
        use winapi::um::sysinfoapi::GetSystemInfo;
        let mut m = CpuMeter {
            prev_idle: 0,
            prev_kernel: 0,
            prev_user: 0,
            usage: 0.0,
            cores: 1,
        };
        unsafe {
            let mut si: winapi::um::sysinfoapi::SYSTEM_INFO = std::mem::zeroed();
            GetSystemInfo(&mut si);
            m.cores = si.dwNumberOfProcessors.max(1);
        }
        m.sample();
        m
    }

    fn raw() -> (u64, u64, u64) {
        use winapi::shared::minwindef::FILETIME;
        use winapi::um::processthreadsapi::GetSystemTimes;
        unsafe {
            let mut idle: FILETIME = std::mem::zeroed();
            let mut kernel: FILETIME = std::mem::zeroed();
            let mut user: FILETIME = std::mem::zeroed();
            GetSystemTimes(&mut idle, &mut kernel, &mut user);
            let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
            (f(idle), f(kernel), f(user))
        }
    }

    pub fn sample(&mut self) -> f32 {
        let (idle, kernel, user) = CpuMeter::raw();
        let di = idle.saturating_sub(self.prev_idle);
        let dk = kernel.saturating_sub(self.prev_kernel);
        let du = user.saturating_sub(self.prev_user);
        self.prev_idle = idle;
        self.prev_kernel = kernel;
        self.prev_user = user;
        let total = dk + du;
        if total == 0 {
            return self.usage;
        }
        let busy = total.saturating_sub(di);
        self.usage = (busy as f64 / total as f64 * 100.0).clamp(0.0, 100.0) as f32;
        self.usage
    }
}

// ---------------------------------------------------------------- 内存

pub struct MemInfo {
    pub total: u64,
    pub used: u64,
    pub percent: f32,
}

pub fn mem_info() -> MemInfo {
    use winapi::um::sysinfoapi::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut ms: MEMORYSTATUSEX = std::mem::zeroed();
        ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut ms) == 0 {
            return MemInfo { total: 0, used: 0, percent: 0.0 };
        }
        MemInfo {
            total: ms.ullTotalPhys,
            used: ms.ullTotalPhys.saturating_sub(ms.ullAvailPhys),
            percent: ms.dwMemoryLoad as f32,
        }
    }
}

pub fn uptime_secs() -> u64 {
    use winapi::um::sysinfoapi::GetTickCount64;
    unsafe { GetTickCount64() / 1000 }
}

// ---------------------------------------------------------------- 磁盘

pub struct DriveInfo {
    pub letter: String,
    pub label: String,
    pub fs: String,
    pub total: u64,
    pub free: u64,
    pub removable: bool,
}

pub fn drives() -> Vec<DriveInfo> {
    use winapi::um::fileapi::GetDiskFreeSpaceExW;
    use winapi::um::fileapi::{GetDriveTypeW, GetVolumeInformationW};
    use winapi::um::winbase::{DRIVE_FIXED, DRIVE_REMOTE, DRIVE_REMOVABLE};

    let mut out = Vec::new();
    let mask = unsafe { winapi::um::fileapi::GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let root_w = wide(&root);
        let dtype = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if dtype != DRIVE_FIXED && dtype != DRIVE_REMOVABLE && dtype != DRIVE_REMOTE {
            continue;
        }
        let mut free_avail: u64 = 0;
        let mut total: u64 = 0;
        let mut total_free: u64 = 0;
        let ok = unsafe {
            GetDiskFreeSpaceExW(root_w.as_ptr(), &mut free_avail as *mut _ as *mut _, &mut total as *mut _ as *mut _, &mut total_free as *mut _ as *mut _)
        };
        let mut label_buf = [0u16; 64];
        let mut fs_buf = [0u16; 32];
        unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                label_buf.as_mut_ptr(),
                64,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_buf.as_mut_ptr(),
                32,
            );
        }
        let mut label = from_wide(&label_buf);
        if label.is_empty() {
            label = format!("本地磁盘");
        }
        out.push(DriveInfo {
            letter: letter.to_string(),
            label,
            fs: from_wide(&fs_buf),
            total: if ok != 0 { total } else { 0 },
            free: if ok != 0 { free_avail } else { 0 },
            removable: dtype == DRIVE_REMOVABLE,
        });
    }
    out
}

// ---------------------------------------------------------------- 进程

#[derive(Clone)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub path: String,
    pub mem_bytes: u64,
    pub cpu_percent: f32,
    pub threads: u32,
    pub ticks: u64,
}

fn proc_times(pid: u32) -> Option<(u64, u64)> {
    use winapi::shared::minwindef::FILETIME;
    use winapi::um::processthreadsapi::{GetProcessTimes, OpenProcess};
    use winapi::um::winnt::PROCESS_QUERY_LIMITED_INFORMATION;
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut c: FILETIME = std::mem::zeroed();
        let mut e: FILETIME = std::mem::zeroed();
        let mut k: FILETIME = std::mem::zeroed();
        let mut u: FILETIME = std::mem::zeroed();
        let ok = GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u);
        winapi::um::handleapi::CloseHandle(h);
        if ok == 0 {
            return None;
        }
        let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
        Some((f(k), f(u)))
    }
}

pub fn process_path(pid: u32) -> String {
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::OpenProcess;
    use winapi::um::psapi::K32GetModuleFileNameExW;
    use winapi::um::winnt::{PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut buf = [0u16; 1024];
        let len = K32GetModuleFileNameExW(h, std::ptr::null_mut(), buf.as_mut_ptr(), 1024);
        CloseHandle(h);
        if len == 0 {
            String::new()
        } else {
            from_wide(&buf[..len as usize])
        }
    }
}

pub fn list_processes(prev_cpu: &std::collections::HashMap<u32, (u64, std::time::Instant)>, cores: u32) -> Vec<ProcessInfo> {
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::psapi::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use winapi::um::tlhelp32::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use winapi::um::winnt::{PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ};

    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap as isize == -1 {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let pid = entry.th32ProcessID;
            let name = from_wide(&entry.szExeFile);
            let mut mem = 0u64;
            let mut path = std::string::String::new();
            let h = winapi::um::processthreadsapi::OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                0,
                pid,
            );
            if !h.is_null() {
                let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                if K32GetProcessMemoryInfo(h, &mut pmc, pmc.cb) != 0 {
                    mem = pmc.WorkingSetSize as u64;
                }
                CloseHandle(h);
            }
            if !name.is_empty() {
                path = process_path(pid);
            }
            // CPU 使用率：与上次采样的时间差
            let mut cpu = 0.0f32;
            let mut ticks = 0u64;
            if let Some((kt, ut)) = proc_times(pid) {
                ticks = kt + ut;
                if let Some((prev, at)) = prev_cpu.get(&pid) {
                    let now_ticks = kt + ut;
                    let delta = now_ticks.saturating_sub(*prev) as f64;
                    let elapsed = at.elapsed().as_secs_f64();
                    if elapsed > 0.05 {
                        // 100ns 单位，除以核心数换算成整机百分比
                        cpu = (delta / (elapsed * 10_000_000.0) * 100.0 / cores.max(1) as f64) as f32;
                        cpu = cpu.clamp(0.0, 100.0);
                    }
                }
            }
            out.push(ProcessInfo {
                pid,
                name,
                path,
                mem_bytes: mem,
                cpu_percent: cpu,
                threads: entry.cntThreads,
                ticks,
            });
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    out
}

pub fn cpu_snapshot() -> std::collections::HashMap<u32, (u64, std::time::Instant)> {
    let mut map = std::collections::HashMap::new();
    for p in 0..40000u32 {
        if let Some((k, u)) = proc_times(p) {
            map.insert(p, (k + u, std::time::Instant::now()));
        }
    }
    map
}

pub fn kill_process(pid: u32) -> bool {
    use winapi::um::handleapi::CloseHandle;
    use winapi::um::processthreadsapi::{OpenProcess, TerminateProcess};
    use winapi::um::winnt::PROCESS_TERMINATE;
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE, 0, pid);
        if h.is_null() {
            return false;
        }
        let ok = TerminateProcess(h, 1) != 0;
        CloseHandle(h);
        ok
    }
}

// ---------------------------------------------------------------- 任务栏 / Shell

fn find_window(class: &str) -> winapi::shared::windef::HWND {
    use winapi::um::winuser::FindWindowW;
    let c = wide(class);
    unsafe { FindWindowW(c.as_ptr(), std::ptr::null()) }
}

pub fn set_system_taskbar_visible(visible: bool) {
    use winapi::um::winuser::{ShowWindow, SW_HIDE, SW_SHOW};
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let hwnd = find_window(class);
        if !hwnd.is_null() {
            unsafe {
                ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
            }
        }
    }
}

pub fn system_taskbar_hwnd() -> isize {
    find_window("Shell_TrayWnd") as isize
}

pub fn restart_explorer() {
    use winapi::um::winuser::{PostMessageW, WM_CLOSE};
    let hwnd = find_window("Shell_TrayWnd");
    if !hwnd.is_null() {
        unsafe {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
    }
}

// ---------------------------------------------------------------- 注册表

fn reg_open(root: isize, subkey: &str, write: bool) -> Option<winapi::shared::minwindef::HKEY> {
    use winapi::um::winnt::{KEY_READ, KEY_WRITE};
    use winapi::um::winreg::RegCreateKeyExW;
    use winapi::um::winnt::KEY_SET_VALUE;
    const KEY_WOW64_64KEY: u32 = 0x0100;
    unsafe {
        let mut hkey: winapi::shared::minwindef::HKEY = std::ptr::null_mut();
        let sub = wide(subkey);
        let access = if write { KEY_SET_VALUE | KEY_READ } else { KEY_READ } | KEY_WOW64_64KEY;
        let r = RegCreateKeyExW(
            root as *mut _,
            sub.as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            access,
            std::ptr::null_mut(),
            &mut hkey,
            std::ptr::null_mut(),
        );
        if r == 0 {
            Some(hkey)
        } else {
            None
        }
    }
}

fn reg_close(h: winapi::shared::minwindef::HKEY) {
    unsafe {
        winapi::um::winreg::RegCloseKey(h);
    }
}

pub fn reg_set_string(root: isize, subkey: &str, name: &str, value: &str) -> bool {
    use winapi::um::winnt::REG_SZ;
    use winapi::um::winreg::RegSetValueExW;
    if let Some(h) = reg_open(root, subkey, true) {
        let n = wide(name);
        let v = wide(value);
        let bytes = (v.len() * 2) as u32;
        let r = unsafe {
            RegSetValueExW(h, n.as_ptr(), 0, REG_SZ, v.as_ptr() as *const u8, bytes)
        };
        reg_close(h);
        r == 0
    } else {
        false
    }
}

pub fn reg_get_string(root: isize, subkey: &str, name: &str) -> Option<String> {
    use winapi::um::winnt::{REG_EXPAND_SZ, REG_SZ};
    use winapi::um::winreg::RegQueryValueExW;
    if let Some(h) = reg_open(root, subkey, false) {
        let n = wide(name);
        let mut ty: u32 = 0;
        let mut size: u32 = 0;
        unsafe {
            let r = RegQueryValueExW(
                h,
                n.as_ptr(),
                std::ptr::null_mut(),
                &mut ty,
                std::ptr::null_mut(),
                &mut size,
            );
            if r != 0 || size == 0 {
                reg_close(h);
                return None;
            }
            let mut buf: Vec<u16> = vec![0; (size / 2 + 1) as usize];
            let mut size2 = size;
            let r2 = RegQueryValueExW(
                h,
                n.as_ptr(),
                std::ptr::null_mut(),
                &mut ty,
                buf.as_mut_ptr() as *mut u8,
                &mut size2,
            );
            reg_close(h);
            if r2 == 0 && (ty == REG_SZ || ty == REG_EXPAND_SZ) {
                Some(from_wide(&buf))
            } else {
                None
            }
        }
    } else {
        None
    }
}

pub fn reg_delete_value(root: isize, subkey: &str, name: &str) -> bool {
    use winapi::um::winreg::{RegDeleteValueW, RegOpenKeyExW};
    use winapi::um::winnt::KEY_SET_VALUE;
    unsafe {
        let mut hkey: winapi::shared::minwindef::HKEY = std::ptr::null_mut();
        let sub = wide(subkey);
        let r = RegOpenKeyExW(root as *mut _, sub.as_ptr(), 0, KEY_SET_VALUE, &mut hkey);
        if r != 0 {
            return false;
        }
        let n = wide(name);
        let r2 = RegDeleteValueW(hkey, n.as_ptr());
        reg_close(hkey);
        r2 == 0
    }
}

pub fn reg_enum_values(root: isize, subkey: &str) -> Vec<(String, String)> {
    use winapi::um::winnt::{KEY_READ, REG_SZ};
    use winapi::um::winreg::{RegEnumValueW, RegOpenKeyExW};
    let mut out = Vec::new();
    unsafe {
        let mut hkey: winapi::shared::minwindef::HKEY = std::ptr::null_mut();
        let sub = wide(subkey);
        if RegOpenKeyExW(root as *mut _, sub.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return out;
        }
        let mut idx = 0u32;
        loop {
            let mut name = [0u16; 512];
            let mut name_len = 512u32;
            let mut ty = 0u32;
            let mut data = [0u8; 2048];
            let mut data_len = 2048u32;
            let r = RegEnumValueW(
                hkey,
                idx,
                name.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                &mut ty,
                data.as_mut_ptr(),
                &mut data_len,
            );
            if r != 0 {
                break;
            }
            if ty == REG_SZ {
                let wdata = std::slice::from_raw_parts(data.as_ptr() as *const u16, data_len as usize / 2);
                out.push((from_wide(&name[..name_len as usize]), from_wide(wdata)));
            }
            idx += 1;
        }
        reg_close(hkey);
    }
    out
}

pub const HKCU: isize = 0x8000_0001u32 as i32 as isize;
pub const HKLM: isize = 0x8000_0002u32 as i32 as isize;

pub fn autostart_set(exe: &PathBuf, enable: bool) -> bool {
    let run_key = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    if enable {
        reg_set_string(HKCU, run_key, "NovaShell", &format!("\"{}\" topbar", exe.display()))
    } else {
        reg_delete_value(HKCU, run_key, "NovaShell") || true
    }
}

pub fn autostart_get() -> bool {
    let run_key = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    reg_get_string(HKCU, run_key, "NovaShell").is_some()
}

const WINLOGON: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Winlogon";

pub fn shell_get() -> String {
    reg_get_string(HKLM, WINLOGON, "Shell").unwrap_or_else(|| "explorer.exe".to_string())
}

pub fn shell_set(value: &str) -> bool {
    // 先备份原始值到配置目录
    let orig = shell_get();
    let _ = std::fs::write(crate::util::data_dir().join("winlogon_shell_backup.txt"), &orig);
    reg_set_string(HKLM, WINLOGON, "Shell", value)
}

// ---------------------------------------------------------------- 回收站

pub fn recycle_bin_bytes() -> u64 {
    use winapi::um::shellapi::SHQueryRecycleBinW;
    #[repr(C)]
    struct QueryInfo {
        cb_size: u32,
        i64_num_items: i64,
        i64_size: i64,
    }
    let mut info = QueryInfo { cb_size: 0, i64_num_items: 0, i64_size: 0 };
    info.cb_size = std::mem::size_of::<QueryInfo>() as u32;
    unsafe {
        let r = SHQueryRecycleBinW(std::ptr::null(), &mut info as *mut _ as *mut _);
        if r == 0 {
            info.i64_size.max(0) as u64
        } else {
            0
        }
    }
}

pub fn empty_recycle_bin() -> bool {
    use winapi::um::shellapi::{SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND};
    unsafe {
        SHEmptyRecycleBinW(
            std::ptr::null_mut(),
            std::ptr::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        ) == 0
    }
}

// ---------------------------------------------------------------- 删除到回收站

pub fn delete_to_recycle_bin(path: &std::path::Path) -> bool {
    use winapi::um::shellapi::{SHFileOperationW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT, SHFILEOPSTRUCTW};
    unsafe {
        let mut from = crate::util::wide(path);
        from.push(0); // 双 null 结尾
        let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
        op.wFunc = FO_DELETE as u32;
        op.pFrom = from.as_ptr();
        op.fFlags = FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT;
        SHFileOperationW(&mut op) == 0
    }
}

// ---------------------------------------------------------------- 系统还原点

#[repr(C)]
struct RestorePointInfoW {
    event_type: u32,
    restore_pt_type: u32,
    sequence_number: i64,
    description: [u16; 257],
}

#[repr(C)]
struct StateMgrStatus {
    sequence_number: i64,
    status: u32,
}

#[link(name = "srclient")]
extern "system" {
    fn SRSetRestorePointW(spec: *mut RestorePointInfoW, status: *mut StateMgrStatus) -> i32;
}

const BEGIN_SYSTEM_CHANGE: u32 = 100;
const END_SYSTEM_CHANGE: u32 = 101;
const MODIFY_SETTINGS: u32 = 12;

fn enable_privilege(name: &str) -> bool {
    use winapi::um::processthreadsapi::{GetCurrentProcess, OpenProcessToken};
    use winapi::um::securitybaseapi::AdjustTokenPrivileges;
    use winapi::um::winbase::LookupPrivilegeValueW;
    use winapi::um::winnt::{
        LUID, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
            &mut token,
        ) == 0
        {
            return false;
        }
        let mut luid: LUID = std::mem::zeroed();
        let name_w = crate::util::wide(name);
        if LookupPrivilegeValueW(std::ptr::null(), name_w.as_ptr(), &mut luid) == 0 {
            return false;
        }
        let mut tp: TOKEN_PRIVILEGES = std::mem::zeroed();
        tp.PrivilegeCount = 1;
        tp.Privileges[0].Luid = luid;
        tp.Privileges[0].Attributes = SE_PRIVILEGE_ENABLED;
        AdjustTokenPrivileges(token, 0, &mut tp, 0, std::ptr::null_mut(), std::ptr::null_mut()) != 0
    }
}

fn rp_call(desc: &str, event_type: u32, seq_in: i64) -> Result<i64, String> {
    let mut info = RestorePointInfoW {
        event_type,
        restore_pt_type: MODIFY_SETTINGS,
        sequence_number: seq_in,
        description: [0u16; 257],
    };
    let w = crate::util::wide(desc);
    for (i, c) in w.iter().take(256).enumerate() {
        info.description[i] = *c;
    }
    let mut st = StateMgrStatus { sequence_number: 0, status: 0 };
    let ok = unsafe { SRSetRestorePointW(&mut info, &mut st) };
    if ok != 0 {
        Ok(st.sequence_number)
    } else {
        Err(win_error_text(st.status))
    }
}

fn win_error_text(code: u32) -> String {
    if code == 0 {
        return "未知错误（系统未返回错误码）".into();
    }
    let hint = match code {
        0x80070422 => "系统还原服务（SDRSVC）未启动",
        0x8004230C | 0x8004230D | 0x8004230F => "系统保护已关闭，或还原点被系统限制",
        0x80070005 => "权限不足（未以管理员身份运行）",
        0x80070424 => "系统还原服务不存在（可能被精简系统移除）",
        0x80070FB0 | 0x80042324 => "24 小时内已创建过还原点，系统暂时拒绝新建",
        _ => "系统拒绝创建还原点",
    };
    format!("{}（错误码 0x{:08X}）", hint, code)
}

/// 创建系统还原点。需要管理员权限 + 系统保护开启。
pub fn create_restore_point(desc: &str) -> Result<i64, String> {
    // 还原点 API 需要这两个特权处于“已启用”状态
    enable_privilege("SeBackupPrivilege");
    enable_privilege("SeRestorePrivilege");
    let seq = rp_call(desc, BEGIN_SYSTEM_CHANGE, 0)?;
    // 结束本次系统更改，让还原点真正落地
    let _ = rp_call(desc, END_SYSTEM_CHANGE, seq);
    crate::util::log(&format!("restore point created: seq={}", seq));
    Ok(seq)
}
