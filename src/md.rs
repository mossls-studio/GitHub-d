//! markdown-lite 渲染：issue / PR 正文与评论够用，不引第三方 markdown 库。
//!
//! 支持：标题、围栏代码块（含语言标签、复制、轻量着色）、GFM 表格、行内代码、
//! 粗体、斜体、删除线、可点击链接与图片占位、裸链接、引用、列表（含任务列表）、
//! 分割线、HTML 注释。GitHub 评论里单换行即换行，这里按行渲染，与之一致。

use crate::img::{ImageStore, ImgRef};
use crate::theme::{bold, mono, prop, Mode, Theme};
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Align2, Color32, CornerRadius, Painter, Pos2, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, TextFormat, Ui,
};

pub struct MdContext<'a> {
    pub repo_base: Option<(&'a str, &'a str, &'a str)>,
    pub images: Option<&'a mut ImageStore>,
    pub dark: bool,
    pub hard_breaks: bool,
}

impl Default for MdContext<'_> {
    fn default() -> Self {
        Self {
            repo_base: None,
            images: None,
            dark: true,
            hard_breaks: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum ImgDim {
    Px(f32),
    Percent(f32),
}

#[derive(Clone, Debug)]
struct ImgItem {
    src: String,
    alt: String,
    href: Option<String>,
    width: Option<ImgDim>,
    height: Option<ImgDim>,
}

struct LinkSpan {
    char_start: usize,
    char_end: usize,
    url: String,
}

pub fn render(ui: &mut Ui, text: &str, t: &Theme) {
    let mut ctx = MdContext::default();
    render_with(ui, text, t, &mut ctx);
}

pub fn render_with(ui: &mut Ui, text: &str, t: &Theme, ctx: &mut MdContext<'_>) {
    if text.trim().is_empty() {
        ui.add_space(2.0);
        return;
    }

    let cleaned = strip_html_comments(text);
    let lines: Vec<&str> = cleaned.lines().collect();
    let mut idx = 0usize;
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut buf = String::new();
    let mut center_depth = 0usize;
    let mut pending_imgs: Vec<ImgItem> = Vec::new();

    let flush_imgs = |ui: &mut Ui, imgs: &mut Vec<ImgItem>, centered: bool, t: &Theme, ctx: &mut MdContext<'_>| {
        if !imgs.is_empty() {
            render_image_row(ui, imgs, centered, t, ctx);
            imgs.clear();
        }
    };

    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim();

        if trimmed.starts_with("```") {
            flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
            if in_code {
                code_block(ui, &buf, &code_lang, t);
                buf.clear();
                code_lang.clear();
                in_code = false;
            } else {
                code_lang = trimmed.trim_start_matches('`').trim().to_string();
                in_code = true;
            }
            idx += 1;
            continue;
        }
        if in_code {
            buf.push_str(line);
            buf.push('\n');
            idx += 1;
            continue;
        }

        if trimmed.is_empty() {
            flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
            ui.add_space(6.0);
            idx += 1;
            continue;
        }

        // <details> 折叠块
        let low = trimmed.to_ascii_lowercase();
        if low.starts_with("<details") {
            flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
            let (summary, body, next_idx) = collect_details_block(&lines, idx);
            ui.collapsing(summary, |ui| {
                render_with(ui, &body, t, ctx);
            });
            ui.add_space(4.0);
            idx = next_idx;
            continue;
        }

        // <picture> 块（可能被 <a href="..."> 包裹）
        if low.contains("<picture") {
            let (block, next_idx) = collect_until_tag(&lines, idx, "</picture>");
            if let Some(item) = parse_picture_block(&block, ctx.dark) {
                pending_imgs.push(item);
                idx = next_idx;
                continue;
            }
        }

        // 对齐容器开闭：<p align="center"> / <div align="center"> / <center>
        if is_center_open(&low) && is_pure_container_tag(trimmed) {
            flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
            center_depth += 1;
            idx += 1;
            continue;
        }
        if is_container_close(&low) && is_pure_container_tag(trimmed) {
            flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
            center_depth = center_depth.saturating_sub(1);
            idx += 1;
            continue;
        }
        if is_pure_container_tag(trimmed) {
            idx += 1;
            continue;
        }

        // <hr> / --- / *** / ___
        if low == "<hr>" || low == "<hr/>" || low == "<hr />"
            || trimmed.starts_with("---")
            || trimmed.starts_with("***")
            || trimmed.starts_with("___")
        {
            flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.border_muted));
            ui.add_space(6.0);
            idx += 1;
            continue;
        }

        // 纯图片/徽章行（支持 <img> / <a href><img></a> / ![alt](url) / [![alt](img)](link)）
        if let Some(imgs) = try_parse_image_only_line(trimmed) {
            pending_imgs.extend(imgs);
            idx += 1;
            continue;
        } else {
            flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
        }

        // HTML 标题 <h1..h6 ...>...</h1..h6>
        if let Some((lvl, align_center, inner)) = parse_html_heading(trimmed) {
            let md_inner = html_inline_to_md(&inner);
            render_heading(
                ui,
                lvl,
                &md_inner,
                align_center || center_depth > 0,
                t,
                ctx.repo_base,
            );
            idx += 1;
            continue;
        }

        // GFM 表格：表头含 | 且下一行是分割线
        if trimmed.contains('|')
            && idx + 1 < lines.len()
            && is_table_separator(lines[idx + 1])
        {
            let header = parse_table_row(trimmed);
            let mut rows = Vec::new();
            let mut j = idx + 2;
            while j < lines.len() {
                let rtrim = lines[j].trim();
                if rtrim.is_empty() || !rtrim.contains('|') {
                    break;
                }
                rows.push(parse_table_row(rtrim));
                j += 1;
            }
            render_table(ui, &header, &rows, t);
            idx = j;
            continue;
        }

        // Markdown 标题（兼容 # Title 以及翻译后偶发丢空格的 ##Title，排除 #123 编号）
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) {
            let after = &trimmed[hashes..];
            let next_ch = after.chars().next();
            let is_heading = next_ch == Some(' ')
                || next_ch
                    .map(|c| c != '#' && !c.is_ascii_digit())
                    .unwrap_or(false);
            if is_heading {
                let body = html_inline_to_md(after.trim());
                render_heading(ui, hashes as u8, &body, center_depth > 0, t, ctx.repo_base);
                idx += 1;
                continue;
            }
        }

        // 引用 & GitHub Callout 提示块 (> [!NOTE] / [!TIP] / [!IMPORTANT] / [!WARNING] / [!CAUTION])
        if trimmed.starts_with('>') {
            let mut q_lines = Vec::new();
            let mut j = idx;
            while j < lines.len() {
                let qt = lines[j].trim();
                if let Some(rest) = qt.strip_prefix('>') {
                    q_lines.push(rest.trim_start());
                    j += 1;
                } else {
                    break;
                }
            }
            if let Some((alert_title, alert_col)) = q_lines.first().and_then(|s| parse_alert_tag(s, t)) {
                let resp = egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(
                        alert_col.r(),
                        alert_col.g(),
                        alert_col.b(),
                        18,
                    ))
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 10,
                        top: 8,
                        bottom: 8,
                    })
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: 6,
                        sw: 0,
                        se: 6,
                    })
                    .show(ui, |ui| {
                        ui.label(RichText::new(alert_title).font(bold(13.5)).color(alert_col));
                        ui.add_space(4.0);
                        for ql in q_lines.iter().skip(1) {
                            let converted = html_inline_to_md(ql);
                            if !converted.trim().is_empty() {
                                paragraph_ex(
                                    ui,
                                    &converted,
                                    prop(13.5),
                                    t,
                                    0.0,
                                    t.fg_default,
                                    false,
                                    ctx.repo_base,
                                );
                            }
                        }
                    })
                    .response;
                let bar = Rect::from_min_size(resp.rect.min, vec2(3.5, resp.rect.height()));
                ui.painter_at(bar).rect_filled(bar, 1.0, alert_col);
                ui.add_space(6.0);
                idx = j;
                continue;
            } else {
                let resp = egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 0,
                        top: 2,
                        bottom: 2,
                    })
                    .show(ui, |ui| {
                        for ql in &q_lines {
                            let converted = html_inline_to_md(ql);
                            if !converted.trim().is_empty() {
                                paragraph_ex(
                                    ui,
                                    &converted,
                                    prop(14.0),
                                    t,
                                    0.0,
                                    t.fg_muted,
                                    false,
                                    ctx.repo_base,
                                );
                            }
                        }
                    })
                    .response;
                let bar = Rect::from_min_size(resp.rect.min, vec2(3.0, resp.rect.height()));
                ui.painter_at(bar).rect_filled(bar, 1.0, t.border_emphasis);
                ui.add_space(6.0);
                idx = j;
                continue;
            }
        }

        // 列表
        let bullet = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "));
        let ordered = {
            let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                None
            } else {
                let rest = &trimmed[digits.len()..];
                rest.strip_prefix(". ").map(|r| (digits.clone(), r))
            }
        };

        if let Some(rest) = bullet {
            let rest = html_inline_to_md(rest);
            list_item(ui, &rest, "•", t);
            idx += 1;
            continue;
        }
        if let Some((num, rest)) = ordered {
            let rest = html_inline_to_md(rest);
            list_item(ui, &rest, &format!("{num}."), t);
            idx += 1;
            continue;
        }

        // 处理单行内嵌容器开闭（如 <p align="center">文本</p>），README 模式下合并连续软换行
        let line_center = is_center_open(&low);
        if !ctx.hard_breaks
            && !line_center
            && !low.contains("<br")
            && !is_container_close(&low)
        {
            let mut merged = trimmed.to_string();
            let mut j = idx + 1;
            while j < lines.len() {
                let next_tr = lines[j].trim();
                if !is_plain_continuation_line(next_tr, lines.get(j + 1).copied()) {
                    break;
                }
                let joiner = if ends_cjk(&merged) && starts_cjk(next_tr) {
                    ""
                } else {
                    " "
                };
                merged.push_str(joiner);
                merged.push_str(next_tr);
                j += 1;
            }
            let converted = html_inline_to_md(&merged);
            for sub in converted.split('\n') {
                let s = sub.trim();
                if !s.is_empty() {
                    paragraph_ex(
                        ui,
                        s,
                        prop(14.0),
                        t,
                        0.0,
                        t.fg_default,
                        center_depth > 0,
                        ctx.repo_base,
                    );
                }
            }
            idx = j;
            continue;
        }

        let converted = html_inline_to_md(trimmed);
        for sub in converted.split('\n') {
            let s = sub.trim();
            if !s.is_empty() {
                paragraph_ex(
                    ui,
                    s,
                    prop(14.0),
                    t,
                    0.0,
                    t.fg_default,
                    line_center || center_depth > 0,
                    ctx.repo_base,
                );
            }
        }
        idx += 1;
    }

    flush_imgs(ui, &mut pending_imgs, center_depth > 0, t, ctx);
    if in_code && !buf.is_empty() {
        code_block(ui, &buf, &code_lang, t);
    }
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('-') || !trimmed.contains('|') {
        return false;
    }
    let cells = parse_table_row(trimmed);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            s.contains('-') && s.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
        })
}

