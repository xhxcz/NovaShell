//! 磁盘清理：临时文件、回收站、更新缓存、浏览器缓存、日志。
#![allow(dead_code)]

use crate::sys;
use crate::theme;
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};

struct Target {
    name: String,
    desc: String,
    path: Option<PathBuf>,
    recycle: bool,
}

enum Msg {
    Size(usize, u64, usize),
    Done,
}

pub struct CleanApp {
    window: nwg::Window,
    checks: Vec<nwg::CheckBox>,
    lbl_total: nwg::Label,
    lbl_status: nwg::Label,
    btn_scan: nwg::Button,
    btn_clean: nwg::Button,
    btn_all: nwg::Button,
    timer: nwg::AnimationTimer,
    pal: theme::Palette,
    f_big: theme::Font,
    targets: Vec<Target>,
    sizes: RefCell<Vec<(u64, usize)>>,
    rx: RefCell<Option<Receiver<Msg>>>,
}

fn build_targets() -> Vec<Target> {
    let local = util::local_appdata();
    let win = PathBuf::from("C:\\Windows");
    let mut v = Vec::new();
    v.push(Target {
        name: "用户临时文件".into(),
        desc: "%TEMP%".into(),
        path: Some(util::temp_dir()),
        recycle: false,
    });
    v.push(Target {
        name: "系统临时文件".into(),
        desc: "C:\\Windows\\Temp".into(),
        path: Some(win.join("Temp")),
        recycle: false,
    });
    v.push(Target {
        name: "回收站".into(),
        desc: "已删除但未清空的文件".into(),
        path: None,
        recycle: true,
    });
    v.push(Target {
        name: "Windows 更新缓存".into(),
        desc: "SoftwareDistribution\\Download".into(),
        path: Some(win.join("SoftwareDistribution\\Download")),
        recycle: false,
    });
    v.push(Target {
        name: "缩略图与图标缓存".into(),
        desc: "Explorer 缓存数据库".into(),
        path: Some(local.join("Microsoft\\Windows\\Explorer")),
        recycle: false,
    });
    v.push(Target {
        name: "Chrome 缓存".into(),
        desc: "User Data\\Default\\Cache".into(),
        path: Some(local.join("Google\\Chrome\\User Data\\Default\\Cache")),
        recycle: false,
    });
    v.push(Target {
        name: "Edge 缓存".into(),
        desc: "User Data\\Default\\Cache".into(),
        path: Some(local.join("Microsoft\\Edge\\User Data\\Default\\Cache")),
        recycle: false,
    });
    v.push(Target {
        name: "Windows 日志".into(),
        desc: "C:\\Windows\\Logs".into(),
        path: Some(win.join("Logs")),
        recycle: false,
    });
    v
}

fn dir_size(path: &PathBuf, depth: u32, files: &mut usize) -> u64 {
    if depth > 6 || *files > 300_000 {
        return 0;
    }
    let mut total = 0u64;
    let rd = match std::fs::read_dir(path) {
        Ok(r) => r,
        Err(_) => return 0,
    };
    for e in rd.flatten() {
        let p = e.path();
        let ft = match e.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_dir() {
            total += dir_size(&p, depth + 1, files);
        } else if ft.is_file() {
            if let Ok(m) = e.metadata() {
                total += m.len();
                *files += 1;
            }
            if *files > 300_000 {
                return total;
            }
        }
    }
    total
}

fn remove_contents(path: &PathBuf, depth: u32, stats: &mut (u64, usize)) {
    if depth > 8 {
        return;
    }
    let rd = match std::fs::read_dir(path) {
        Ok(r) => r,
        Err(_) => return,
    };
    for e in rd.flatten() {
        let p = e.path();
        let ft = match e.file_type() {
            Ok(t) => t,
            Err(_) => continue,
        };
        if ft.is_dir() {
            remove_contents(&p, depth + 1, stats);
            let _ = std::fs::remove_dir(&p);
        } else {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            if std::fs::remove_file(&p).is_ok() {
                stats.0 += size;
                stats.1 += 1;
            }
        }
    }
}

