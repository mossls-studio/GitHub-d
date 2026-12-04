use eframe::egui;
use egui::text::{LayoutJob, TextFormat};
use egui::Color32;
use std::sync::Arc;

const BG: Color32 = Color32::from_rgb(0x1e, 0x1f, 0x22);
const FG: Color32 = Color32::from_rgb(0xbc, 0xbe, 0xc4);
const GUTTER: Color32 = Color32::from_rgb(0x2b, 0x2d, 0x30);
const LN: Color32 = Color32::from_rgb(0x5a, 0x5f, 0x66);
const ADD_BG: Color32 = Color32::from_rgb(0x1d, 0x2f, 0x1d);
const DEL_BG: Color32 = Color32::from_rgb(0x3a, 0x1d, 0x1d);
const KW: Color32 = Color32::from_rgb(0xcf, 0x8e, 0x6d);
const STR: Color32 = Color32::from_rgb(0x6a, 0xab, 0x73);
const COM: Color32 = Color32::from_rgb(0x7a, 0x7e, 0x85);
const NUM: Color32 = Color32::from_rgb(0x2a, 0xac, 0xb8);
const FNT: Color32 = Color32::from_rgb(0x56, 0xa8, 0xf5);

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Ctx,
    Add,
    Del,
}

struct Line {
    kind: Kind,
    ln: Option<u32>,
    text: String,
}

fn data() -> Vec<Line> {
    let rows: &[(Kind, Option<u32>, &str)] = &[
        (Kind::Ctx, Some(41), "impl Renderer {"),
        (Kind::Ctx, Some(42), "    pub fn draw(&mut self, frame: &Frame) -> Result<()> {"),
        (Kind::Del, Some(43), "        let batch = self.build_batch(frame);"),
        (Kind::Del, Some(44), "        self.submit(batch);"),
        (Kind::Add, Some(43), "        // 每帧只重建脏节点，避免整树重算"),
        (Kind::Add, Some(44), "        let dirty = self.track_dirty(frame);"),
        (Kind::Add, Some(45), "        if dirty.is_empty() {"),
        (Kind::Add, Some(46), "            return Ok(());"),
        (Kind::Add, Some(47), "        }"),
        (Kind::Add, Some(48), "        let batch = self.build_batch(&dirty);"),
        (Kind::Add, Some(49), "        self.submit(batch)?;"),
        (Kind::Add, Some(50), "        self.frame_id += 1;"),
        (Kind::Ctx, Some(51), "        Ok(())"),
        (Kind::Ctx, Some(52), "    }"),
        (Kind::Ctx, None, ""),
        (Kind::Ctx, Some(54), "    fn track_dirty(&self, frame: &Frame) -> Vec<NodeId> {"),
        (Kind::Del, Some(49), "        frame.nodes.iter().map(|n| n.id).collect()"),
        (Kind::Add, Some(55), "        frame.nodes"),
        (Kind::Add, Some(56), "            .iter()"),
        (Kind::Add, Some(57), "            .filter(|n| n.dirty)   // 只保留脏节点"),
        (Kind::Add, Some(58), "            .map(|n| n.id)"),
        (Kind::Add, Some(59), "            .collect()"),
        (Kind::Ctx, Some(60), "    }"),
        (Kind::Ctx, None, ""),
        (Kind::Ctx, Some(62), "    /// 提交绘制批次。「100% 完成」的注释也要能被看见。"),
        (Kind::Ctx, Some(63), "    fn submit(&mut self, batch: Batch) -> Result<()> {"),
        (Kind::Ctx, Some(64), "        let bytes = batch.encode()?;"),
        (Kind::Ctx, Some(65), "        self.gpu.upload(&bytes)?;"),
        (Kind::Ctx, Some(66), "        self.swapchain.present();"),
        (Kind::Ctx, Some(67), "        Ok(())"),
        (Kind::Ctx, Some(68), "    }"),
        (Kind::Ctx, Some(69), "}"),
    ];
    rows.iter()
        .map(|(k, n, t)| Line { kind: *k, ln: *n, text: t.to_string() })
        .collect()
}

fn is_kw(w: &str) -> bool {
    matches!(
        w,
        "impl" | "pub" | "fn" | "let" | "mut" | "self" | "Self" | "return" | "if" | "else"
            | "for" | "match" | "use" | "struct" | "enum" | "true" | "false" | "Ok" | "Err"
            | "None" | "Some"
    )
}

fn is_ty(w: &str) -> bool {
    matches!(w, "Renderer" | "Frame" | "Batch" | "NodeId" | "Result" | "Vec")
}

