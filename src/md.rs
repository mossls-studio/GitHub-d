//! markdown-lite 渲染：issue / PR 正文与评论够用，不引第三方 markdown 库。
//!
//! 支持：标题、围栏代码块（含语言标签、复制、轻量着色）、GFM 表格、行内代码、
//! 粗体、斜体、删除线、可点击链接与图片占位、裸链接、引用、列表（含任务列表）、
//! 分割线、HTML 注释。GitHub 评论里单换行即换行，这里按行渲染，与之一致。

use crate::theme::{bold, mono, prop, Theme};
use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect,
    Response, Sense, Stroke, StrokeKind, TextFormat, Ui,
};

struct LinkSpan {
    char_start: usize,
    char_end: usize,
    url: String,
}

pub fn render(ui: &mut Ui, text: &str, t: &Theme) {
    if text.trim().is_empty() {
        ui.add_space(2.0);
        return;
    }

    let lines: Vec<&str> = text.lines().collect();
    let mut idx = 0usize;
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut buf = String::new();

    while idx < lines.len() {
        let line = lines[idx];
        let trimmed = line.trim_start();

        if trimmed.starts_with("```") {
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

        if trimmed.starts_with("<!--") {
            idx += 1;
            continue;
        }
        if trimmed.is_empty() {
            ui.add_space(8.0);
            idx += 1;
            continue;
        }
        if trimmed.starts_with("---") || trimmed.starts_with("***") || trimmed.starts_with("___") {
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.border_muted));
            ui.add_space(6.0);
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

        // 标题
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if hashes > 0 && hashes <= 6 && trimmed.chars().nth(hashes) == Some(' ') {
            let body = trimmed[hashes + 1..].trim();
            let size = match hashes {
                1 => 20.0,
                2 => 16.0,
                _ => 14.0,
            };
            paragraph(ui, body, bold(size), t, 0.0, t.fg_default);
            ui.add_space(2.0);
            idx += 1;
            continue;
        }

        // 引用
        if let Some(rest) = trimmed.strip_prefix('>') {
            let rest = rest.trim_start();
            let (rect, resp, galley, links) =
                measure_paragraph(ui, rest, prop(14.0), t, 14.0, t.fg_muted);
            let p = ui.painter_at(rect.expand(2.0));
            p.rect_filled(
                Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                1.0,
                t.border_emphasis,
            );
            let origin = rect.min + vec2(14.0, 0.0);
            p.galley(origin, galley.clone(), t.fg_muted);
            handle_link_interaction(ui, &resp, &galley, origin, &links);
            ui.add_space(4.0);
            idx += 1;
            continue;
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
            list_item(ui, rest, "•", t);
            idx += 1;
            continue;
        }
        if let Some((num, rest)) = ordered {
            list_item(ui, rest, &format!("{num}."), t);
            idx += 1;
            continue;
        }

        paragraph(ui, trimmed, prop(14.0), t, 0.0, t.fg_default);
        idx += 1;
    }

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
        let mut galleys = Vec::with_capacity(cols);
        let mut row_h: f32 = 24.0;
        let font = if is_header { bold(13.0) } else { prop(13.0) };
        for c in 0..cols {
            let txt = cells.get(c).map(|s| s.as_str()).unwrap_or("");
            let (job, links) =
                inline_job(txt, &font, t, (col_w - pad_x * 2.0).max(24.0), t.fg_default);
            let g = ui.painter().layout_job(job);
            row_h = row_h.max(g.size().y + pad_y * 2.0);
            galleys.push((g, links));
        }

        let (rect, resp) = ui.allocate_exact_size(vec2(total_w, row_h), Sense::click());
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

        for (c, (g, links)) in galleys.into_iter().enumerate() {
            let cell_x = rect.min.x + c as f32 * col_w;
            if c > 0 {
                p.vline(cell_x, rect.y_range(), Stroke::new(1.0, t.border_muted));
            }
            let origin = pos2(cell_x + pad_x, rect.min.y + pad_y);
            p.galley(origin, g.clone(), t.fg_default);
            handle_link_interaction(ui, &resp, &g, origin, &links);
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

    let indent = 20.0;
    let (rect, resp, galley, links) =
        measure_paragraph(ui, body, prop(14.0), t, indent, t.fg_default);
    let p = ui.painter_at(rect);
    let mc = rect.min + vec2(6.0, 8.0);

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

    let origin = rect.min + vec2(indent, 0.0);
    p.galley(origin, galley.clone(), t.fg_default);
    handle_link_interaction(ui, &resp, &galley, origin, &links);
    ui.add_space(2.0);
}

/// 排版并占位，返回（矩形，交互响应，galley，链接区间）
fn measure_paragraph(
    ui: &mut Ui,
    text: &str,
    font: egui::FontId,
    t: &Theme,
    indent: f32,
    color: Color32,
) -> (
    Rect,
    Response,
    std::sync::Arc<egui::Galley>,
    Vec<LinkSpan>,
) {
    let (job, links) = inline_job(
        text,
        &font,
        t,
        (ui.available_width() - indent).max(40.0),
        color,
    );
    let galley = ui.painter().layout_job(job);
    let sense = if links.is_empty() {
        Sense::hover()
    } else {
        Sense::click()
    };
    let (rect, resp) = ui.allocate_exact_size(
        vec2(galley.size().x + indent, galley.size().y),
        sense,
    );
    (rect, resp, galley, links)
}

fn handle_link_interaction(
    ui: &Ui,
    resp: &Response,
    galley: &egui::Galley,
    origin: Pos2,
    links: &[LinkSpan],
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
    if let Some(hit) = links
        .iter()
        .find(|l| {
            idx >= egui::text::CharIndex(l.char_start)
                && idx < egui::text::CharIndex(l.char_end)
        })
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            ui.ctx()
                .open_url(egui::OpenUrl::new_tab(hit.url.clone()));
        }
    }
}