impl CleanApp {
    pub fn build() -> CleanApp {
        let cfg = Config::load();
        let pal = theme::palette(&cfg);

        let mut ui_font = nwg::Font::default();
        if nwg::Font::builder()
            .family("Microsoft YaHei UI")
            .size(16)
            .build(&mut ui_font)
            .is_ok()
        {
            nwg::Font::set_global_default(Some(ui_font));
        }

        let mut window = nwg::Window::default();
        nwg::Window::builder()
            .size((900, 620))
            .position((320, 160))
            .title("NovaShell 磁盘清理")
            .flags(nwg::WindowFlags::MAIN_WINDOW)
            .build(&mut window)
            .unwrap();

        let mut head = nwg::Label::default();
        nwg::Label::builder()
            .text("选择要清理的项目，先扫描再清理。带 * 的项目需要管理员权限。")
            .parent(&window)
            .position((20, 14))
            .size((860, 22))
            .build(&mut head)
            .unwrap();

        let targets = build_targets();
        let mut checks = Vec::new();
        for (i, t) in targets.iter().enumerate() {
            let needs_admin = t.desc.starts_with("C:\\Windows");
            let mut c = nwg::CheckBox::default();
            nwg::CheckBox::builder()
                .text(&format!(
                    "{}{}  —  {}",
                    t.name,
                    if needs_admin { " *" } else { "" },
                    t.desc
                ))
                .parent(&window)
                .position((24, 52 + i as i32 * 38))
                .size((520, 26))
                .check_state(nwg::CheckBoxState::Checked)
                .build(&mut c)
                .unwrap();
            checks.push(c);
        }

        let mut lbl_total = nwg::Label::default();
        nwg::Label::builder()
            .text("可清理：—")
            .parent(&window)
            .position((560, 60))
            .size((320, 40))
            .build(&mut lbl_total)
            .unwrap();

        let mut btn_scan = nwg::Button::default();
        nwg::Button::builder()
            .text("扫描")
            .parent(&window)
            .position((560, 120))
            .size((150, 38))
            .build(&mut btn_scan)
            .unwrap();
        let mut btn_clean = nwg::Button::default();
        nwg::Button::builder()
            .text("清理选中项")
            .parent(&window)
            .position((722, 120))
            .size((150, 38))
            .build(&mut btn_clean)
            .unwrap();
        let mut btn_all = nwg::Button::default();
        nwg::Button::builder()
            .text("全选 / 全不选")
            .parent(&window)
            .position((560, 170))
            .size((150, 32))
            .build(&mut btn_all)
            .unwrap();

        let mut lbl_status = nwg::Label::default();
        nwg::Label::builder()
            .text("提示：清理会永久删除这些位置的缓存文件，正在使用的文件会自动跳过。")
            .parent(&window)
            .position((20, 500))
            .size((860, 90))
            .build(&mut lbl_status)
            .unwrap();

        let mut timer = nwg::AnimationTimer::default();
        let _ = nwg::AnimationTimer::builder()
            .parent(&window)
            .interval(std::time::Duration::from_millis(200))
            .active(true)
            .build(&mut timer);

        CleanApp {
            window,
            checks,
            lbl_total,
            lbl_status,
            btn_scan,
            btn_clean,
            btn_all,
            timer,
            pal,
            f_big: theme::make_font(20, true),
            targets,
            sizes: RefCell::new(vec![(0, 0); 8]),
            rx: RefCell::new(None),
        }
    }

    fn start_scan(&self) {
        let (tx, rx): (Sender<Msg>, Receiver<Msg>) = channel();
        *self.rx.borrow_mut() = Some(rx);
        self.lbl_status.set_text("正在扫描…");
        let targets: Vec<(usize, Option<PathBuf>, bool)> = self
            .targets
            .iter()
            .enumerate()
            .map(|(i, t)| (i, t.path.clone(), t.recycle))
            .collect();
        std::thread::spawn(move || {
            for (i, path, recycle) in targets {
                if recycle {
                    let bytes = sys::recycle_bin_bytes();
                    let _ = tx.send(Msg::Size(i, bytes, 0));
                    continue;
                }
                if let Some(p) = path {
                    if p.exists() {
                        let mut files = 0usize;
                        let bytes = dir_size(&p, 0, &mut files);
                        let _ = tx.send(Msg::Size(i, bytes, files));
                    } else {
                        let _ = tx.send(Msg::Size(i, 0, 0));
                    }
                }
            }
            let _ = tx.send(Msg::Done);
        });
    }

