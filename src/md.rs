//! markdown-lite 渲染：issue / PR 正文与评论够用，不引第三方 markdown 库。
//!
//! 支持：标题、围栏代码块、行内代码、粗体、链接、裸链接、引用、列表（含任务列表）、
//! 分割线、HTML 注释。GitHub 评论里单换行即换行，这里按行渲染，与之一致。

use crate::theme::{bold, mono, prop, Theme};
use eframe::egui::{
    self, text::LayoutJob, vec2, Align2, Color32, CornerRadius, Painter, Rect, Sense, Stroke,
    StrokeKind, TextFormat, Ui,
};

pub fn render(ui: &mut Ui, text: &str, t: &Theme) {
    if text.trim().is_empty() {
        ui.add_space(2.0);
        return;
    }

    let mut in_code = false;
    let mut buf = String::new();

    for line in text.lines() {
        let trimmed = line.trim_start();

        if trimmed.starts_with("```") {
            if in_code {
                code_block(ui, &buf, t);
                buf.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            buf.push_str(line);
            buf.push('\n');
            continue;
        }

        if trimmed.starts_with("<!--") {
            continue;
        }
        if trimmed.is_empty() {
            ui.add_space(8.0);
            continue;
        }
        if trimmed.starts_with("---") || trimmed.starts_with("***") || trimmed.starts_with("___") {
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter()
                .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, t.border_muted));
            ui.add_space(6.0);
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
            continue;
        }

        // 引用
        if let Some(rest) = trimmed.strip_prefix('>') {
            let rest = rest.trim_start();
            let (rect, galley) = measure_paragraph(ui, rest, prop(14.0), t, 14.0, t.fg_muted);
            let p = ui.painter_at(rect.expand(2.0));
            p.rect_filled(
                Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
                1.0,
                t.border_emphasis,
            );
            p.galley(rect.min + vec2(14.0, 0.0), galley, t.fg_muted);
            ui.add_space(4.0);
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
            continue;
        }
        if let Some((num, rest)) = ordered {
            list_item(ui, rest, &format!("{num}."), t);
            continue;
        }

        paragraph(ui, trimmed, prop(14.0), t, 0.0, t.fg_default);
    }

    if in_code && !buf.is_empty() {
        code_block(ui, &buf, t);
    }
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
    let (rect, galley) = measure_paragraph(ui, body, prop(14.0), t, indent, t.fg_default);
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

    p.galley(rect.min + vec2(indent, 0.0), galley, t.fg_default);
    ui.add_space(2.0);
}

/// 排版并占位，返回（矩形，galley）
fn measure_paragraph(
    ui: &mut Ui,
    text: &str,
    font: egui::FontId,
    t: &Theme,
    indent: f32,
    color: Color32,
) -> (Rect, std::sync::Arc<egui::Galley>) {
    let job = inline_job(text, &font, t, (ui.available_width() - indent).max(40.0), color);
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    (rect, galley)
}

fn paragraph(ui: &mut Ui, text: &str, font: egui::FontId, t: &Theme, indent: f32, color: Color32) {
    let (rect, galley) = measure_paragraph(ui, text, font, t, indent, color);
    ui.painter_at(rect)
        .galley(rect.min + vec2(indent, 0.0), galley, color);
}

fn code_block(ui: &mut Ui, code: &str, t: &Theme) {
    let pad = 10.0;
    let mut job = LayoutJob::default();
    job.wrap.max_width = (ui.available_width() - pad * 2.0).max(40.0);
    job.append(
        code.trim_end(),
        0.0,
        TextFormat {
            font_id: mono(12.5),
            color: t.fg_default,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let size = galley.size() + vec2(pad * 2.0, pad * 2.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(6), t.bg_inset);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, t.border_muted),
        StrokeKind::Middle,
    );
    p.galley(rect.min + vec2(pad, pad), galley, t.fg_default);
    ui.add_space(6.0);
}

/// 行内解析：`code` / **bold** / [text](url) / 裸链接
fn inline_job(text: &str, font: &egui::FontId, t: &Theme, max_w: f32, color: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = max_w;

    let size = font.size;
    let chars: Vec<char> = text.chars().collect();
    let mut plain = String::new();
    let mut i = 0usize;

    let flush = |job: &mut LayoutJob, plain: &mut String| {
        if !plain.is_empty() {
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
                flush(&mut job, &mut plain);
                let s: String = chars[i + 1..end].iter().collect();
                job.append(
                    &s,
                    0.0,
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

        // 粗体
        if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(end) = find_seq(&chars, i + 2, "**") {
                flush(&mut job, &mut plain);
                let s: String = chars[i + 2..end].iter().collect();
                job.append(
                    &s,
                    0.0,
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

        // [text](url)
        if chars[i] == '[' {
            if let Some((label_end, url_end)) = parse_link(&chars, i) {
                flush(&mut job, &mut plain);
                let s: String = chars[i + 1..label_end].iter().collect();
                job.append(
                    &s,
                    0.0,
                    TextFormat {
                        font_id: font.clone(),
                        color: t.accent_fg,
                        underline: Stroke::new(1.0, t.accent_fg),
                        ..Default::default()
                    },
                );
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
            flush(&mut job, &mut plain);
            let s: String = chars[i..j].iter().collect();
            job.append(
                &s,
                0.0,
                TextFormat {
                    font_id: font.clone(),
                    color: t.accent_fg,
                    underline: Stroke::new(1.0, t.accent_fg),
                    ..Default::default()
                },
            );
            i = j;
            continue;
        }

        plain.push(chars[i]);
        i += 1;
    }

    flush(&mut job, &mut plain);
    job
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