fn parse_table_row(line: &str) -> Vec<String> {
    let mut s = line.trim();
    if let Some(rest) = s.strip_prefix('|') {
        s = rest;
    }
    if let Some(rest) = s.strip_suffix('|') {
        s = rest;
    }
    s.split('|').map(|c| c.trim().to_string()).collect()
}

fn render_table(ui: &mut Ui, header: &[String], rows: &[Vec<String>], t: &Theme) {
    let cols = header
        .len()
        .max(rows.iter().map(|r| r.len()).max().unwrap_or(0));
    if cols == 0 {
        return;
    }
    let avail = ui.available_width().max(120.0);
    let col_w = (avail / cols as f32).max(60.0);
    let total_w = col_w * cols as f32;
    let pad_x = 8.0;
    let pad_y = 5.0;

    let draw_row = |ui: &mut Ui, cells: &[String], is_header: bool, row_idx: usize| {
        let mut jobs = Vec::with_capacity(cols);
        let mut row_h: f32 = 24.0;
        let font = if is_header { bold(13.0) } else { prop(13.0) };
        for c in 0..cols {
            let txt = cells.get(c).map(|s| s.as_str()).unwrap_or("");
            let (job, links) =
                inline_job(txt, &font, t, (col_w - pad_x * 2.0).max(24.0), t.fg_default);
            let g = ui.painter().layout_job(job.clone());
            row_h = row_h.max(g.size().y + pad_y * 2.0 + 4.0);
            jobs.push((job, g, links));
        }

        let (rect, _) = ui.allocate_exact_size(vec2(total_w, row_h), Sense::hover());
        let p = ui.painter_at(rect);
        let bg = if is_header {
            t.bg_muted
        } else if row_idx % 2 == 1 {
            t.bg_inset
        } else {
            t.bg_default
        };
        p.rect_filled(rect, 0.0, bg);
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, t.border_muted),
            StrokeKind::Inside,
        );

        for (c, (job, g, links)) in jobs.into_iter().enumerate() {
            let cell_x = rect.min.x + c as f32 * col_w;
            if c > 0 {
                p.vline(cell_x, rect.y_range(), Stroke::new(1.0, t.border_muted));
            }
            let cell_rect = Rect::from_min_max(
                pos2(cell_x + pad_x, rect.min.y + pad_y),
                pos2(cell_x + col_w - pad_x, rect.max.y - pad_y),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(cell_rect), |ui| {
                let resp = ui.add(egui::Label::new(job).selectable(true).wrap());
                handle_link_interaction(ui, &resp, &g, resp.rect.min, &links, t);
            });
        }
    };

    ui.add_space(4.0);
    draw_row(ui, header, true, 0);
    for (r_idx, r) in rows.iter().enumerate() {
        draw_row(ui, r, false, r_idx);
    }
    ui.add_space(6.0);
}

