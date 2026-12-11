//! 配色与 GDI 绘制助手（自绘界面用）。
#![allow(dead_code)]

use crate::util::Config;
use std::ptr;
use winapi::shared::windef::{HDC, HFONT, HGDIOBJ, RECT};
use winapi::um::wingdi::*;
use winapi::um::winuser::{DrawTextW, FillRect, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_TOP, DT_VCENTER};

#[derive(Clone, Copy)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub fn rgb(r: u8, g: u8, b: u8) -> Rgb {
    Rgb(r, g, b)
}

impl Rgb {
    pub fn colorref(&self) -> u32 {
        (self.0 as u32) | ((self.1 as u32) << 8) | ((self.2 as u32) << 16)
    }
    pub fn mix(&self, other: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        Rgb(
            (self.0 as f32 * (1.0 - t) + other.0 as f32 * t) as u8,
            (self.1 as f32 * (1.0 - t) + other.1 as f32 * t) as u8,
            (self.2 as f32 * (1.0 - t) + other.2 as f32 * t) as u8,
        )
    }
}

pub struct Palette {
    pub bg: Rgb,
    pub bg2: Rgb,
    pub bg3: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub accent2: Rgb,
    pub border: Rgb,
    pub danger: Rgb,
    pub ok: Rgb,
    pub warn: Rgb,
}

pub fn palette(cfg: &Config) -> Palette {
    let dark = cfg.theme != "light";
    let accent = match cfg.accent.as_str() {
        "cyan" => rgb(34, 211, 238),
        "green" => rgb(74, 222, 128),
        "amber" => rgb(251, 191, 36),
        _ => rgb(124, 92, 255),
    };
    if dark {
        Palette {
            bg: rgb(24, 25, 28),
            bg2: rgb(33, 35, 39),
            bg3: rgb(45, 48, 54),
            text: rgb(236, 238, 243),
            muted: rgb(150, 156, 168),
            accent,
            accent2: rgb(34, 211, 238),
            border: rgb(58, 62, 70),
            danger: rgb(248, 113, 113),
            ok: rgb(74, 222, 128),
            warn: rgb(251, 191, 36),
        }
    } else {
        Palette {
            bg: rgb(248, 249, 251),
            bg2: rgb(255, 255, 255),
            bg3: rgb(238, 240, 244),
            text: rgb(26, 28, 32),
            muted: rgb(107, 114, 128),
            accent,
            accent2: rgb(6, 148, 162),
            border: rgb(214, 218, 226),
            danger: rgb(220, 38, 38),
            ok: rgb(22, 163, 74),
            warn: rgb(217, 119, 6),
        }
    }
}

pub struct Font {
    pub h: HFONT,
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe {
            if !self.h.is_null() {
                DeleteObject(self.h as HGDIOBJ);
            }
        }
    }
}

pub fn make_font(size: i32, bold: bool) -> Font {
    unsafe {
        let h = CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { FW_SEMIBOLD } else { FW_NORMAL },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            DEFAULT_PITCH,
            crate::util::wide("Microsoft YaHei UI").as_ptr(),
        );
        Font { h }
    }
}

// ---------------------------------------------------------------- 绘制基础

pub fn fill(hdc: HDC, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
    unsafe {
        let brush = CreateSolidBrush(c.colorref());
        let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
        FillRect(hdc, &r, brush);
        DeleteObject(brush as HGDIOBJ);
    }
}

pub fn fill_rect(hdc: HDC, r: &RECT, c: Rgb) {
    unsafe {
        let brush = CreateSolidBrush(c.colorref());
        FillRect(hdc, r, brush);
        DeleteObject(brush as HGDIOBJ);
    }
}

pub fn round_rect(hdc: HDC, x: i32, y: i32, w: i32, h: i32, r: i32, c: Rgb) {
    unsafe {
        let brush = CreateSolidBrush(c.colorref());
        let old = SelectObject(hdc, brush as HGDIOBJ);
        let pen = CreatePen(PS_NULL as i32, 0, 0);
        let old_pen = SelectObject(hdc, pen as HGDIOBJ);
        RoundRect(hdc, x, y, x + w, y + h, r, r);
        SelectObject(hdc, old);
        SelectObject(hdc, old_pen);
        DeleteObject(brush as HGDIOBJ);
        DeleteObject(pen as HGDIOBJ);
    }
}