fn paragraph(ui: &mut Ui, text: &str, font: egui::FontId, t: &Theme, indent: f32, color: Color32) {
    let (rect, resp, galley, links) = measure_paragraph(ui, text, font, t, indent, color);
    let origin = rect.min + vec2(indent, 0.0);
    ui.painter_at(rect).galley(origin, galley.clone(), color);
    handle_link_interaction(ui, &resp, &galley, origin, &links);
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

fn code_block(ui: &mut Ui, code: &str, lang: &str, t: &Theme) {
    let pad = 10.0;
    let header_h = 22.0;
    let avail_w = ui.available_width().max(80.0);
    let job = highlight_code(code, (avail_w - pad * 2.0).max(40.0), t);
    let galley = ui.painter().layout_job(job);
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
        StrokeKind::Middle,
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
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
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

    p.galley(pos2(rect.min.x + pad, header_bottom + pad * 0.8), galley, t.fg_default);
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

        // 粗体 **text**
        if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(end) = find_seq(&chars, i + 2, "**") {
                flush(&mut job, &mut char_pos, &mut plain);
                let s: String = chars[i + 2..end].iter().collect();
                append_fmt(
                    &mut job,
                    &mut char_pos,
                    &s,
                    TextFormat {
                        font_id: bold(size),
                        color: t.fg_default,
                        ..Default::default()
                    },
                );
                i = end + 2;
                continue;
            }
        }

        // 斜体 *text*
        if chars[i] == '*' && !(i + 1 < chars.len() && chars[i + 1] == '*') {
            if let Some(end) = (i + 1..chars.len()).find(|j| chars[*j] == '*') {
                if end > i + 1 {
                    flush(&mut job, &mut char_pos, &mut plain);
                    let s: String = chars[i + 1..end].iter().collect();
                    append_fmt(
                        &mut job,
                        &mut char_pos,
                        &s,
                        TextFormat {
                            font_id: font.clone(),
                            color,
                            italics: true,
                            ..Default::default()
                        },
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