    fn pump(&self) {
        let mut done = false;
        if let Some(rx) = self.rx.borrow().as_ref() {
            loop {
                match rx.try_recv() {
                    Ok(Msg::Size(i, bytes, files)) => {
                        let mut s = self.sizes.borrow_mut();
                        if i < s.len() {
                            s[i] = (bytes, files);
                        }
                        drop(s);
                        self.update_check_labels();
                    }
                    Ok(Msg::Done) => {
                        done = true;
                        break;
                    }
                    Err(_) => break,
                }
            }
        }
        if done {
            *self.rx.borrow_mut() = None;
            let total: u64 = self.sizes.borrow().iter().map(|s| s.0).sum();
            self.lbl_total.set_text(&format!("可清理：{}", util::fmt_size(total)));
            self.lbl_status.set_text("扫描完成，勾选项目后点击“清理选中项”。");
        }
    }

    fn update_check_labels(&self) {
        let sizes = self.sizes.borrow();
        let mut total = 0u64;
        for (i, c) in self.checks.iter().enumerate() {
            let (bytes, files) = sizes.get(i).copied().unwrap_or((0, 0));
            total += bytes;
            let t = &self.targets[i];
            let needs_admin = t.desc.starts_with("C:\\Windows");
            let suffix = if files > 0 {
                format!("{} ({} 个文件)", util::fmt_size(bytes), files)
            } else {
                util::fmt_size(bytes)
            };
            c.set_text(&format!(
                "{}  —  {}{}   [{}]",
                t.name,
                if needs_admin { "* " } else { "" },
                t.desc,
                suffix
            ));
        }
        drop(sizes);
        self.lbl_total.set_text(&format!("可清理：{}", util::fmt_size(total)));
    }

    fn clean(&self) {
        let selected: Vec<usize> = self
            .checks
            .iter()
            .enumerate()
            .filter(|(_, c)| c.check_state() == nwg::CheckBoxState::Checked)
            .map(|(i, _)| i)
            .collect();
        if selected.is_empty() {
            self.lbl_status.set_text("未选中任何项目。");
            return;
        }
        let estimate: u64 = selected
            .iter()
            .map(|i| self.sizes.borrow().get(*i).map(|s| s.0).unwrap_or(0))
            .sum();
        if !util::confirm(
            "确认清理",
            &format!(
                "将清理 {} 个项目，预计释放 {}。\n正在使用的文件会被跳过，是否继续？",
                selected.len(),
                util::fmt_size(estimate)
            ),
        ) {
            return;
        }

        let mut freed = 0u64;
        let mut deleted = 0usize;
        let mut failed = 0usize;
        for i in selected {
            if self.targets[i].recycle {
                if sys::empty_recycle_bin() {
                    freed += self.sizes.borrow()[i].0;
                } else {
                    failed += 1;
                }
                continue;
            }
            if let Some(p) = self.targets[i].path.clone() {
                let mut stats = (0u64, 0usize);
                remove_contents(&p, 0, &mut stats);
                freed += stats.0;
                deleted += stats.1;
                if stats.1 == 0 && p.exists() {
                    failed += 1;
                }
            }
        }
        let admin_hint = if util::is_elevated() {
            ""
        } else {
            "\n带 * 的项目需要管理员权限，若为 0 字节请以管理员身份重试。"
        };
        self.lbl_status.set_text(&format!(
            "清理完成：释放 {}，删除 {} 个文件，{} 项跳过/失败。{}",
            util::fmt_size(freed),
            util::fmt_count(deleted),
            failed,
            admin_hint
        ));
        self.start_scan();
    }
}

pub fn run(_arg: Option<&str>) {
    if nwg::init().is_err() {
        return;
    }
    let app = Rc::new(CleanApp::build());

    let win_handle = app.window.handle.clone();
    let handler = {
        let app = app.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, _data, handle| match evt {
            nwg::Event::OnWindowClose => nwg::stop_thread_dispatch(),
            nwg::Event::OnButtonClick => {
                if handle == app.btn_scan.handle {
                    app.start_scan();
                } else if handle == app.btn_clean.handle {
                    app.clean();
                } else if handle == app.btn_all.handle {
                    let all_checked = app
                        .checks
                        .iter()
                        .all(|c| c.check_state() == nwg::CheckBoxState::Checked);
                    for c in &app.checks {
                        c.set_check_state(if all_checked {
                            nwg::CheckBoxState::Unchecked
                        } else {
                            nwg::CheckBoxState::Checked
                        });
                    }
                }
            }
            nwg::Event::OnTimerTick => {
                if handle == app.timer.handle {
                    app.pump();
                }
            }
            _ => {}
        })
    };

    app.window.set_visible(true);
    app.start_scan();
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
}