fn list_item(ui: &mut Ui, rest: &str, marker: &str, t: &Theme) {
    // 任务列表
    let (checked, body) = if let Some(r) = rest.strip_prefix("[ ] ") {
        (Some(false), r)
    } else if let Some(r) = rest
        .strip_prefix("[x] ")
        .or_else(|| rest.strip_prefix("[X] "))
    {
        (Some(true), r)
    } else {
        (None, rest)
    };

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (rect, _) = ui.allocate_exact_size(vec2(20.0, 18.0), Sense::hover());
        let p = ui.painter_at(rect);
        let mc = rect.min + vec2(6.0, 9.0);
        match checked {
            Some(false) => {
                let r = Rect::from_min_size(mc - vec2(5.0, 5.0), vec2(11.0, 11.0));
                p.rect_stroke(
                    r,
                    CornerRadius::same(2),
                    Stroke::new(1.2, t.fg_muted),
                    StrokeKind::Middle,
                );
            }
            Some(true) => {
                let r = Rect::from_min_size(mc - vec2(5.0, 5.0), vec2(11.0, 11.0));
                p.rect_filled(r, CornerRadius::same(2), t.accent_emphasis);
                let s = Stroke::new(1.5, t.fg_on_emphasis);
                p.line_segment([mc + vec2(-3.0, 0.0), mc + vec2(-1.0, 2.5)], s);
                p.line_segment([mc + vec2(-1.0, 2.5), mc + vec2(3.5, -3.0)], s);
            }
            None => {
                p.text(mc, Align2::CENTER_CENTER, marker, prop(13.0), t.fg_muted);
            }
        }
        paragraph(ui, body, prop(14.0), t, 0.0, t.fg_default);
    });
    ui.add_space(2.0);
}

fn handle_link_interaction(
    ui: &Ui,
    resp: &Response,
    galley: &egui::Galley,
    origin: Pos2,
    links: &[LinkSpan],
    t: &Theme,
) {
    if links.is_empty() || !resp.hovered() {
        return;
    }
    let Some(pos) = ui.ctx().pointer_hover_pos() else {
        return;
    };
    let rel = pos - origin;
    if rel.x < 0.0 || rel.y < 0.0 || rel.x > galley.size().x || rel.y > galley.size().y {
        return;
    }
    let idx = galley.cursor_from_pos(rel).index;
    if let Some(hit) = links.iter().find(|l| {
        idx >= egui::text::CharIndex(l.char_start) && idx < egui::text::CharIndex(l.char_end)
    }) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        let p_start = galley.pos_from_cursor(egui::text::CCursor::new(hit.char_start));
        let p_end = galley.pos_from_cursor(egui::text::CCursor::new(hit.char_end));
        let hi_rect = if (p_start.min.y - p_end.min.y).abs() < 2.0 {
            Rect::from_min_max(
                origin + vec2(p_start.min.x - 3.0, p_start.min.y - 1.0),
                origin + vec2(p_end.max.x + 3.0, p_end.max.y + 1.0),
            )
        } else {
            let cur_p = galley.pos_from_cursor(egui::text::CCursor::new(idx.0));
            Rect::from_min_max(
                origin + vec2(0.0, cur_p.min.y - 1.0),
                origin + vec2(galley.size().x, cur_p.max.y + 1.0),
            )
        };
        let fill = if t.mode == Mode::Dark {
            Color32::from_rgba_unmultiplied(68, 147, 248, 48)
        } else {
            Color32::from_rgba_unmultiplied(9, 105, 218, 30)
        };
        ui.painter().rect_filled(hi_rect, CornerRadius::same(4), fill);

        egui::Area::new(egui::Id::unique(("md_link_tip", hit.char_start)))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos + vec2(12.0, 18.0))
            .interactable(false)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(t.bg_overlay)
                    .stroke(Stroke::new(1.0, t.border_default))
                    .corner_radius(6)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&hit.url).font(prop(11.5)).color(t.fg_default));
                    });
            });

        if resp.clicked() {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(hit.url.clone()));
        }
    }
}

fn render_heading(
    ui: &mut Ui,
    lvl: u8,
    text: &str,
    centered: bool,
    t: &Theme,
    repo_base: Option<(&str, &str, &str)>,
) {
    let size = match lvl {
        1 => 22.0,
        2 => 17.5,
        3 => 15.0,
        _ => 14.0,
    };
    ui.add_space(if lvl <= 2 { 12.0 } else { 6.0 });
    paragraph_ex(ui, text, bold(size), t, 0.0, t.fg_default, centered, repo_base);
    if lvl <= 2 {
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter()
            .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.border_muted));
        ui.add_space(6.0);
    } else {
        ui.add_space(2.0);
    }
}

fn parse_alert_tag(line: &str, t: &Theme) -> Option<(&'static str, Color32)> {
    let tr = line.trim();
    if tr.eq_ignore_ascii_case("[!NOTE]") {
        Some(("注意", t.accent_fg))
    } else if tr.eq_ignore_ascii_case("[!TIP]") {
        Some(("提示", t.success))
    } else if tr.eq_ignore_ascii_case("[!IMPORTANT]") {
        Some(("重要", t.done))
    } else if tr.eq_ignore_ascii_case("[!WARNING]") {
        Some(("警告", t.attention))
    } else if tr.eq_ignore_ascii_case("[!CAUTION]") {
        Some(("小心", t.danger))
    } else {
        None
    }
}

fn paragraph(ui: &mut Ui, text: &str, font: egui::FontId, t: &Theme, indent: f32, color: Color32) {
    paragraph_ex(ui, text, font, t, indent, color, false, None);
}

#[allow(clippy::too_many_arguments)]
fn paragraph_ex(
    ui: &mut Ui,
    text: &str,
    font: egui::FontId,
    t: &Theme,
    indent: f32,
    color: Color32,
    centered: bool,
    repo_base: Option<(&str, &str, &str)>,
) {
    let (mut job, mut links) = inline_job(
        text,
        &font,
        t,
        (ui.available_width() - indent).max(40.0),
        color,
    );
    if let Some(base) = repo_base {
        for l in &mut links {
            l.url = resolve_url(&l.url, Some(base), false);
        }
    }
    if centered {
        job.halign = Align::Center;
    }
    let galley = if links.is_empty() {
        None
    } else {
        Some(ui.painter().layout_job(job.clone()))
    };
    let resp = if centered {
        ui.vertical_centered(|ui| ui.add(egui::Label::new(job).selectable(true).wrap()))
            .inner
    } else {
        ui.add(egui::Label::new(job).selectable(true).wrap())
    };
    if let Some(g) = galley {
        handle_link_interaction(ui, &resp, &g, resp.rect.min, &links, t);
    }
}

fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "fn" | "let"
            | "mut"
            | "pub"
            | "struct"
            | "enum"
            | "impl"
            | "trait"
            | "for"
            | "while"
            | "loop"
            | "if"
            | "else"
            | "match"
            | "return"
            | "use"
            | "mod"
            | "const"
            | "static"
            | "async"
            | "await"
            | "where"
            | "type"
            | "self"
            | "Self"
            | "true"
            | "false"
            | "def"
            | "class"
            | "import"
            | "from"
            | "None"
            | "Some"
            | "Ok"
            | "Err"
            | "function"
            | "var"
            | "null"
            | "undefined"
            | "export"
            | "default"
            | "interface"
            | "try"
            | "catch"
            | "throw"
            | "new"
            | "in"
            | "of"
            | "as"
            | "is"
    )
}

