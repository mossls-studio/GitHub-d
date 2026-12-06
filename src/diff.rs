//! PR Unified Diff 解析与虚拟化三色渲染。
//!
//! - 超过 400 行的单文件默认折叠，点击文件头随时展开/收起；
//! - 左侧文件清单支持聚焦只看单个文件或全部文件；
//! - 右侧通过 `ScrollArea::show_rows` 虚拟化绘制，万行 Diff 也只渲染可见区域。

use crate::model::PrFile;
use crate::theme::{bold, mono, prop, Theme};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, Layout, RichText, ScrollArea, Sense,
    Stroke, Ui,
};
use std::collections::HashSet;

const ROW_H: f32 = 21.0;
const AUTO_COLLAPSE_LINES: usize = 400;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Ctx,
    Add,
    Del,
}

enum DiffRow {
    FileHeader {
        file_idx: usize,
    },
    Hunk {
        text: String,
    },
    Line {
        kind: LineKind,
        old_no: Option<u32>,
        new_no: Option<u32>,
        text: String,
    },
    Notice {
        text: String,
    },
}

#[derive(Default)]
pub struct DiffState {
    pub files: Vec<PrFile>,
    collapsed: HashSet<usize>,
    selected_file: Option<usize>,
    rows: Vec<DiffRow>,
}

impl DiffState {
    pub fn clear(&mut self) {
        self.files.clear();
        self.collapsed.clear();
        self.selected_file = None;
        self.rows.clear();
    }

    pub fn set_files(&mut self, files: Vec<PrFile>) {
        self.collapsed.clear();
        for (i, f) in files.iter().enumerate() {
            let lines = f.patch.as_deref().map(|p| p.lines().count()).unwrap_or(0);
            if lines > AUTO_COLLAPSE_LINES {
                self.collapsed.insert(i);
            }
        }
        self.files = files;
        if let Some(sel) = self.selected_file {
            if sel >= self.files.len() {
                self.selected_file = None;
            }
        }
        self.rebuild_rows();
    }

    fn toggle_collapse(&mut self, file_idx: usize) {
        if !self.collapsed.remove(&file_idx) {
            self.collapsed.insert(file_idx);
        }
        self.rebuild_rows();
    }

    fn select_file(&mut self, sel: Option<usize>) {
        self.selected_file = sel;
        if let Some(i) = sel {
            self.collapsed.remove(&i);
        }
        self.rebuild_rows();
    }

    fn rebuild_rows(&mut self) {
        self.rows.clear();
        let indices: Vec<usize> = match self.selected_file {
            Some(i) if i < self.files.len() => vec![i],
            _ => (0..self.files.len()).collect(),
        };

        for idx in indices {
            self.rows.push(DiffRow::FileHeader { file_idx: idx });
            if self.collapsed.contains(&idx) {
                let n = self.files[idx]
                    .patch
                    .as_deref()
                    .map(|p| p.lines().count())
                    .unwrap_or(0);
                self.rows.push(DiffRow::Notice {
                    text: format!("已折叠（共 {n} 行），点击上方文件头展开"),
                });
                continue;
            }

            let Some(patch) = self.files[idx].patch.as_deref() else {
                self.rows.push(DiffRow::Notice {
                    text: "（二进制文件或变更过大，GitHub 未返回文本 patch）".to_string(),
                });
                continue;
            };

            let mut old_no: u32 = 0;
            let mut new_no: u32 = 0;

            for raw in patch.lines() {
                if raw.starts_with("@@") {
                    if let Some((o, n)) = parse_hunk_header(raw) {
                        old_no = o;
                        new_no = n;
                    }
                    self.rows.push(DiffRow::Hunk {
                        text: raw.to_string(),
                    });
                } else if let Some(rest) = raw.strip_prefix('+') {
                    self.rows.push(DiffRow::Line {
                        kind: LineKind::Add,
                        old_no: None,
                        new_no: Some(new_no),
                        text: expand_tabs(rest),
                    });
                    new_no = new_no.saturating_add(1);
                } else if let Some(rest) = raw.strip_prefix('-') {
                    self.rows.push(DiffRow::Line {
                        kind: LineKind::Del,
                        old_no: Some(old_no),
                        new_no: None,
                        text: expand_tabs(rest),
                    });
                    old_no = old_no.saturating_add(1);
                } else if let Some(rest) = raw.strip_prefix(' ') {
                    self.rows.push(DiffRow::Line {
                        kind: LineKind::Ctx,
                        old_no: Some(old_no),
                        new_no: Some(new_no),
                        text: expand_tabs(rest),
                    });
                    old_no = old_no.saturating_add(1);
                    new_no = new_no.saturating_add(1);
                } else {
                    self.rows.push(DiffRow::Notice {
                        text: raw.to_string(),
                    });
                }
            }
        }
    }
}

