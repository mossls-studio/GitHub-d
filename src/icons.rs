//! Octicon 风格的矢量图标，全部用 painter 现画（不引字体图标、不引图片）。
//! 尺寸参数 `r` 是图标外接圆半径，16px 图标传 8。

use eframe::egui::{vec2, Color32, Painter, Pos2, Rect, Stroke, StrokeKind};

fn st(col: Color32, w: f32) -> Stroke {
    Stroke::new(w, col)
}

/// issue 开放：圆环 + 中心点
pub fn issue_open(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    p.circle_stroke(c, r * 0.92, s);
    p.circle_filled(c, r * 0.34, col);
}

/// issue 关闭：圆环 + 对勾
pub fn issue_closed(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    p.circle_stroke(c, r * 0.92, s);
    let a = r * 0.48;
    p.line_segment([c + vec2(-a, 0.02 * r), c + vec2(-a * 0.22, a * 0.72)], s);
    p.line_segment([c + vec2(-a * 0.22, a * 0.72), c + vec2(a, -a * 0.62)], s);
}

/// PR 开放：左支两点一线 + 右侧分支
pub fn pr_open(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    let dot = r * 0.27;
    let lt = c + vec2(-r * 0.52, -r * 0.66);
    let lb = c + vec2(-r * 0.52, r * 0.66);
    let rt = c + vec2(r * 0.52, r * 0.66);
    p.circle_stroke(lt, dot, s);
    p.circle_stroke(lb, dot, s);
    p.circle_stroke(rt, dot, s);
    p.line_segment([lt + vec2(0.0, dot), lb - vec2(0.0, dot)], s);
    p.line_segment([rt - vec2(0.0, dot), rt - vec2(0.0, r * 1.15)], s);
}

/// PR 已合并：右支并入左支
pub fn pr_merged(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    let dot = r * 0.27;
    let lt = c + vec2(-r * 0.52, -r * 0.66);
    let lb = c + vec2(-r * 0.52, r * 0.66);
    let rt = c + vec2(r * 0.52, r * 0.66);
    p.circle_stroke(lt, dot, s);
    p.circle_stroke(lb, dot, s);
    p.circle_stroke(rt, dot, s);
    p.line_segment([lt + vec2(0.0, dot), lb - vec2(0.0, dot)], s);
    let mid = c + vec2(-r * 0.52, -r * 0.05);
    let bend = c + vec2(r * 0.52, -r * 0.05);
    p.line_segment([rt - vec2(0.0, dot), bend], s);
    p.line_segment([bend, mid], s);
}

/// PR 草稿：同开放形状，用虚色（调用方传 draft 色）
pub fn pr_draft(p: &Painter, c: Pos2, r: f32, col: Color32) {
    pr_open(p, c, r, col);
}

/// 五角星
pub fn star(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
        let rad = if i % 2 == 0 { r } else { r * 0.42 };
        pts.push(c + vec2(ang.cos() * rad, ang.sin() * rad));
    }
    p.add(eframe::egui::Shape::convex_polygon(pts, col, Stroke::NONE));
}

/// 评论气泡
pub fn comment(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    let body = Rect::from_center_size(c + vec2(0.0, -r * 0.12), vec2(r * 1.7, r * 1.25));
    p.rect_stroke(body, r * 0.3, s, StrokeKind::Middle);
    p.line_segment(
        [c + vec2(-r * 0.35, r * 0.5), c + vec2(-r * 0.55, r * 0.95)],
        s,
    );
}

/// 仓库（书本样式）
pub fn repo(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.18);
    let rect = Rect::from_center_size(c, vec2(r * 1.5, r * 1.7));
    p.rect_stroke(rect, r * 0.25, s, StrokeKind::Middle);
    p.line_segment(
        [c + vec2(-r * 0.38, -r * 0.85), c + vec2(-r * 0.38, r * 0.85)],
        s,
    );
}

/// 锁
pub fn lock(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.18);
    let body = Rect::from_center_size(c + vec2(0.0, r * 0.28), vec2(r * 1.3, r * 1.0));
    p.rect_filled(body, r * 0.2, col);
    p.circle_stroke(c + vec2(0.0, -r * 0.25), r * 0.42, s);
}

/// 刷新（环形箭头）
pub fn refresh(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.22);
    let n = 18;
    let start = -std::f32::consts::FRAC_PI_2;
    let sweep = std::f32::consts::PI * 1.45;
    let mut prev = None;
    for i in 0..=n {
        let a = start + sweep * (i as f32 / n as f32);
        let pt = c + vec2(a.cos() * r * 0.8, a.sin() * r * 0.8);
        if let Some(q) = prev {
            p.line_segment([q, pt], s);
        }
        prev = Some(pt);
    }
    if let Some(end) = prev {
        let dir = (end - c).normalized();
        let perp = vec2(-dir.y, dir.x);
        p.line_segment([end, end - dir * r * 0.5 + perp * r * 0.35], s);
        p.line_segment([end, end - dir * r * 0.5 - perp * r * 0.35], s);
    }
}

/// 搜索（圆 + 柄）
pub fn search(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    let cc = c + vec2(-r * 0.15, -r * 0.15);
    p.circle_stroke(cc, r * 0.6, s);
    p.line_segment([cc + vec2(r * 0.43, r * 0.43), c + vec2(r * 0.75, r * 0.75)], s);
}

/// 加载中：三点
pub fn dots(p: &Painter, c: Pos2, r: f32, col: Color32) {
    for i in -1..=1 {
        p.circle_filled(c + vec2(i as f32 * r * 0.75, 0.0), r * 0.22, col);
    }
}