fn highlight_code(code: &str, max_w: f32, t: &Theme) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w;
    let font = mono(12.5);

    let push_seg = |job: &mut LayoutJob, s: &str, color: Color32| {
        if !s.is_empty() {
            job.append(
                s,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color,
                    ..Default::default()
                },
            );
        }
    };

    let trimmed = code.trim_end();
    let lines: Vec<&str> = trimmed.lines().collect();
    for (li, line) in lines.iter().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            // 行注释：//、#、--
            if (chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/')
                || chars[i] == '#'
                || (chars[i] == '-' && i + 1 < chars.len() && chars[i + 1] == '-')
            {
                let rest: String = chars[i..].iter().collect();
                push_seg(&mut job, &rest, t.fg_subtle);
                break;
            }
            // 字符串字面量
            if chars[i] == '"' || chars[i] == '\'' {
                let quote = chars[i];
                let mut j = i + 1;
                while j < chars.len() {
                    if chars[j] == '\\' && j + 1 < chars.len() {
                        j += 2;
                        continue;
                    }
                    if chars[j] == quote {
                        j += 1;
                        break;
                    }
                    j += 1;
                }
                let s: String = chars[i..j].iter().collect();
                push_seg(&mut job, &s, t.open);
                i = j;
                continue;
            }
            // 数字
            if chars[i].is_ascii_digit() {
                let mut j = i;
                while j < chars.len()
                    && (chars[j].is_ascii_alphanumeric() || chars[j] == '.' || chars[j] == '_')
                {
                    j += 1;
                }
                let s: String = chars[i..j].iter().collect();
                push_seg(&mut job, &s, t.done);
                i = j;
                continue;
            }
            // 标识符 / 关键字
            if chars[i].is_ascii_alphabetic() || chars[i] == '_' {
                let mut j = i;
                while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                    j += 1;
                }
                let s: String = chars[i..j].iter().collect();
                let col = if is_keyword(&s) {
                    t.accent_fg
                } else {
                    t.fg_default
                };
                push_seg(&mut job, &s, col);
                i = j;
                continue;
            }
            // 其它符号/空白连续收集
            let mut j = i + 1;
            while j < chars.len()
                && !chars[j].is_ascii_alphanumeric()
                && chars[j] != '_'
                && chars[j] != '"'
                && chars[j] != '\''
                && chars[j] != '/'
                && chars[j] != '#'
                && chars[j] != '-'
            {
                j += 1;
            }
            let s: String = chars[i..j].iter().collect();
            push_seg(&mut job, &s, t.fg_default);
            i = j;
        }
        if li + 1 < lines.len() {
            push_seg(&mut job, "\n", t.fg_default);
        }
    }
    job
}

pub fn code_block(ui: &mut Ui, code: &str, lang: &str, t: &Theme) {
    let pad = 10.0;
    let header_h = 22.0;
    let avail_w = ui.available_width().max(80.0);
    let job = highlight_code(code, (avail_w - pad * 2.0).max(40.0), t);
    let galley = ui.painter().layout_job(job.clone());
    let size = vec2(
        avail_w.min(galley.size().x.max(120.0) + pad * 2.0).max(avail_w.min(260.0)),
        header_h + galley.size().y + pad * 2.0,
    );
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(6), t.bg_inset);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, t.border_muted),
        StrokeKind::Inside,
    );

    // 顶部语言标签 + 复制按钮
    let header_bottom = rect.min.y + header_h;
    p.hline(
        rect.x_range(),
        header_bottom,
        Stroke::new(1.0, t.border_muted),
    );
    let lang_label = if lang.is_empty() { "code" } else { lang };
    p.text(
        pos2(rect.left() + pad, rect.min.y + header_h * 0.5),
        Align2::LEFT_CENTER,
        lang_label,
        mono(11.0),
        t.fg_subtle,
    );

    let copy_rect = Rect::from_min_size(
        pos2(rect.right() - 48.0, rect.min.y + 3.0),
        vec2(40.0, 16.0),
    );
    let copy_resp = ui.interact(
        copy_rect,
        ui.scope_id().with(("code_copy", rect.min.x as i32, rect.min.y as i32)),
        Sense::click(),
    );
    if copy_resp.hovered() {
        p.rect_filled(copy_rect, CornerRadius::same(3), t.btn_bg_hover);
    }
    p.text(
        copy_rect.center(),
        Align2::CENTER_CENTER,
        "复制",
        prop(11.0),
        t.fg_muted,
    );
    if copy_resp.clicked() {
        ui.ctx().copy_text(code.trim_end().to_string());
    }

    let code_rect = Rect::from_min_max(
        pos2(rect.min.x + pad, header_bottom + pad * 0.8),
        pos2(rect.max.x - pad, rect.max.y - pad * 0.6),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(code_rect), |ui| {
        ui.add(egui::Label::new(job).selectable(true).wrap());
    });
    ui.add_space(6.0);
}

