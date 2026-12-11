//! 看图：解码 + 自绘，支持缩放、旋转、上下张与幻灯片。
#![allow(dead_code)]

use crate::theme::{self, ALIGN_CENTER, ALIGN_VCENTER};
use crate::util::{self, Config};
use native_windows_gui as nwg;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use winapi::shared::windef::{HDC, HWND, RECT};
use winapi::um::winuser::GetClientRect;

const EXTS: [&str; 8] = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif", "tiff"];

pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>, // BGRA
}

pub struct Photos {
    window: nwg::Window,
    canvas: nwg::ExternCanvas,
    btn_open: nwg::Button,
    btn_prev: nwg::Button,
    btn_next: nwg::Button,
    btn_zin: nwg::Button,
    btn_zout: nwg::Button,
    btn_fit: nwg::Button,
    btn_rot: nwg::Button,
    btn_slide: nwg::Button,
    lbl_status: nwg::Label,
    timer: nwg::AnimationTimer,
    pal: theme::Palette,
    f_small: theme::Font,
    f_big: theme::Font,
    img: RefCell<Option<Image>>,
    cur: RefCell<Option<PathBuf>>,
    list: RefCell<Vec<PathBuf>>,
    idx: RefCell<usize>,
    zoom: RefCell<f32>,
    fit: RefCell<bool>,
    slide: RefCell<bool>,
    err: RefCell<Option<String>>,
}

fn is_image(p: &Path) -> bool {
    p.extension()
        .map(|e| EXTS.contains(&e.to_string_lossy().to_lowercase().as_str()))
        .unwrap_or(false)
}

fn load(path: &Path) -> Result<Image, String> {
    let dynimg = image::open(path).map_err(|e| format!("无法打开图像：{}", e))?;
    let rgba = dynimg.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut px = Vec::with_capacity((w * h * 4) as usize);
    for c in rgba.pixels() {
        px.push(c[2]);
        px.push(c[1]);
        px.push(c[0]);
        px.push(c[3]);
    }
    Ok(Image { w, h, px })
}

fn rotate90(img: &Image) -> Image {
    let (w, h) = (img.w, img.h);
    let mut px = vec![0u8; img.px.len()];
    for y in 0..h {
        for x in 0..w {
            let src = ((y * w + x) * 4) as usize;
            let nx = h - 1 - y;
            let ny = x;
            let dst = ((ny * h + nx) * 4) as usize;
            px[dst..dst + 4].copy_from_slice(&img.px[src..src + 4]);
        }
    }
    Image { w: h, h: w, px }
}

impl Photos {
    pub fn build(start: Option<&str>) -> Photos {
        let cfg = Config::load();
        let pal = theme::palette(&cfg);
        let _ = start;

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
            .size((1100, 780))
            .position((240, 90))
            .title("NovaShell 看图")
            .flags(nwg::WindowFlags::MAIN_WINDOW | nwg::WindowFlags::RESIZABLE)
            .build(&mut window)
            .unwrap();

        macro_rules! btn {
            ($name:ident, $text:expr, $x:expr, $w:expr) => {{
                let mut b = nwg::Button::default();
                nwg::Button::builder()
                    .text($text)
                    .parent(&window)
                    .position(($x, 12))
                    .size(($w, 30))
                    .build(&mut b)
                    .unwrap();
                b
            }};
        }

        let btn_open = btn!(btn_open, "打开图片", 12, 96);
        let btn_prev = btn!(btn_prev, "◀ 上一张", 116, 96);
        let btn_next = btn!(btn_next, "下一张 ▶", 220, 96);
        let btn_zout = btn!(btn_zout, "缩小 -", 336, 76);
        let btn_zin = btn!(btn_zin, "放大 +", 420, 76);
        let btn_fit = btn!(btn_fit, "适应窗口", 504, 92);
        let btn_rot = btn!(btn_rot, "旋转 90°", 604, 92);
        let btn_slide = btn!(btn_slide, "幻灯片", 704, 86);

        let mut canvas = nwg::ExternCanvas::default();
        nwg::ExternCanvas::builder()
            .parent(Some(&window))
            .position((12, 52))
            .size((1060, 660))
            .build(&mut canvas)
            .unwrap();

        let mut lbl_status = nwg::Label::default();
        nwg::Label::builder()
            .text("没有打开图片。支持 PNG / JPEG / BMP / GIF / WebP / TIFF，← → 切换，+ - 缩放。")
            .parent(&window)
            .position((12, 722))
            .size((1060, 26))
            .build(&mut lbl_status)
            .unwrap();

        let mut timer = nwg::AnimationTimer::default();
        let _ = nwg::AnimationTimer::builder()
            .parent(&window)
            .interval(std::time::Duration::from_millis(3000))
            .active(false)
            .build(&mut timer);

        Photos {
            window,
            canvas,
            btn_open,
            btn_prev,
            btn_next,
            btn_zin,
            btn_zout,
            btn_fit,
            btn_rot,
            btn_slide,
            lbl_status,
            timer,
            pal,
            f_small: theme::make_font(12, false),
            f_big: theme::make_font(18, true),
            img: RefCell::new(None),
            cur: RefCell::new(None),
            list: RefCell::new(Vec::new()),
            idx: RefCell::new(0),
            zoom: RefCell::new(1.0),
            fit: RefCell::new(true),
            slide: RefCell::new(false),
            err: RefCell::new(None),
        }
    }

