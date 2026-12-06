//! Windows 原生窗口防闪白与标题栏主题同步。
//!
//! 1. 首帧 swap_buffers 完成前先用 DWMWA_CLOAK 把窗口隐身，避免露白；
//! 2. 把窗口类背景画刷设为当前主题底色，防止缩放或系统重绘时露白；
//! 3. 同步 DWMWA_USE_IMMERSIVE_DARK_MODE，让系统标题栏随主题切换明暗。

use eframe::egui::Color32;

#[cfg(windows)]
pub struct WinSurface {
    hwnd: isize,
    own_brush: isize,
}

#[cfg(windows)]
impl WinSurface {
    pub fn from_cc(cc: &eframe::CreationContext<'_>) -> Self {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let hwnd = cc
            .window_handle()
            .ok()
            .and_then(|h| match h.as_raw() {
                RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
                _ => None,
            })
            .unwrap_or(0);
        Self { hwnd, own_brush: 0 }
    }

    pub fn set_cloak(&self, cloak: bool) {
        if self.hwnd == 0 {
            return;
        }
        const DWMWA_CLOAK: u32 = 13;
        let val: i32 = if cloak { 1 } else { 0 };
        unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_CLOAK,
                (&val as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
        }
    }

    pub fn apply_theme(&mut self, dark: bool, bg: Color32) {
        if self.hwnd == 0 {
            return;
        }
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const GCLP_HBRBACKGROUND: i32 = -10;

        let dark_val: i32 = if dark { 1 } else { 0 };
        let colorref: u32 = ((bg.b() as u32) << 16) | ((bg.g() as u32) << 8) | (bg.r() as u32);

        unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_val as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );

            let brush = CreateSolidBrush(colorref);
            if brush != 0 {
                SetClassLongPtrW(self.hwnd, GCLP_HBRBACKGROUND, brush);
                if self.own_brush != 0 {
                    DeleteObject(self.own_brush);
                }
                self.own_brush = brush;
            }
        }
    }
}

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        dw_attribute: u32,
        pv_attribute: *const core::ffi::c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[cfg(windows)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateSolidBrush(color: u32) -> isize;
    fn DeleteObject(ho: isize) -> i32;
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn SetClassLongPtrW(hwnd: isize, n_index: i32, dw_new_long: isize) -> isize;
}

#[cfg(not(windows))]
pub struct WinSurface;

#[cfg(not(windows))]
impl WinSurface {
    pub fn from_cc(_cc: &eframe::CreationContext<'_>) -> Self {
        Self
    }
    pub fn set_cloak(&self, _cloak: bool) {}
    pub fn apply_theme(&mut self, _dark: bool, _bg: Color32) {}
}