/// 行内解析：`code` / **bold** / *italic* / ~~strike~~ / ![img](url) / [text](url) / 裸链接
fn inline_job(
    text: &str,
    font: &egui::FontId,
    t: &Theme,
    max_w: f32,
    color: Color32,
) -> (LayoutJob, Vec<LinkSpan>) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w;
    let mut links = Vec::new();
    let mut char_pos = 0usize;

    let size = font.size;
    let chars: Vec<char> = text.chars().collect();
    let mut plain = String::new();
    let mut i = 0usize;

    let append_fmt = |job: &mut LayoutJob, char_pos: &mut usize, s: &str, fmt: TextFormat| {
        if !s.is_empty() {
            *char_pos += s.chars().count();
            job.append(s, 0.0, fmt);
        }
    };

    let flush = |job: &mut LayoutJob, char_pos: &mut usize, plain: &mut String| {
        if !plain.is_empty() {
            *char_pos += plain.chars().count();
            job.append(
                plain,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color,
                    ..Default::default()
                },
            );
            plain.clear();
        }
    };

    while i < chars.len() {
        // 行内代码
        if chars[i] == '`' {
            if let Some(end) = (i + 1..chars.len()).find(|j| chars[*j] == '`') {
                flush(&mut job, &mut char_pos, &mut plain);
                let s: String = chars[i + 1..end].iter().collect();
                append_fmt(
                    &mut job,
                    &mut char_pos,
                    &s,
                    TextFormat {
                        font_id: mono(size * 0.92),
                        color: t.accent_fg,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }

        // 删除线 ~~text~~
        if chars[i] == '~' && i + 1 < chars.len() && chars[i + 1] == '~' {
            if let Some(end) = find_seq(&chars, i + 2, "~~") {
                flush(&mut job, &mut char_pos, &mut plain);
                let s: String = chars[i + 2..end].iter().collect();
                append_fmt(
                    &mut job,
                    &mut char_pos,
                    &s,
                    TextFormat {
                        font_id: font.clone(),
                        color: t.fg_muted,
                        strikethrough: Stroke::new(1.0, t.fg_muted),
                        ..Default::default()
                    },
                );
                i = end + 2;
                continue;
            }
        }

        // 粗体 **text**（支持内部嵌套 [label](url)）
        if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(end) = find_seq(&chars, i + 2, "**") {
                flush(&mut job, &mut char_pos, &mut plain);
                let s: String = chars[i + 2..end].iter().collect();
                append_styled_with_links(
                    &mut job,
                    &mut char_pos,
                    &mut links,
                    &s,
                    bold(size),
                    t.fg_default,
                    false,
                    t,
                );
                i = end + 2;
                continue;
            }
        }

        // 斜体 *text*（支持内部嵌套 [label](url)）
        if chars[i] == '*' && !(i + 1 < chars.len() && chars[i + 1] == '*') {
            if let Some(end) = (i + 1..chars.len()).find(|j| chars[*j] == '*') {
                if end > i + 1 {
                    flush(&mut job, &mut char_pos, &mut plain);
                    let s: String = chars[i + 1..end].iter().collect();
                    append_styled_with_links(
                        &mut job,
                        &mut char_pos,
                        &mut links,
                        &s,
                        font.clone(),
                        color,
                        true,
                        t,
                    );
                    i = end + 1;
                    continue;
                }
            }
        }

        // 图片 ![alt](url)
        if chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '[' {
            if let Some((label_end, url_end)) = parse_link(&chars, i + 1) {
                flush(&mut job, &mut char_pos, &mut plain);
                let alt: String = chars[i + 2..label_end].iter().collect();
                let url: String = chars[label_end + 2..url_end].iter().collect();
                let display = if alt.trim().is_empty() {
                    "[图片]".to_string()
                } else {
                    format!("[图片: {}]", alt.trim())
                };
                let start = char_pos;
                append_fmt(
                    &mut job,
                    &mut char_pos,
                    &display,
                    TextFormat {
                        font_id: font.clone(),
                        color: t.accent_fg,
                        underline: Stroke::new(1.0, t.accent_fg),
                        ..Default::default()
                    },
                );
                if !url.trim().is_empty() {
                    links.push(LinkSpan {
                        char_start: start,
                        char_end: char_pos,
                        url: url.trim().to_string(),
                    });
                }
                i = url_end + 1;
                continue;
            }
        }

        // [text](url)
        if chars[i] == '[' {
            if let Some((label_end, url_end)) = parse_link(&chars, i) {
                flush(&mut job, &mut char_pos, &mut plain);
                let s: String = chars[i + 1..label_end].iter().collect();
                let url: String = chars[label_end + 2..url_end].iter().collect();
                let start = char_pos;
                append_fmt(
                    &mut job,
                    &mut char_pos,
                    &s,
                    TextFormat {
                        font_id: font.clone(),
                        color: t.accent_fg,
                        underline: Stroke::new(1.0, t.accent_fg),
                        ..Default::default()
                    },
                );
                if !url.trim().is_empty() {
                    links.push(LinkSpan {
                        char_start: start,
                        char_end: char_pos,
                        url: url.trim().to_string(),
                    });
                }
                i = url_end + 1;
                continue;
            }
        }

        // 裸链接
        if starts_with(&chars, i, "http://") || starts_with(&chars, i, "https://") {
            let mut j = i;
            while j < chars.len() && !chars[j].is_whitespace() {
                j += 1;
            }
            // 末尾的标点不算链接的一部分
            while j > i && matches!(chars[j - 1], ')' | '。' | '，' | ',' | '.' | ';') {
                j -= 1;
            }
            flush(&mut job, &mut char_pos, &mut plain);
            let s: String = chars[i..j].iter().collect();
            let start = char_pos;
            append_fmt(
                &mut job,
                &mut char_pos,
                &s,
                TextFormat {
                    font_id: font.clone(),
                    color: t.accent_fg,
                    underline: Stroke::new(1.0, t.accent_fg),
                    ..Default::default()
                },
            );
            links.push(LinkSpan {
                char_start: start,
                char_end: char_pos,
                url: s,
            });
            i = j;
            continue;
        }

        plain.push(chars[i]);
        i += 1;
    }

    flush(&mut job, &mut char_pos, &mut plain);
    (job, links)
}

#[allow(clippy::too_many_arguments)]
fn append_styled_with_links(
    job: &mut LayoutJob,
    char_pos: &mut usize,
    links: &mut Vec<LinkSpan>,
    text: &str,
    font: egui::FontId,
    color: Color32,
    italics: bool,
    t: &Theme,
) {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    let mut plain = String::new();

    let flush_plain = |job: &mut LayoutJob, char_pos: &mut usize, plain: &mut String| {
        if !plain.is_empty() {
            *char_pos += plain.chars().count();
            job.append(
                plain,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color,
                    italics,
                    ..Default::default()
                },
            );
            plain.clear();
        }
    };

    while i < chars.len() {
        if chars[i] == '[' {
            if let Some((label_end, url_end)) = parse_link(&chars, i) {
                flush_plain(job, char_pos, &mut plain);
                let lbl: String = chars[i + 1..label_end].iter().collect();
                let url: String = chars[label_end + 2..url_end].iter().collect();
                let start = *char_pos;
                if !lbl.is_empty() {
                    *char_pos += lbl.chars().count();
                    job.append(
                        &lbl,
                        0.0,
                        TextFormat {
                            font_id: font.clone(),
                            color: t.accent_fg,
                            italics,
                            underline: Stroke::new(1.0, t.accent_fg),
                            ..Default::default()
                        },
                    );
                }
                if !url.trim().is_empty() {
                    links.push(LinkSpan {
                        char_start: start,
                        char_end: *char_pos,
                        url: url.trim().to_string(),
                    });
                }
                i = url_end + 1;
                continue;
            }
        }
        plain.push(chars[i]);
        i += 1;
    }
    flush_plain(job, char_pos, &mut plain);
}

fn starts_with(chars: &[char], at: usize, pat: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    if at + p.len() > chars.len() {
        return false;
    }
    chars[at..at + p.len()] == p[..]
}

fn find_seq(chars: &[char], from: usize, pat: &str) -> Option<usize> {
    let p: Vec<char> = pat.chars().collect();
    if p.is_empty() || from >= chars.len() {
        return None;
    }
    (from..=chars.len().saturating_sub(p.len())).find(|j| chars[*j..*j + p.len()] == p[..])
}

/// 返回（label 结束位置，url 结束位置）
fn parse_link(chars: &[char], at: usize) -> Option<(usize, usize)> {
    let mut i = at + 1;
    while i < chars.len() && chars[i] != ']' {
        if chars[i] == '\n' {
            return None;
        }
        i += 1;
    }
    if i >= chars.len() || i + 1 >= chars.len() || chars[i + 1] != '(' {
        return None;
    }
    let label_end = i;
    let mut j = i + 2;
    while j < chars.len() && chars[j] != ')' {
        j += 1;
    }
    if j >= chars.len() {
        return None;
    }
    Some((label_end, j))
}

/// 供外部测量文字宽度
pub fn text_width(p: &Painter, text: &str, font: &egui::FontId) -> f32 {
    p.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE)
        .size()
        .x
}

/// 超宽时截断并加省略号，返回（文本，宽度）
pub fn fit_text(p: &Painter, text: &str, font: &egui::FontId, max_w: f32) -> (String, f32) {
    let full = text_width(p, text, font);
    if full <= max_w {
        return (text.to_string(), full);
    }
    let ell = "…";
    let ell_w = text_width(p, ell, font);
    let mut out = String::new();
    let mut w = 0.0;
    for ch in text.chars() {
        let cw = text_width(p, &ch.to_string(), font);
        if w + cw + ell_w > max_w {
            break;
        }
        out.push(ch);
        w += cw;
    }
    out.push_str(ell);
    (out, w + ell_w)
}

/// 文字 + 截断，直接画到指定位置，返回占用宽度
pub fn draw_text(
    p: &Painter,
    pos: egui::Pos2,
    text: &str,
    font: &egui::FontId,
    color: Color32,
    max_w: f32,
) -> f32 {
    let (s, w) = fit_text(p, text, font, max_w);
    p.text(pos, Align2::LEFT_TOP, s, font.clone(), color);
    w
}