    fn redraw(&self) {
        if let Some(h) = self.canvas.handle.hwnd() {
            unsafe {
                winapi::um::winuser::InvalidateRect(h as HWND, std::ptr::null(), 0);
            }
        }
    }

    fn open_dialog(&self) {
        let mut dlg = nwg::FileDialog::default();
        if nwg::FileDialog::builder()
            .title("打开图片")
            .action(nwg::FileDialogAction::Open)
            .filters("图片 (*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.tif;*.tiff)|*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.tif;*.tiff|所有文件 (*.*)|*.*")
            .build(&mut dlg)
            .is_err()
        {
            return;
        }
        if dlg.run(Some(&self.window)) {
            if let Ok(p) = dlg.get_selected_item() {
                self.open_path(PathBuf::from(p));
            }
        }
    }

    fn open_path(&self, path: PathBuf) {
        let dir = path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let mut list: Vec<PathBuf> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() && is_image(&p) {
                    list.push(p);
                }
            }
        }
        list.sort_by_key(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        });
        let idx = list.iter().position(|p| *p == path).unwrap_or(0);
        *self.list.borrow_mut() = list;
        *self.idx.borrow_mut() = idx;
        self.show(&path);
    }

    fn show(&self, path: &Path) {
        match load(path) {
            Ok(img) => {
                *self.img.borrow_mut() = Some(img);
                *self.cur.borrow_mut() = Some(path.to_path_buf());
                *self.zoom.borrow_mut() = 1.0;
                *self.fit.borrow_mut() = true;
                *self.err.borrow_mut() = None;
                self.update_status();
                self.redraw();
            }
            Err(e) => {
                *self.err.borrow_mut() = Some(e.clone());
                self.lbl_status.set_text(&e);
                self.redraw();
            }
        }
    }

    fn update_status(&self) {
        let img = self.img.borrow();
        let cur = self.cur.borrow();
        let list = self.list.borrow();
        let idx = *self.idx.borrow();
        if let (Some(im), Some(p)) = (img.as_ref(), cur.as_ref()) {
            self.lbl_status.set_text(&format!(
                "{}   ·   {} × {} 像素   ·   缩放 {:.0}%   ·   第 {}/{} 张",
                p.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                im.w,
                im.h,
                *self.zoom.borrow() * 100.0,
                idx + 1,
                list.len().max(1)
            ));
        }
    }

    fn step(&self, delta: i32) {
        let list = self.list.borrow();
        if list.is_empty() {
            return;
        }
        let len = list.len() as i32;
        let mut i = *self.idx.borrow() as i32 + delta;
        if i < 0 {
            i = len - 1;
        }
        if i >= len {
            i = 0;
        }
        let p = list[i as usize].clone();
        drop(list);
        *self.idx.borrow_mut() = i as usize;
        self.show(&p);
    }

    fn set_zoom(&self, z: f32) {
        let z = z.clamp(0.05, 12.0);
        *self.zoom.borrow_mut() = z;
        *self.fit.borrow_mut() = false;
        self.update_status();
        self.redraw();
    }

    fn rotate(&self) {
        let rotated = {
            let img = self.img.borrow();
            img.as_ref().map(rotate90)
        };
        if let Some(r) = rotated {
            *self.img.borrow_mut() = Some(r);
            *self.fit.borrow_mut() = true;
            self.update_status();
            self.redraw();
        }
    }

    fn paint(&self, hdc: HDC) {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        if let Some(h) = self.canvas.handle.hwnd() {
            unsafe {
                GetClientRect(h as HWND, &mut rc);
            }
        }
        let w = rc.right;
        let h = rc.bottom;
        theme::fill(hdc, 0, 0, w, h, self.pal.bg);

        if let Some(e) = self.err.borrow().as_ref() {
            theme::text(
                hdc,
                e,
                0,
                h / 2 - 14,
                w,
                28,
                self.pal.danger,
                &self.f_big,
                ALIGN_CENTER | ALIGN_VCENTER,
            );
            return;
        }
        let img = self.img.borrow();
        let im = match img.as_ref() {
            Some(i) => i,
            None => {
                theme::text(
                    hdc,
                    "打开一张图片开始浏览",
                    0,
                    h / 2 - 14,
                    w,
                    28,
                    self.pal.muted,
                    &self.f_big,
                    ALIGN_CENTER | ALIGN_VCENTER,
                );
                return;
            }
        };

        let mut scale = *self.zoom.borrow();
        if *self.fit.borrow() {
            let sw = w as f32 / im.w as f32;
            let sh = h as f32 / im.h as f32;
            scale = sw.min(sh).min(1.0);
            *self.zoom.borrow_mut() = scale;
        }
        let dw = (im.w as f32 * scale).max(1.0) as i32;
        let dh = (im.h as f32 * scale).max(1.0) as i32;
        let dx = (w - dw) / 2;
        let dy = (h - dh) / 2;

        // 棋盘格底，方便看透明区域
        let cell = 16;
        let c1 = self.pal.bg2;
        let c2 = self.pal.bg3;
        let mut yy = dy.max(0);
        let mut row = 0;
        while yy < (dy + dh).min(h) {
            let mut xx = dx.max(0);
            let mut col = 0;
            while xx < (dx + dw).min(w) {
                let c = if (row + col) % 2 == 0 { c1 } else { c2 };
                theme::fill(
                    hdc,
                    xx,
                    yy,
                    cell.min((dx + dw).min(w) - xx),
                    cell.min((dy + dh).min(h) - yy),
                    c,
                );
                xx += cell;
                col += 1;
            }
            yy += cell;
            row += 1;
        }

        theme::draw_rgba(hdc, &im.px, im.w, im.h, dx, dy, dw, dh);
    }
}