pub fn stroke_round_rect(hdc: HDC, x: i32, y: i32, w: i32, h: i32, r: i32, c: Rgb, thickness: i32) {
    unsafe {
        let pen = CreatePen(PS_SOLID as i32, thickness, c.colorref());
        let old = SelectObject(hdc, pen as HGDIOBJ);
        let brush = GetStockObject(NULL_BRUSH as i32);
        let old_b = SelectObject(hdc, brush);
        RoundRect(hdc, x, y, x + w, y + h, r, r);
        SelectObject(hdc, old);
        SelectObject(hdc, old_b);
        DeleteObject(pen as HGDIOBJ);
    }
}

pub fn hline(hdc: HDC, x1: i32, x2: i32, y: i32, c: Rgb) {
    unsafe {
        let pen = CreatePen(PS_SOLID as i32, 1, c.colorref());
        let old = SelectObject(hdc, pen as HGDIOBJ);
        MoveToEx(hdc, x1, y, ptr::null_mut());
        LineTo(hdc, x2, y);
        SelectObject(hdc, old);
        DeleteObject(pen as HGDIOBJ);
    }
}

pub fn vline(hdc: HDC, x: i32, y1: i32, y2: i32, c: Rgb) {
    unsafe {
        let pen = CreatePen(PS_SOLID as i32, 1, c.colorref());
        let old = SelectObject(hdc, pen as HGDIOBJ);
        MoveToEx(hdc, x, y1, ptr::null_mut());
        LineTo(hdc, x, y2);
        SelectObject(hdc, old);
        DeleteObject(pen as HGDIOBJ);
    }
}

/// 对齐方式
pub const ALIGN_LEFT: u32 = 0;
pub const ALIGN_CENTER: u32 = 1;
pub const ALIGN_RIGHT: u32 = 2;
pub const ALIGN_VCENTER: u32 = 4;

pub fn text(hdc: HDC, s: &str, x: i32, y: i32, w: i32, h: i32, c: Rgb, font: &Font, align: u32) {
    unsafe {
        let mut flags = DT_SINGLELINE | DT_NOPREFIX;
        flags |= match align & 3 {
            ALIGN_CENTER => DT_CENTER,
            ALIGN_RIGHT => DT_RIGHT,
            _ => DT_LEFT,
        };
        flags |= if align & ALIGN_VCENTER != 0 { DT_VCENTER } else { DT_TOP };

        let old_font = SelectObject(hdc, font.h as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, c.colorref());
        let mut wide = crate::util::wide(s);
        let mut r = RECT { left: x, top: y, right: x + w, bottom: y + h };
        DrawTextW(hdc, wide.as_mut_ptr(), -1, &mut r, flags);
        SelectObject(hdc, old_font);
    }
}

pub fn text_width(hdc: HDC, s: &str, font: &Font) -> i32 {
    unsafe {
        let old_font = SelectObject(hdc, font.h as HGDIOBJ);
        let mut size = winapi::shared::windef::SIZE { cx: 0, cy: 0 };
        let mut wide = crate::util::wide(s);
        GetTextExtentPoint32W(hdc, wide.as_ptr(), (wide.len() - 1) as i32, &mut size);
        SelectObject(hdc, old_font);
        size.cx
    }
}

/// 圆角裁剪 + 缩放绘制 32 位 BGRA 位图
pub fn draw_rgba(hdc: HDC, data: &[u8], img_w: u32, img_h: u32, dx: i32, dy: i32, dw: i32, dh: i32) {
    if img_w == 0 || img_h == 0 || data.len() < (img_w * img_h * 4) as usize {
        return;
    }
    unsafe {
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: img_w as i32,
                biHeight: -(img_h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed()],
        };
        SetStretchBltMode(hdc, HALFTONE);
        StretchDIBits(
            hdc,
            dx,
            dy,
            dw,
            dh,
            0,
            0,
            img_w as i32,
            img_h as i32,
            data.as_ptr() as *const _,
            &bi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}