fn resolve_url(url: &str, repo_base: Option<(&str, &str, &str)>, is_img: bool) -> String {
    let u = url.trim();
    if u.is_empty()
        || u.starts_with("http://")
        || u.starts_with("https://")
        || u.starts_with("mailto:")
        || u.starts_with('#')
    {
        return u.to_string();
    }
    if let Some((owner, repo, branch)) = repo_base {
        let clean = u.trim_start_matches("./").trim_start_matches('/');
        if is_img {
            return format!("https://raw.githubusercontent.com/{owner}/{repo}/{branch}/{clean}");
        } else {
            return format!("https://github.com/{owner}/{repo}/blob/{branch}/{clean}");
        }
    }
    u.to_string()
}

fn strip_html_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let mut in_code = false;
    let mut in_comment = false;

    for line in text.split_inclusive('\n') {
        let tr = line.trim_start();
        if !in_comment && tr.starts_with("```") {
            in_code = !in_code;
            out.push_str(line);
            continue;
        }
        if in_code {
            out.push_str(line);
            continue;
        }

        let mut pos = 0usize;
        let bytes = line.as_bytes();
        while pos < bytes.len() {
            if in_comment {
                if let Some(rel) = line[pos..].find("-->") {
                    pos += rel + 3;
                    in_comment = false;
                } else {
                    pos = bytes.len();
                }
            } else if let Some(rel) = line[pos..].find("<!--") {
                out.push_str(&line[pos..pos + rel]);
                pos += rel + 4;
                in_comment = true;
            } else {
                out.push_str(&line[pos..]);
                pos = bytes.len();
            }
        }
        i += line.len();
    }
    let _ = i;
    out
}

fn is_center_open(low: &str) -> bool {
    (low.starts_with("<p") || low.starts_with("<div")) && low.contains("align=\"center\"")
        || (low.starts_with("<p") || low.starts_with("<div")) && low.contains("align='center'")
        || low.starts_with("<center")
}

fn is_container_close(low: &str) -> bool {
    low.starts_with("</p>") || low.starts_with("</div>") || low.starts_with("</center>")
}

fn is_pure_container_tag(trimmed: &str) -> bool {
    if !trimmed.starts_with('<') || !trimmed.ends_with('>') {
        return false;
    }
    if trimmed[1..].contains('<') {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    low.starts_with("<p")
        || low.starts_with("</p")
        || low.starts_with("<div")
        || low.starts_with("</div")
        || low.starts_with("<center")
        || low.starts_with("</center")
        || low.starts_with("<a ")
        || low == "</a>"
}

fn collect_until_tag(lines: &[&str], start: usize, close_tag: &str) -> (String, usize) {
    let mut buf = String::new();
    let mut j = start;
    while j < lines.len() {
        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(lines[j]);
        if lines[j].to_ascii_lowercase().contains(close_tag) {
            return (buf, j + 1);
        }
        j += 1;
    }
    (buf, lines.len())
}

fn collect_details_block(lines: &[&str], start: usize) -> (String, String, usize) {
    let (raw, next_idx) = collect_until_tag(lines, start, "</details>");
    let mut summary = "详细信息".to_string();
    let mut body_lines = Vec::new();
    for line in raw.lines() {
        let low = line.trim().to_ascii_lowercase();
        if low.starts_with("<details") || low.starts_with("</details") {
            continue;
        }
        if let Some(s) = extract_tag_inner(line, "summary") {
            let cleaned = html_inline_to_md(&s);
            if !cleaned.trim().is_empty() {
                summary = cleaned.trim().to_string();
            }
            continue;
        }
        body_lines.push(line);
    }
    (summary, body_lines.join("\n"), next_idx)
}

fn extract_tag_inner(s: &str, tag: &str) -> Option<String> {
    let low = s.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let st = low.find(&open)?;
    let gt = s[st..].find('>')? + st + 1;
    let en = low[gt..].find(&close)? + gt;
    Some(s[gt..en].to_string())
}

fn parse_html_heading(trimmed: &str) -> Option<(u8, bool, String)> {
    let low = trimmed.to_ascii_lowercase();
    if !low.starts_with("<h") {
        return None;
    }
    let lvl_ch = low.as_bytes().get(2).copied()?;
    if !(b'1'..=b'6').contains(&lvl_ch) {
        return None;
    }
    let lvl = lvl_ch - b'0';
    let gt = trimmed.find('>')?;
    let open_tag = &low[..gt];
    let centered = open_tag.contains("align=\"center\"") || open_tag.contains("align='center'");
    let close_pat = format!("</h{lvl}>");
    let close_idx = low.rfind(&close_pat)?;
    if close_idx <= gt {
        return None;
    }
    Some((lvl, centered, trimmed[gt + 1..close_idx].to_string()))
}

fn parse_attr(tag: &str, attr: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let mut search_from = 0usize;
    while let Some(rel) = low[search_from..].find(attr) {
        let pos = search_from + rel;
        let prev_ok = pos == 0
            || matches!(
                low.as_bytes()[pos - 1],
                b' ' | b'\t' | b'\n' | b'\r' | b'<'
            );
        let after = pos + attr.len();
        if prev_ok && after < tag.len() {
            let rest = tag[after..].trim_start();
            if let Some(val_part) = rest.strip_prefix('=') {
                let val_part = val_part.trim_start();
                if let Some(q) = val_part.chars().next().filter(|c| *c == '"' || *c == '\'') {
                    if let Some(end) = val_part[1..].find(q) {
                        return Some(val_part[1..1 + end].to_string());
                    }
                } else {
                    let end = val_part
                        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                        .unwrap_or(val_part.len());
                    return Some(val_part[..end].to_string());
                }
            }
        }
        search_from = after;
    }
    None
}

fn parse_dim(tag: &str, attr: &str) -> Option<ImgDim> {
    let raw = parse_attr(tag, attr)?;
    let s = raw.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let val = pct.trim().parse::<f32>().ok()?;
        if val > 0.0 {
            return Some(ImgDim::Percent((val / 100.0).clamp(0.05, 1.0)));
        }
        return None;
    }
    let num: String = s
        .trim_end_matches("px")
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num.parse::<f32>().ok().filter(|v| *v > 0.0).map(ImgDim::Px)
}

fn is_cjk_char(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0x3000..=0x303F | 0xFF00..=0xFFEF)
}

fn ends_cjk(s: &str) -> bool {
    s.chars().last().map(is_cjk_char).unwrap_or(false)
}

fn starts_cjk(s: &str) -> bool {
    s.chars().next().map(is_cjk_char).unwrap_or(false)
}

fn is_plain_continuation_line(trimmed: &str, next_line: Option<&str>) -> bool {
    if trimmed.is_empty() {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    if trimmed.starts_with("```")
        || trimmed.starts_with("---")
        || trimmed.starts_with("***")
        || trimmed.starts_with("___")
        || trimmed.starts_with('>')
        || low.starts_with("<details")
        || low.contains("<picture")
        || low == "<hr>"
        || low == "<hr/>"
        || low == "<hr />"
        || low.contains("<br")
        || is_center_open(&low)
        || is_container_close(&low)
        || is_pure_container_tag(trimmed)
        || parse_html_heading(trimmed).is_some()
        || try_parse_image_only_line(trimmed).is_some()
    {
        return false;
    }
    if trimmed.contains('|') && next_line.map(is_table_separator).unwrap_or(false) {
        return false;
    }
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) {
        let next_ch = trimmed[hashes..].chars().next();
        if next_ch == Some(' ') || next_ch.map(|c| c != '#' && !c.is_ascii_digit()).unwrap_or(false) {
            return false;
        }
    }
    if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
        return false;
    }
    let digits_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if digits_len > 0 && trimmed[digits_len..].starts_with(". ") {
        return false;
    }
    true
}

