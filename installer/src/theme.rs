//! GitHub Primer 主题令牌（明暗双套）与 Windows DWM 防闪白同步。

use eframe::egui::{self, Color32, FontFamily, FontId, Stroke, Visuals};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

#[derive(Clone)]
pub struct Theme {
    pub mode: Mode,
    pub bg_default: Color32,
    pub bg_muted: Color32,
    pub bg_inset: Color32,
    pub bg_overlay: Color32,
    pub fg_default: Color32,
    pub fg_muted: Color32,
    pub border_default: Color32,
    pub border_muted: Color32,
    pub accent_fg: Color32,
    pub accent_emphasis: Color32,
    pub accent_muted: Color32,
    pub success: Color32,
    pub success_muted: Color32,
    pub danger: Color32,
    pub btn_bg: Color32,
    pub btn_bg_hover: Color32,
    pub btn_border: Color32,
    pub btn_fg: Color32,
    pub btn_primary_bg: Color32,
    pub btn_primary_bg_hover: Color32,
    pub btn_primary_fg: Color32,
}

pub fn hex(s: &str) -> Color32 {
    let s = s.trim_start_matches('#');
    let v = u32::from_str_radix(s, 16).unwrap_or(0);
    if s.len() == 8 {
        Color32::from_rgba_unmultiplied(
            ((v >> 24) & 0xff) as u8,
            ((v >> 16) & 0xff) as u8,
            ((v >> 8) & 0xff) as u8,
            (v & 0xff) as u8,
        )
    } else {
        Color32::from_rgb(
            ((v >> 16) & 0xff) as u8,
            ((v >> 8) & 0xff) as u8,
            (v & 0xff) as u8,
        )
    }
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            mode: Mode::Dark,
            bg_default: hex("#0d1117"),
            bg_muted: hex("#161b22"),
            bg_inset: hex("#010409"),
            bg_overlay: hex("#161b22"),
            fg_default: hex("#e6edf3"),
            fg_muted: hex("#8b949e"),
            border_default: hex("#30363d"),
            border_muted: hex("#21262d"),
            accent_fg: hex("#58a6ff"),
            accent_emphasis: hex("#1f6feb"),
            accent_muted: hex("#388bfd24"),
            success: hex("#3fb950"),
            success_muted: hex("#2ea04326"),
            danger: hex("#f85149"),
            btn_bg: hex("#21262d"),
            btn_bg_hover: hex("#363d47"),
            btn_border: hex("#30363d"),
            btn_fg: hex("#c9d1d9"),
            btn_primary_bg: hex("#238636"),
            btn_primary_bg_hover: hex("#2ea043"),
            btn_primary_fg: hex("#ffffff"),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: Mode::Light,
            bg_default: hex("#ffffff"),
            bg_muted: hex("#f6f8fa"),
            bg_inset: hex("#f6f8fa"),
            bg_overlay: hex("#ffffff"),
            fg_default: hex("#1f2328"),
            fg_muted: hex("#656d76"),
            border_default: hex("#d0d7de"),
            border_muted: hex("#d8dee4"),
            accent_fg: hex("#0969da"),
            accent_emphasis: hex("#0969da"),
            accent_muted: hex("#ddf4ff"),
            success: hex("#1a7f37"),
            success_muted: hex("#dafbe1"),
            danger: hex("#cf222e"),
            btn_bg: hex("#f6f8fa"),
            btn_bg_hover: hex("#e4e9ef"),
            btn_border: hex("#d0d7de"),
            btn_fg: hex("#24292f"),
            btn_primary_bg: hex("#1f883d"),
            btn_primary_bg_hover: hex("#1a7f37"),
            btn_primary_fg: hex("#ffffff"),
        }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut vis = if self.mode == Mode::Dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        vis.panel_fill = self.bg_default;
        vis.window_fill = self.bg_overlay;
        vis.extreme_bg_color = self.bg_inset;
        vis.faint_bg_color = self.bg_muted;
        vis.override_text_color = Some(self.fg_default);
        vis.selection.bg_fill = self.accent_muted;
        vis.selection.stroke = Stroke::new(1.0, self.accent_emphasis);
        vis.widgets.noninteractive.bg_fill = self.bg_default;
        vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border_default);
        vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.fg_default);
        vis.widgets.inactive.bg_fill = self.btn_bg;
        vis.widgets.inactive.bg_stroke = Stroke::new(1.0, self.btn_border);
        vis.widgets.inactive.fg_stroke = Stroke::new(1.0, self.fg_default);
        vis.widgets.hovered.bg_fill = self.btn_bg_hover;
        vis.widgets.hovered.bg_stroke = Stroke::new(1.0, self.accent_emphasis);
        vis.widgets.hovered.fg_stroke = Stroke::new(1.0, self.fg_default);
        ctx.set_visuals(vis);
    }
}

pub fn prop(sz: f32) -> FontId {
    FontId::new(sz, FontFamily::Proportional)
}

pub fn bold(sz: f32) -> FontId {
    FontId::new(sz, FontFamily::Name("bold".into()))
}

pub fn mono(sz: f32) -> FontId {
    FontId::new(sz, FontFamily::Monospace)
}

#[cfg(windows)]
pub struct WinSurface {
    hwnd: isize,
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
        Self { hwnd }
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

    pub fn apply_theme(&self, dark: bool) {
        if self.hwnd == 0 {
            return;
        }
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        let dark_val: i32 = if dark { 1 } else { 0 };
        unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_val as *const i32).cast(),
                std::mem::size_of::<i32>() as u32,
            );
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

#[cfg(not(windows))]
pub struct WinSurface;

#[cfg(not(windows))]
impl WinSurface {
    pub fn from_cc(_cc: &eframe::CreationContext<'_>) -> Self {
        Self
    }
    pub fn set_cloak(&self, _cloak: bool) {}
    pub fn apply_theme(&self, _dark: bool) {}
}
