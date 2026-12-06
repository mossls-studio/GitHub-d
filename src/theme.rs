//! Primer 设计语言 → egui 样式。
//!
//! 令牌值取自 @primer/primitives 的 functional color（明暗两套），不是凭感觉调的颜色。
//! 用法：`Theme::dark().apply(&ctx)` / `Theme::light().apply(&ctx)`。

use eframe::egui::{
    self, Color32, CornerRadius, FontFamily, FontId, Margin, Stroke, TextStyle, Vec2, Visuals,
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Dark,
    Light,
}

/// 完整的 Primer 令牌表：即使当前界面还没用到某个令牌也留着，
/// 免得下次要加状态色时又去翻 primitives。
#[allow(dead_code)]
#[derive(Clone)]
pub struct Theme {
    pub mode: Mode,

    // 背景
    pub bg_default: Color32,
    pub bg_muted: Color32,
    pub bg_inset: Color32,
    pub bg_emphasis: Color32,
    pub bg_overlay: Color32,
    pub bg_neutral_muted: Color32,

    // 前景
    pub fg_default: Color32,
    pub fg_muted: Color32,
    pub fg_subtle: Color32,
    pub fg_on_emphasis: Color32,

    // 边框
    pub border_default: Color32,
    pub border_muted: Color32,
    pub border_emphasis: Color32,

    // 强调色
    pub accent_fg: Color32,
    pub accent_emphasis: Color32,
    pub accent_muted: Color32,
    pub focus: Color32,

    // 语义色（issue / PR 状态）
    pub open: Color32,
    pub closed: Color32,
    pub done: Color32,
    pub draft: Color32,
    pub attention: Color32,
    pub danger: Color32,
    pub success: Color32,

    pub open_muted: Color32,
    pub closed_muted: Color32,
    pub done_muted: Color32,
    pub attention_muted: Color32,
    pub danger_muted: Color32,
    pub success_muted: Color32,

    // 按钮（default / primary）
    pub btn_bg: Color32,
    pub btn_bg_hover: Color32,
    pub btn_bg_active: Color32,
    pub btn_border: Color32,
    pub btn_fg: Color32,
    pub btn_primary_bg: Color32,
    pub btn_primary_bg_hover: Color32,
    pub btn_primary_bg_active: Color32,
    pub btn_primary_fg: Color32,

    // diff
    pub diff_add_bg: Color32,
    pub diff_add_fg: Color32,
    pub diff_del_bg: Color32,
    pub diff_del_fg: Color32,
}

/// 解析 `#rrggbb` / `#rrggbbaa`
pub fn hex(s: &str) -> Color32 {
    let s = s.trim_start_matches('#');
    let b = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0);
    match s.len() {
        6 => Color32::from_rgb(b(0), b(2), b(4)),
        8 => Color32::from_rgba_unmultiplied(b(0), b(2), b(4), b(6)),
        _ => Color32::MAGENTA,
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgba_unmultiplied(
        f(a.r(), b.r()),
        f(a.g(), b.g()),
        f(a.b(), b.b()),
        f(a.a(), b.a()),
    )
}