fn parse_picture_block(block: &str, dark: bool) -> Option<ImgItem> {
    let mut dark_src = None;
    let mut light_src = None;
    let mut fallback_src = None;
    let mut alt = String::new();
    let mut width = None;
    let mut height = None;
    let mut href = None;

    let mut i = 0usize;
    while let Some(rel_lt) = block[i..].find('<') {
        let lt = i + rel_lt;
        let Some(rel_gt) = block[lt..].find('>') else {
            break;
        };
        let tag = &block[lt..=lt + rel_gt];
        let low = tag.to_ascii_lowercase();
        if low.starts_with("<a ") {
            if href.is_none() {
                href = parse_attr(tag, "href");
            }
        } else if low.starts_with("<source") {
            let media = parse_attr(tag, "media").unwrap_or_default().to_ascii_lowercase();
            let srcset = parse_attr(tag, "srcset");
            if let Some(ss) = srcset {
                let first_url = ss.split(',').next().unwrap_or("").split_whitespace().next().unwrap_or("").to_string();
                if !first_url.is_empty() {
                    if media.contains("dark") {
                        dark_src = Some(first_url);
                    } else if media.contains("light") {
                        light_src = Some(first_url);
                    } else if fallback_src.is_none() {
                        fallback_src = Some(first_url);
                    }
                }
            }
        } else if low.starts_with("<img") {
            if let Some(s) = parse_attr(tag, "src") {
                fallback_src = Some(s);
            }
            if let Some(a) = parse_attr(tag, "alt") {
                alt = a;
            }
            width = parse_dim(tag, "width");
            height = parse_dim(tag, "height");
        }
        i = lt + rel_gt + 1;
    }

    let chosen = if dark {
        dark_src.or(fallback_src).or(light_src)
    } else {
        light_src.or(fallback_src).or(dark_src)
    }?;

    Some(ImgItem {
        src: chosen,
        alt,
        href,
        width,
        height,
    })
}

fn try_parse_image_only_line(line: &str) -> Option<Vec<ImgItem>> {
    let mut out = Vec::new();
    let mut rest = line.trim();
    if rest.is_empty() {
        return None;
    }

    while !rest.is_empty() {
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }

        // 1. Markdown [![alt](img)](href)
        if rest.starts_with("[![") {
            let chars: Vec<char> = rest.chars().collect();
            if let Some((alt_end, img_end)) = parse_link(&chars, 2) {
                let after_img: String = chars[img_end + 1..].iter().collect();
                if after_img.starts_with("](") {
                    let sub_chars: Vec<char> = after_img.chars().collect();
                    if let Some((_dummy, link_end)) = parse_link(&sub_chars, 0) {
                        let alt: String = chars[3..alt_end].iter().collect();
                        let src: String = chars[alt_end + 2..img_end].iter().collect();
                        let href: String = sub_chars[2..link_end].iter().collect();
                        out.push(ImgItem {
                            src,
                            alt,
                            href: Some(href),
                            width: None,
                            height: None,
                        });
                        let consumed: String = sub_chars[..=link_end].iter().collect();
                        let prefix_len = rest.len() - after_img.len() + consumed.len();
                        rest = &rest[prefix_len..];
                        continue;
                    }
                }
            }
            return None;
        }

        // 2. Markdown ![alt](img)
        if rest.starts_with("![") {
            let chars: Vec<char> = rest.chars().collect();
            if let Some((alt_end, img_end)) = parse_link(&chars, 1) {
                let alt: String = chars[2..alt_end].iter().collect();
                let src: String = chars[alt_end + 2..img_end].iter().collect();
                let consumed: String = chars[..=img_end].iter().collect();
                out.push(ImgItem {
                    src,
                    alt,
                    href: None,
                    width: None,
                    height: None,
                });
                rest = &rest[consumed.len()..];
                continue;
            }
            return None;
        }

        // 3. HTML <a href="..."><img ...></a> 或 <img ...> 或 <br>
        if rest.starts_with('<') {
            let Some(gt) = rest.find('>') else {
                return None;
            };
            let tag = &rest[..=gt];
            let low = tag.to_ascii_lowercase();
            if low.starts_with("<br") || low.starts_with("<p") || low.starts_with("</p") || low.starts_with("<div") || low.starts_with("</div") {
                rest = &rest[gt + 1..];
                continue;
            }
            if low.starts_with("<img") {
                if let Some(src) = parse_attr(tag, "src") {
                    out.push(ImgItem {
                        src,
                        alt: parse_attr(tag, "alt").unwrap_or_default(),
                        href: None,
                        width: parse_dim(tag, "width"),
                        height: parse_dim(tag, "height"),
                    });
                    rest = &rest[gt + 1..];
                    continue;
                }
                return None;
            }
            if low.starts_with("<a ") {
                let href = parse_attr(tag, "href");
                let after_a = rest[gt + 1..].trim_start();
                if let Some(close_a) = after_a.to_ascii_lowercase().find("</a>") {
                    let inner = after_a[..close_a].trim();
                    if inner.to_ascii_lowercase().starts_with("<img") {
                        if let Some(igt) = inner.find('>') {
                            let img_tag = &inner[..=igt];
                            if let Some(src) = parse_attr(img_tag, "src") {
                                out.push(ImgItem {
                                    src,
                                    alt: parse_attr(img_tag, "alt").unwrap_or_default(),
                                    href,
                                    width: parse_dim(img_tag, "width"),
                                    height: parse_dim(img_tag, "height"),
                                });
                                rest = &after_a[close_a + 4..];
                                continue;
                            }
                        }
                    }
                }
                return None;
            }
            return None;
        }

        return None;
    }

    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn render_image_row(
    ui: &mut Ui,
    items: &[ImgItem],
    centered: bool,
    t: &Theme,
    ctx: &mut MdContext<'_>,
) {
    enum Prepared<'a> {
        Img {
            tex: egui::TextureHandle,
            disp: egui::Vec2,
            href: Option<String>,
            alt: &'a str,
        },
        Pill {
            label: String,
            href: Option<String>,
            w: f32,
        },
    }

    let avail_w = ui.available_width().max(60.0);
    let max_h = 840.0;
    let gap = 6.0;

    let mut prepared: Vec<Prepared<'_>> = Vec::with_capacity(items.len());
    for item in items {
        let full_src = resolve_url(&item.src, ctx.repo_base, true);
        let full_href = item
            .href
            .as_deref()
            .map(|h| resolve_url(h, ctx.repo_base, false));
        let state = ctx
            .images
            .as_mut()
            .map(|store| store.get_or_load(ui.ctx(), &full_src))
            .unwrap_or(ImgRef::Failed);

        match state {
            ImgRef::Ready { tex, size } => {
                let [nw, nh] = size;
                let w_val = item.width.map(|d| match d {
                    ImgDim::Px(px) => px,
                    ImgDim::Percent(p) => avail_w * p,
                });
                let h_val = item.height.map(|d| match d {
                    ImgDim::Px(px) => px,
                    ImgDim::Percent(p) => max_h * p,
                });
                let (mut w, mut h) = match (w_val, h_val) {
                    (Some(w), Some(h)) => (w, h),
                    (Some(w), None) => (w, nh * (w / nw.max(1.0))),
                    (None, Some(h)) => (nw * (h / nh.max(1.0)), h),
                    (None, None) => (nw, nh),
                };
                if w > avail_w {
                    let s = avail_w / w.max(1.0);
                    w *= s;
                    h *= s;
                }
                if h > max_h {
                    let s = max_h / h.max(1.0);
                    w *= s;
                    h *= s;
                }
                prepared.push(Prepared::Img {
                    tex,
                    disp: vec2(w.max(1.0), h.max(1.0)),
                    href: full_href,
                    alt: &item.alt,
                });
            }
            ImgRef::Loading => {
                let label = if item.alt.trim().is_empty() {
                    "[加载图片…]".to_string()
                } else {
                    format!("[{}…]", item.alt.trim())
                };
                let w = md_pill_width(ui, &label).min(240.0).min(avail_w);
                prepared.push(Prepared::Pill {
                    label,
                    href: full_href,
                    w,
                });
            }
            ImgRef::Failed => {
                let label = if item.alt.trim().is_empty() {
                    "[图片]".to_string()
                } else {
                    format!("[{}]", item.alt.trim())
                };
                let w = md_pill_width(ui, &label).min(240.0).min(avail_w);
                prepared.push(Prepared::Pill {
                    label,
                    href: full_href,
                    w,
                });
            }
        }
    }

    // 按可用宽度折行，居中时每行前补齐水平留白实现真居中
    let item_w = |p: &Prepared<'_>| -> f32 {
        match p {
            Prepared::Img { disp, .. } => disp.x,
            Prepared::Pill { w, .. } => *w,
        }
    };
    let mut rows: Vec<(Vec<usize>, f32)> = Vec::new();
    let mut cur_row = Vec::new();
    let mut cur_w = 0.0f32;
    for (idx, p) in prepared.iter().enumerate() {
        let w = item_w(p);
        let add = if cur_row.is_empty() { w } else { gap + w };
        if !cur_row.is_empty() && cur_w + add > avail_w {
            rows.push((cur_row, cur_w));
            cur_row = vec![idx];
            cur_w = w;
        } else {
            cur_row.push(idx);
            cur_w += add;
        }
    }
    if !cur_row.is_empty() {
        rows.push((cur_row, cur_w));
    }

    for (row_indices, row_w) in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            if centered {
                let pad = ((avail_w - row_w) * 0.5).max(0.0);
                if pad > 0.5 {
                    ui.add_space(pad);
                }
            }
            for idx in row_indices {
                match &prepared[idx] {
                    Prepared::Img {
                        tex,
                        disp,
                        href,
                        alt,
                    } => {
                        let (rect, resp) = ui.allocate_exact_size(
                            *disp,
                            if href.is_some() {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        egui::Image::new((tex.id(), *disp))
                            .corner_radius(CornerRadius::same(3))
                            .paint_at(ui, rect);
                        if let Some(link) = href {
                            if resp.hovered() {
                                ui.painter().rect_stroke(
                                    rect.expand(1.0),
                                    CornerRadius::same(4),
                                    Stroke::new(1.2, t.accent_fg),
                                    StrokeKind::Outside,
                                );
                            }
                            if resp.clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(link.clone()));
                            }
                            resp.on_hover_text(if alt.is_empty() {
                                link.as_str()
                            } else {
                                *alt
                            });
                        } else if !alt.is_empty() {
                            resp.on_hover_text(*alt);
                        }
                    }
                    Prepared::Pill { label, href, w } => {
                        draw_img_pill(ui, label, href.as_deref(), *w, t);
                    }
                }
            }
        });
        ui.add_space(4.0);
    }
}