fn expand_tabs(s: &str) -> String {
    if s.contains('\t') {
        s.replace('\t', "    ")
    } else {
        s.to_string()
    }
}

fn parse_hunk_header(line: &str) -> Option<(u32, u32)> {
    // 形如 `@@ -12,7 +15,9 @@ fn foo()`
    let rest = line.strip_prefix("@@ ")?;
    let end = rest.find(" @@")?;
    let range_part = &rest[..end];
    let mut parts = range_part.split_whitespace();
    let old_part = parts.next()?.strip_prefix('-')?;
    let new_part = parts.next()?.strip_prefix('+')?;
    let old_start = old_part.split(',').next()?.parse::<u32>().ok()?;
    let new_start = new_part.split(',').next()?.parse::<u32>().ok()?;
    Some((old_start, new_start))
}

fn status_badge(status: &str, t: &Theme) -> (&'static str, Color32) {
    match status {
        "added" => ("A", t.diff_add_fg),
        "removed" => ("D", t.diff_del_fg),
        "renamed" => ("R", t.accent_fg),
        _ => ("M", t.attention),
    }
}

fn file_display_name(f: &PrFile) -> String {
    if let Some(prev) = &f.previous_filename {
        format!("{prev} -> {}", f.filename)
    } else {
        f.filename.clone()
    }
}

fn short_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub fn draw(ui: &mut Ui, state: &mut DiffState, t: &Theme) {
    if state.files.is_empty() {
        ui.add_space(24.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("这个 PR 没有文件变更")
                    .font(prop(13.0))
                    .color(t.fg_muted),
            );
        });
        return;
    }

    let mut next_selected: Option<Option<usize>> = None;
    let mut toggle_idx: Option<usize> = None;

    let total_h = ui.available_height().max(200.0);
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), total_h),
        Layout::left_to_right(Align::Min),
        |ui| {
            // 左侧文件树清单
            let sidebar_w = 230.0_f32.min(ui.available_width() * 0.34);
            ui.allocate_ui_with_layout(
                vec2(sidebar_w, total_h),
                Layout::top_down(Align::Min),
                |ui| {
                    let all_sel = state.selected_file.is_none();
                    if draw_file_nav_row(
                        ui,
                        None,
                        &format!("全部文件 ({})", state.files.len()),
                        "",
                        0,
                        0,
                        all_sel,
                        t,
                    )
                    .clicked()
                    {
                        next_selected = Some(None);
                    }
                    ui.add_space(4.0);

                    ScrollArea::vertical()
                        .id_salt("diff_file_list")
                        .auto_shrink([false, false])
                        .show_rows(ui, 36.0, state.files.len(), |ui, range| {
                            for i in range {
                                let f = &state.files[i];
                                let (badge, badge_col) = status_badge(&f.status, t);
                                let resp = draw_file_nav_row(
                                    ui,
                                    Some((badge, badge_col)),
                                    short_name(&f.filename),
                                    &f.filename,
                                    f.additions,
                                    f.deletions,
                                    state.selected_file == Some(i),
                                    t,
                                );
                                if resp.clicked() {
                                    next_selected = Some(Some(i));
                                }
                            }
                        });
                },
            );

            // 中间分割线
            let (sep, _) = ui.allocate_exact_size(vec2(1.0, total_h), Sense::hover());
            ui.painter()
                .vline(sep.center().x, sep.y_range(), Stroke::new(1.0, t.border_default));

            // 右侧虚拟化 Diff
            let diff_w = ui.available_width().max(200.0);
            ui.allocate_ui_with_layout(
                vec2(diff_w, total_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ScrollArea::vertical()
                        .id_salt("diff_rows")
                        .auto_shrink([false, false])
                        .show_rows(ui, ROW_H, state.rows.len(), |ui, range| {
                            for i in range {
                                match &state.rows[i] {
                                    DiffRow::FileHeader { file_idx } => {
                                        let idx = *file_idx;
                                        let f = &state.files[idx];
                                        let collapsed = state.collapsed.contains(&idx);
                                        if draw_diff_file_header(ui, f, collapsed, t).clicked() {
                                            toggle_idx = Some(idx);
                                        }
                                    }
                                    DiffRow::Hunk { text } => {
                                        draw_hunk_row(ui, text, t);
                                    }
                                    DiffRow::Line {
                                        kind,
                                        old_no,
                                        new_no,
                                        text,
                                    } => {
                                        draw_code_row(ui, *kind, *old_no, *new_no, text, t);
                                    }
                                    DiffRow::Notice { text } => {
                                        draw_notice_row(ui, text, t);
                                    }
                                }
                            }
                        });
                },
            );
        },
    );

    if let Some(sel) = next_selected {
        state.select_file(sel);
    }
    if let Some(idx) = toggle_idx {
        state.toggle_collapse(idx);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_file_nav_row(
    ui: &mut Ui,
    badge: Option<(&str, Color32)>,
    title: &str,
    full_path: &str,
    additions: u32,
    deletions: u32,
    selected: bool,
    t: &Theme,
) -> egui::Response {
    let h = if badge.is_some() { 36.0 } else { 28.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter_at(rect);
    let bg = if selected {
        t.bg_muted
    } else if resp.hovered() {
        t.bg_inset
    } else {
        Color32::TRANSPARENT
    };
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect.shrink2(vec2(4.0, 1.0)), CornerRadius::same(6), bg);
    }
    if selected {
        p.rect_filled(
            egui::Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 5.0), vec2(3.0, h - 10.0)),
            CornerRadius::same(2),
            t.accent_fg,
        );
    }

    if let Some((ch, col)) = badge {
        p.text(
            pos2(rect.left() + 14.0, rect.top() + 10.0),
            Align2::LEFT_CENTER,
            ch,
            mono(11.0),
            col,
        );
        p.text(
            pos2(rect.left() + 28.0, rect.top() + 10.0),
            Align2::LEFT_CENTER,
            title,
            prop(12.5),
            t.fg_default,
        );
        let sub = format!("+{additions}  -{deletions}");
        p.text(
            pos2(rect.left() + 28.0, rect.top() + 25.0),
            Align2::LEFT_CENTER,
            &sub,
            mono(10.5),
            t.fg_muted,
        );
        resp.on_hover_text(full_path)
    } else {
        p.text(
            pos2(rect.left() + 14.0, rect.center().y),
            Align2::LEFT_CENTER,
            title,
            bold(12.5),
            t.fg_default,
        );
        resp
    }
}