pub fn run(start: Option<&str>) {
    if nwg::init().is_err() {
        return;
    }
    let app = Rc::new(Photos::build(start));

    let win_handle = app.window.handle.clone();
    let handler = {
        let app = app.clone();
        nwg::full_bind_event_handler(&win_handle, move |evt, evt_data, handle| match evt {
            nwg::Event::OnWindowClose => nwg::stop_thread_dispatch(),
            nwg::Event::OnButtonClick => {
                if handle == app.btn_open.handle {
                    app.open_dialog();
                } else if handle == app.btn_prev.handle {
                    app.step(-1);
                } else if handle == app.btn_next.handle {
                    app.step(1);
                } else if handle == app.btn_zin.handle {
                    let z = *app.zoom.borrow() * 1.25;
                    app.set_zoom(z);
                } else if handle == app.btn_zout.handle {
                    let z = *app.zoom.borrow() / 1.25;
                    app.set_zoom(z);
                } else if handle == app.btn_fit.handle {
                    *app.fit.borrow_mut() = true;
                    app.update_status();
                    app.redraw();
                } else if handle == app.btn_rot.handle {
                    app.rotate();
                } else if handle == app.btn_slide.handle {
                    let now = !*app.slide.borrow();
                    *app.slide.borrow_mut() = now;
                    if now { app.timer.start() } else { app.timer.stop() }
                    app.btn_slide
                        .set_text(if now { "停止幻灯片" } else { "幻灯片" });
                }
            }
            nwg::Event::OnTimerTick => {
                if handle == app.timer.handle {
                    app.step(1);
                }
            }
            nwg::Event::OnKeyPress => {
                if let nwg::EventData::OnKey(code) = evt_data {
                    match code {
                        nwg::keys::LEFT => app.step(-1),
                        nwg::keys::RIGHT | nwg::keys::SPACE => app.step(1),
                        nwg::keys::ADD => {
                            let z = *app.zoom.borrow() * 1.25;
                            app.set_zoom(z);
                        }
                        nwg::keys::SUBTRACT => {
                            let z = *app.zoom.borrow() / 1.25;
                            app.set_zoom(z);
                        }
                        0x52 => app.rotate(), // R
                        0x46 => {
                            // F 适应窗口
                            *app.fit.borrow_mut() = true;
                            app.update_status();
                            app.redraw();
                        }
                        _ => {}
                    }
                }
            }
            nwg::Event::OnPaint => {
                if handle == app.canvas.handle {
                    if let nwg::EventData::OnPaint(p) = evt_data {
                        let ps = p.begin_paint();
                        app.paint(ps.hdc);
                        p.end_paint(&ps);
                    }
                }
            }
            nwg::Event::OnResize => {
                if let Some(h) = app.window.handle.hwnd() {
                    let mut rc: RECT = unsafe { std::mem::zeroed() };
                    unsafe {
                        GetClientRect(h as HWND, &mut rc);
                    }
                    let w = rc.right - rc.left;
                    let hh = rc.bottom - rc.top;
                    app.canvas.set_size((w - 24) as u32, (hh - 116) as u32);
                    app.lbl_status.set_position(12, hh - 38);
                    app.lbl_status.set_size((w - 24) as u32, 26);
                    app.redraw();
                }
            }
            _ => {}
        })
    };

    app.window.set_visible(true);
    if let Some(s) = start {
        let p = PathBuf::from(s);
        if p.exists() && is_image(&p) {
            app.open_path(p);
        }
    }
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
}