fn draw_img_pill(ui: &mut Ui, label: &str, href: Option<&str>, w: f32, t: &Theme) {
    let (rect, resp) = ui.allocate_exact_size(
        vec2(w, 22.0),
        if href.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter_at(rect);
    let bg = if resp.hovered() && href.is_some() {
        t.btn_bg_hover
    } else {
        t.bg_muted
    };
    p.rect_filled(rect, CornerRadius::same(4), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(1.0, if resp.hovered() && href.is_some() { t.accent_fg } else { t.border_muted }),
        StrokeKind::Inside,
    );
    let col = if href.is_some() {
        t.accent_fg
    } else {
        t.fg_muted
    };
    draw_text(
        &p,
        pos2(rect.left() + 8.0, rect.top() + 4.0),
        label,
        &prop(11.5),
        col,
        rect.width() - 16.0,
    );
    if let Some(link) = href {
        if resp.clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab(link.to_string()));
        }
        resp.on_hover_text(link);
    }
}

fn md_pill_width(ui: &Ui, label: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(label.to_string(), prop(11.5), Color32::WHITE)
        .size()
        .x
        + 16.0
}

/// 把内联 HTML（<b>/<i>/<code>/<s>/<a href>/<br>）转为 markdown-lite，并剥离未知 HTML 标签
fn html_inline_to_md(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let len = s.len();

    while i < len {
        if s.as_bytes()[i] == b'<' {
            if let Some(rel_gt) = s[i..].find('>') {
                let tag = &s[i..=i + rel_gt];
                let low = tag.to_ascii_lowercase();
                if low == "<b>" || low == "<strong>" || low == "</b>" || low == "</strong>" {
                    out.push_str("**");
                    i += rel_gt + 1;
                    continue;
                }
                if low == "<i>" || low == "<em>" || low == "</i>" || low == "</em>" {
                    out.push('*');
                    i += rel_gt + 1;
                    continue;
                }
                if low == "<code>" || low == "</code>" {
                    out.push('`');
                    i += rel_gt + 1;
                    continue;
                }
                if low == "<s>" || low == "<del>" || low == "</s>" || low == "</del>" {
                    out.push_str("~~");
                    i += rel_gt + 1;
                    continue;
                }
                if low.starts_with("<br") {
                    out.push('\n');
                    i += rel_gt + 1;
                    continue;
                }
                if low.starts_with("<a ") {
                    let href = parse_attr(tag, "href").unwrap_or_default();
                    let after = &s[i + rel_gt + 1..];
                    if let Some(close_rel) = after.to_ascii_lowercase().find("</a>") {
                        let inner = html_inline_to_md(&after[..close_rel]);
                        if !href.is_empty() && !inner.trim().is_empty() {
                            out.push('[');
                            out.push_str(inner.trim());
                            out.push_str("](");
                            out.push_str(&href);
                            out.push(')');
                        } else {
                            out.push_str(&inner);
                        }
                        i = i + rel_gt + 1 + close_rel + 4;
                        continue;
                    }
                }
                // 其余未知 HTML 标签（如 <p ...>, </p>, <sup>, <sub>, <span>）直接剥离，保留正文
                let next_b = tag.as_bytes().get(1).copied().unwrap_or(0);
                if next_b.is_ascii_alphabetic() || next_b == b'/' {
                    i += rel_gt + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    decode_html_entities(&out)
}

fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_img_dim_percent_and_px() {
        assert_eq!(
            parse_dim(r#"<img width="100%" src="a.png">"#, "width"),
            Some(ImgDim::Percent(1.0))
        );
        assert_eq!(
            parse_dim(r#"<img width="50%" src="a.png">"#, "width"),
            Some(ImgDim::Percent(0.5))
        );
        assert_eq!(
            parse_dim(r#"<img width="128" src="a.png">"#, "width"),
            Some(ImgDim::Px(128.0))
        );
    }
}