fn draw_diff_file_header(
    ui: &mut Ui,
    f: &PrFile,
    collapsed: bool,
    t: &Theme,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let p = ui.painter_at(rect);
    let bg = if resp.hovered() { t.bg_emphasis } else { t.bg_muted };
    p.rect_filled(rect, 0.0, bg);
    p.hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, t.border_muted),
    );

    let arrow = if collapsed { ">" } else { "v" };
    p.text(
        pos2(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        arrow,
        mono(11.5),
        t.fg_muted,
    );

    let name = file_display_name(f);
    p.text(
        pos2(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        &name,
        mono(12.0),
        t.fg_default,
    );

    let stat = format!("+{} -{}", f.additions, f.deletions);
    p.text(
        pos2(rect.right() - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        &stat,
        mono(11.5),
        t.fg_muted,
    );

    resp
}

fn draw_hunk_row(ui: &mut Ui, text: &str, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, t.bg_inset);
    p.text(
        pos2(rect.left() + 12.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        mono(11.5),
        t.accent_fg,
    );
}

fn draw_code_row(
    ui: &mut Ui,
    kind: LineKind,
    old_no: Option<u32>,
    new_no: Option<u32>,
    text: &str,
    t: &Theme,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let p = ui.painter_at(rect);

    let (bg, sign, sign_col, text_col) = match kind {
        LineKind::Add => (t.diff_add_bg, "+", t.diff_add_fg, t.fg_default),
        LineKind::Del => (t.diff_del_bg, "-", t.diff_del_fg, t.fg_default),
        LineKind::Ctx => (Color32::TRANSPARENT, " ", t.fg_subtle, t.fg_default),
    };
    if bg != Color32::TRANSPARENT {
        p.rect_filled(rect, 0.0, bg);
    }

    let old_s = old_no.map(|n| format!("{n:>4}")).unwrap_or_else(|| "    ".to_string());
    let new_s = new_no.map(|n| format!("{n:>4}")).unwrap_or_else(|| "    ".to_string());

    p.text(
        pos2(rect.left() + 6.0, rect.center().y),
        Align2::LEFT_CENTER,
        &old_s,
        mono(11.0),
        t.fg_subtle,
    );
    p.text(
        pos2(rect.left() + 44.0, rect.center().y),
        Align2::LEFT_CENTER,
        &new_s,
        mono(11.0),
        t.fg_subtle,
    );
    p.text(
        pos2(rect.left() + 86.0, rect.center().y),
        Align2::LEFT_CENTER,
        sign,
        mono(12.0),
        sign_col,
    );
    let code_rect = egui::Rect::from_min_max(pos2(rect.left() + 102.0, rect.top() + 2.0), rect.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(code_rect), |ui| {
        ui.add(
            egui::Label::new(
                egui::RichText::new(text)
                    .font(mono(12.0))
                    .color(text_col),
            )
            .selectable(true),
        );
    });
}

fn draw_notice_row(ui: &mut Ui, text: &str, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    let p = ui.painter_at(rect);
    p.text(
        pos2(rect.left() + 26.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        prop(12.0),
        t.fg_subtle,
    );
}