/// 按字符扫描着色：注释 / 字符串 / 数字 / 关键字 / 类型
fn build_job(text: &str, font: &egui::FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let chars: Vec<char> = text.chars().collect();
    let fmt = |c: Color32, italics: bool| TextFormat {
        font_id: font.clone(),
        color: c,
        italics,
        ..Default::default()
    };
    let mut i = 0usize;

    while i < chars.len() {
        // 注释
        if chars[i] == '/' && i + 1 < chars.len() && chars[i + 1] == '/' {
            let s: String = chars[i..].iter().collect();
            job.append(&s, 0.0, fmt(COM, true));
            break;
        }
        // 字符串
        if chars[i] == '"' {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '"' {
                if chars[j] == '\\' {
                    j += 1;
                }
                j += 1;
            }
            let end = (j + 1).min(chars.len());
            let s: String = chars[i..end].iter().collect();
            job.append(&s, 0.0, fmt(STR, false));
            i = end;
            continue;
        }
        // 数字
        if chars[i].is_ascii_digit() {
            let mut j = i;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == '.') {
                j += 1;
            }
            let s: String = chars[i..j].iter().collect();
            job.append(&s, 0.0, fmt(NUM, false));
            i = j;
            continue;
        }
        // 标识符
        if chars[i].is_alphanumeric() || chars[i] == '_' {
            let mut j = i;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            let w: String = chars[i..j].iter().collect();
            let color = if is_kw(&w) {
                KW
            } else if is_ty(&w) {
                FNT
            } else {
                FG
            };
            job.append(&w, 0.0, fmt(color, false));
            i = j;
            continue;
        }
        job.append(&chars[i].to_string(), 0.0, fmt(FG, false));
        i += 1;
    }
    job
}

struct Demo {
    lines: Vec<Line>,
}

impl eframe::App for Demo {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // 整窗底色
        ui.painter().rect_filled(ui.max_rect(), 0.0, BG);

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(
                egui::RichText::new("src/render.rs")
                    .color(Color32::from_rgb(0xdf, 0xe1, 0xe5))
                    .font(egui::FontId::proportional(14.0)),
            );
            ui.label(
                egui::RichText::new("+12 −9")
                    .color(Color32::from_rgb(0x8a, 0x8f, 0x98))
                    .font(egui::FontId::proportional(12.0)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new("egui 方案 · 图集字形 + 整像素吸附")
                        .color(Color32::from_rgb(0x8a, 0x8f, 0x98))
                        .font(egui::FontId::proportional(12.0)),
                );
            });
        });
        ui.add_space(8.0);
        let top = ui.cursor().top();
        let xr = ui.available_rect_before_wrap().x_range();
        ui.painter()
            .hline(xr, top, egui::Stroke::new(1.0, Color32::from_rgb(0x30, 0x32, 0x36)));
        ui.add_space(6.0);

        let font = egui::FontId::monospace(13.0);
        let row_h = 21.0;
        let gutter_w = 46.0;
        let mark_w = 18.0;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for line in &self.lines {
                    let full_w = ui.available_width();
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(full_w, row_h), egui::Sense::hover());

                    let job = build_job(&line.text, &font);
                    let galley = ui.painter().layout_job(job);

                    let painter = ui.painter();
                    if line.kind != Kind::Ctx {
                        let bg = if line.kind == Kind::Add { ADD_BG } else { DEL_BG };
                        painter.rect_filled(rect, 0.0, bg);
                    }
                    painter.rect_filled(
                        egui::Rect::from_min_size(rect.min, egui::vec2(gutter_w, row_h)),
                        0.0,
                        GUTTER,
                    );
                    if let Some(n) = line.ln {
                        painter.text(
                            egui::pos2(rect.min.x + gutter_w - 8.0, rect.min.y + 3.0),
                            egui::Align2::RIGHT_TOP,
                            n.to_string(),
                            egui::FontId::monospace(12.0),
                            LN,
                        );
                    }
                    let (mark, mark_color) = match line.kind {
                        Kind::Add => ("+", Color32::from_rgb(0xa5, 0xd6, 0xa7)),
                        Kind::Del => ("−", Color32::from_rgb(0xef, 0x9a, 0x9a)),
                        Kind::Ctx => (" ", Color32::from_rgb(0x7a, 0x7e, 0x85)),
                    };
                    painter.text(
                        egui::pos2(rect.min.x + gutter_w + 4.0, rect.min.y + 3.0),
                        egui::Align2::LEFT_TOP,
                        mark,
                        egui::FontId::monospace(12.0),
                        mark_color,
                    );
                    painter.galley(
                        egui::pos2(rect.min.x + gutter_w + mark_w + 6.0, rect.min.y + 3.0),
                        galley,
                        FG,
                    );
                }
            });
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\CascadiaMono.ttf") {
        fonts
            .font_data
            .insert("code".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        fonts
            .families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .insert(0, "code".to_owned());
    }
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\Deng.ttf") {
        fonts
            .font_data
            .insert("cjk".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
        for fam in [egui::FontFamily::Monospace, egui::FontFamily::Proportional] {
            fonts.families.entry(fam).or_default().push("cjk".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 620.0])
            .with_min_inner_size([560.0, 360.0])
            .with_resizable(true)
            .with_title("diff 渲染对照 · egui"),
        ..Default::default()
    };
    eframe::run_native(
        "egui-diff-demo",
        opts,
        Box::new(|cc| {
            cc.egui_ctx.set_visuals(egui::Visuals::dark());
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(Demo { lines: data() }))
        }),
    )
}