fn luminance(c: Color32) -> f32 {
    0.2126 * c.r() as f32 + 0.7152 * c.g() as f32 + 0.0722 * c.b() as f32
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            mode: Mode::Dark,
            bg_default: hex("#0d1117"),
            bg_muted: hex("#151b23"),
            bg_inset: hex("#010409"),
            bg_emphasis: hex("#3d444d"),
            bg_overlay: hex("#151b23"),
            bg_neutral_muted: hex("#656c7633"),

            fg_default: hex("#f0f6fc"),
            fg_muted: hex("#9198a1"),
            fg_subtle: hex("#6e7681"),
            fg_on_emphasis: hex("#ffffff"),

            border_default: hex("#3d444d"),
            border_muted: hex("#3d444db3"),
            border_emphasis: hex("#656c76"),

            accent_fg: hex("#4493f8"),
            accent_emphasis: hex("#1f6feb"),
            accent_muted: hex("#388bfd1a"),
            focus: hex("#1f6feb"),

            open: hex("#3fb950"),
            closed: hex("#f85149"),
            done: hex("#ab7df8"),
            draft: hex("#9198a1"),
            attention: hex("#d29922"),
            danger: hex("#f85149"),
            success: hex("#3fb950"),

            open_muted: hex("#2ea04326"),
            closed_muted: hex("#f851491a"),
            done_muted: hex("#ab7df826"),
            attention_muted: hex("#bb800926"),
            danger_muted: hex("#f851491a"),
            success_muted: hex("#2ea04326"),

            btn_bg: hex("#21262d"),
            btn_bg_hover: hex("#3b434d"),
            btn_bg_active: hex("#161b22"),
            btn_border: hex("#3d444d"),
            btn_fg: hex("#c9d1d9"),
            btn_primary_bg: hex("#238636"),
            btn_primary_bg_hover: hex("#2ea043"),
            btn_primary_bg_active: hex("#1f7a2e"),
            btn_primary_fg: hex("#ffffff"),

            diff_add_bg: hex("#12261e"),
            diff_add_fg: hex("#3fb950"),
            diff_del_bg: hex("#25171c"),
            diff_del_fg: hex("#f85149"),
        }
    }

    pub fn light() -> Self {
        Self {
            mode: Mode::Light,
            bg_default: hex("#ffffff"),
            bg_muted: hex("#f6f8fa"),
            bg_inset: hex("#f6f8fa"),
            bg_emphasis: hex("#25292e"),
            bg_overlay: hex("#ffffff"),
            bg_neutral_muted: hex("#818b981f"),

            fg_default: hex("#1f2328"),
            fg_muted: hex("#59636e"),
            fg_subtle: hex("#818b98"),
            fg_on_emphasis: hex("#ffffff"),

            border_default: hex("#d1d9e0"),
            border_muted: hex("#d1d9e0b3"),
            border_emphasis: hex("#818b98"),

            accent_fg: hex("#0969da"),
            accent_emphasis: hex("#0969da"),
            accent_muted: hex("#ddf4ff"),
            focus: hex("#0969da"),

            open: hex("#1a7f37"),
            closed: hex("#d1242f"),
            done: hex("#8250df"),
            draft: hex("#59636e"),
            attention: hex("#9a6700"),
            danger: hex("#d1242f"),
            success: hex("#1a7f37"),

            open_muted: hex("#dafbe1"),
            closed_muted: hex("#ffebe9"),
            done_muted: hex("#fbefff"),
            attention_muted: hex("#fff8c5"),
            danger_muted: hex("#ffebe9"),
            success_muted: hex("#dafbe1"),

            btn_bg: hex("#f6f8fa"),
            btn_bg_hover: hex("#e8ecf0"),
            btn_bg_active: hex("#e6eaef"),
            btn_border: hex("#d1d9e0"),
            btn_fg: hex("#25292e"),
            btn_primary_bg: hex("#1f883d"),
            btn_primary_bg_hover: hex("#1c8139"),
            btn_primary_bg_active: hex("#197935"),
            btn_primary_fg: hex("#ffffff"),

            diff_add_bg: hex("#dafbe1"),
            diff_add_fg: hex("#1a7f37"),
            diff_del_bg: hex("#ffebe9"),
            diff_del_fg: hex("#d1242f"),
        }
    }

    /// GitHub 标签胶囊：返回（背景、边框、文字）
    pub fn label_colors(&self, color: &str) -> (Color32, Color32, Color32) {
        let base = hex(color);
        let lum = luminance(base);
        match self.mode {
            Mode::Dark => {
                let text = if lum > 170.0 {
                    mix(base, Color32::BLACK, 0.25)
                } else {
                    mix(base, Color32::WHITE, 0.55)
                };
                let bg = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 0x2e);
                let border = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 0x66);
                (bg, border, text)
            }
            Mode::Light => {
                let text = if lum < 90.0 {
                    mix(base, Color32::WHITE, 0.35)
                } else {
                    mix(base, Color32::BLACK, 0.45)
                };
                let bg = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 0x26);
                let border = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 0x66);
                (bg, border, text)
            }
        }
    }

    /// 把令牌灌进 egui 的 Style（明暗两套 Theme 都写，避免 egui 内部主题切换时回退）
    pub fn apply(&self, ctx: &egui::Context) {
        let mut v = match self.mode {
            Mode::Dark => Visuals::dark(),
            Mode::Light => Visuals::light(),
        };

        v.panel_fill = self.bg_default;
        v.window_fill = self.bg_overlay;
        v.extreme_bg_color = self.bg_inset;
        v.faint_bg_color = self.bg_muted;
        v.override_text_color = Some(self.fg_default);
        v.hyperlink_color = self.accent_fg;
        v.warn_fg_color = self.attention;
        v.error_fg_color = self.danger;
        v.window_stroke = Stroke::new(1.0, self.border_default);
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(12);
        v.selection.bg_fill = self.accent_muted;
        v.selection.stroke = Stroke::new(1.0, self.accent_fg);
        v.text_edit_bg_color = Some(self.bg_inset);
        v.button_frame = true;

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = self.bg_default;
        w.noninteractive.weak_bg_fill = self.bg_default;
        w.noninteractive.bg_stroke = Stroke::new(1.0, self.border_default);
        w.noninteractive.fg_stroke = Stroke::new(1.0, self.fg_default);
        w.noninteractive.corner_radius = CornerRadius::same(6);

        w.inactive.bg_fill = self.btn_bg;
        w.inactive.weak_bg_fill = self.btn_bg;
        w.inactive.bg_stroke = Stroke::new(1.0, self.btn_border);
        w.inactive.fg_stroke = Stroke::new(1.0, self.btn_fg);
        w.inactive.corner_radius = CornerRadius::same(6);

        w.hovered.bg_fill = self.btn_bg_hover;
        w.hovered.weak_bg_fill = self.btn_bg_hover;
        w.hovered.bg_stroke = Stroke::new(1.0, self.border_emphasis);
        w.hovered.fg_stroke = Stroke::new(1.0, self.fg_default);
        w.hovered.corner_radius = CornerRadius::same(6);

        w.active.bg_fill = self.btn_bg_active;
        w.active.weak_bg_fill = self.btn_bg_active;
        w.active.bg_stroke = Stroke::new(1.0, self.border_emphasis);
        w.active.fg_stroke = Stroke::new(1.0, self.fg_default);
        w.active.corner_radius = CornerRadius::same(6);

        w.open = w.inactive.clone();

        let text_styles: BTreeMap<TextStyle, FontId> = [
            (TextStyle::Heading, bold(20.0)),
            (TextStyle::Body, prop(14.0)),
            (TextStyle::Button, prop(14.0)),
            (TextStyle::Small, prop(12.0)),
            (TextStyle::Monospace, mono(13.0)),
        ]
        .into_iter()
        .collect();

        ctx.all_styles_mut(move |style| {
            style.visuals = v.clone();
            style.text_styles = text_styles.clone();
            style.spacing.item_spacing = Vec2::new(8.0, 6.0);
            style.spacing.button_padding = Vec2::new(12.0, 5.0);
            style.spacing.interact_size = Vec2::new(24.0, 24.0);
            style.spacing.window_margin = Margin::same(0);
            style.spacing.menu_margin = Margin::same(8);
            style.spacing.indent = 16.0;
            style.spacing.scroll = egui::style::ScrollStyle::solid();
        });
    }
}

pub fn prop(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
