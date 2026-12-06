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

/// 通知铃铛
pub fn bell(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.19);
    // 顶部小环
    p.circle_stroke(c + vec2(0.0, -r * 0.78), r * 0.14, s);
    // 铃身轮廓（上半圆弧 + 下扩裙边）
    let mut pts = Vec::with_capacity(14);
    for i in 0..=8 {
        let a = std::f32::consts::PI + std::f32::consts::PI * (i as f32 / 8.0);
        pts.push(c + vec2(a.cos() * r * 0.56, -r * 0.12 + a.sin() * r * 0.54));
    }
    pts.push(c + vec2(r * 0.76, r * 0.42));
    pts.push(c + vec2(-r * 0.76, r * 0.42));
    pts.push(pts[0]);
    for w in pts.windows(2) {
        p.line_segment([w[0], w[1]], s);
    }
    // 底部铃舌
    p.circle_filled(c + vec2(0.0, r * 0.68), r * 0.17, col);
}

/// 加号（新建）
pub fn plus(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.22);
    let d = r * 0.72;
    p.line_segment([c + vec2(-d, 0.0), c + vec2(d, 0.0)], s);
    p.line_segment([c + vec2(0.0, -d), c + vec2(0.0, d)], s);
}

/// 地球（翻译 / 语言）
pub fn globe(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.18);
    let rad = r * 0.85;
    p.circle_stroke(c, rad, s);
    p.line_segment([c + vec2(-rad, 0.0), c + vec2(rad, 0.0)], s);
    // 上下两条纬线
    let wy = rad * 0.48;
    let wx = (rad * rad - wy * wy).sqrt();
    p.line_segment([c + vec2(-wx, -wy), c + vec2(wx, -wy)], s);
    p.line_segment([c + vec2(-wx, wy), c + vec2(wx, wy)], s);
    // 中央竖直经线弧
    let n = 10;
    let mut left_prev = None;
    let mut right_prev = None;
    for i in 0..=n {
        let t = -1.0 + 2.0 * (i as f32 / n as f32);
        let y = t * rad;
        let x = (1.0 - t * t).max(0.0).sqrt() * rad * 0.46;
        let pl = c + vec2(-x, y);
        let pr = c + vec2(x, y);
        if let Some(lp) = left_prev {
            p.line_segment([lp, pl], s);
        }
        if let Some(rp) = right_prev {
            p.line_segment([rp, pr], s);
        }
        left_prev = Some(pl);
        right_prev = Some(pr);
    }
}

/// 个人资料人像
pub fn person(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.19);
    p.circle_stroke(c + vec2(0.0, -r * 0.34), r * 0.34, s);
    let mut prev = None;
    for i in 0..=10 {
        let a = std::f32::consts::PI * (i as f32 / 10.0);
        let pt = c + vec2(-a.cos() * r * 0.72, r * 0.72 - a.sin() * r * 0.5);
        if let Some(q) = prev {
            p.line_segment([q, pt], s);
        }
        prev = Some(pt);
    }
}

/// 代码尖括号（Gists）
pub fn code(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    let dx = r * 0.32;
    let dy = r * 0.42;
    p.line_segment([c + vec2(-dx, -dy), c + vec2(-dx - r * 0.42, 0.0)], s);
    p.line_segment([c + vec2(-dx - r * 0.42, 0.0), c + vec2(-dx, dy)], s);
    p.line_segment([c + vec2(dx, -dy), c + vec2(dx + r * 0.42, 0.0)], s);
    p.line_segment([c + vec2(dx + r * 0.42, 0.0), c + vec2(dx, dy)], s);
}

/// 组织建筑
pub fn org(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.18);
    let body = Rect::from_center_size(c, vec2(r * 1.45, r * 1.55));
    p.rect_stroke(body, r * 0.15, s, StrokeKind::Middle);
    for row in [-0.32f32, 0.12f32] {
        for col_x in [-0.28f32, 0.28f32] {
            let dot = Rect::from_center_size(
                c + vec2(r * col_x, r * row),
                vec2(r * 0.22, r * 0.22),
            );
            p.rect_filled(dot, 0.5, col);
        }
    }
    p.line_segment([c + vec2(0.0, r * 0.44), c + vec2(0.0, r * 0.78)], s);
}

/// 齿轮（设置）
pub fn gear(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.19);
    p.circle_stroke(c, r * 0.36, s);
    p.circle_stroke(c, r * 0.66, s);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let dir = vec2(a.cos(), a.sin());
        p.line_segment([c + dir * r * 0.66, c + dir * r * 0.92], s);
    }
}

/// 太阳（浅色模式）
pub fn sun(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.19);
    p.circle_stroke(c, r * 0.42, s);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let dir = vec2(a.cos(), a.sin());
        p.line_segment([c + dir * r * 0.64, c + dir * r * 0.92], s);
    }
}

/// 月亮（深色模式）
pub fn moon(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.2);
    let mut prev = None;
    for i in 0..=14 {
        let a = -0.35 + (std::f32::consts::PI * 1.38) * (i as f32 / 14.0);
        let pt = c + vec2(a.cos() * r * 0.72, a.sin() * r * 0.72);
        if let Some(q) = prev {
            p.line_segment([q, pt], s);
        }
        prev = Some(pt);
    }
}

/// 关闭叉号
pub fn close(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.22);
    let d = r * 0.56;
    p.line_segment([c + vec2(-d, -d), c + vec2(d, d)], s);
    p.line_segment([c + vec2(d, -d), c + vec2(-d, d)], s);
}

/// 宽屏 / 还原
pub fn expand(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.19);
    let d = r * 0.64;
    let arm = r * 0.36;
    // 右上角箭头
    p.line_segment([c + vec2(d - arm, -d), c + vec2(d, -d)], s);
    p.line_segment([c + vec2(d, -d), c + vec2(d, -d + arm)], s);
    p.line_segment([c + vec2(d, -d), c + vec2(r * 0.12, -r * 0.12)], s);
    // 左下角箭头
    p.line_segment([c + vec2(-d, d), c + vec2(-d + arm, d)], s);
    p.line_segment([c + vec2(-d, d), c + vec2(-d, d - arm)], s);
    p.line_segment([c + vec2(-d, d), c + vec2(-r * 0.12, r * 0.12)], s);
}

/// 在浏览器中打开
pub fn external_link(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.19);
    let d = r * 0.68;
    // 左下开放方框
    p.line_segment([c + vec2(-d, -d * 0.3), c + vec2(-d, d)], s);
    p.line_segment([c + vec2(-d, d), c + vec2(d * 0.45, d)], s);
    p.line_segment([c + vec2(-d, -d * 0.3), c + vec2(0.0, -d * 0.3)], s);
    p.line_segment([c + vec2(d * 0.45, d), c + vec2(d * 0.45, r * 0.1)], s);
    // 右上箭头
    p.line_segment([c + vec2(-r * 0.05, r * 0.05), c + vec2(d, -d)], s);
    p.line_segment([c + vec2(d - r * 0.45, -d), c + vec2(d, -d)], s);
    p.line_segment([c + vec2(d, -d), c + vec2(d, -d + r * 0.45)], s);
}

/// 复制
pub fn copy(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.18);
    let front = Rect::from_center_size(c + vec2(r * 0.16, r * 0.16), vec2(r * 0.95, r * 1.05));
    p.rect_stroke(front, r * 0.18, s, StrokeKind::Middle);
    // 后方错开矩形的左+上边
    let bmin = c + vec2(-r * 0.62, -r * 0.68);
    p.line_segment([bmin, bmin + vec2(r * 0.85, 0.0)], s);
    p.line_segment([bmin, bmin + vec2(0.0, r * 0.95)], s);
}

/// 文件夹（GitHub 蓝色填充剪影）
pub fn folder(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let body = Rect::from_min_max(
        c + vec2(-r * 0.92, -r * 0.38),
        c + vec2(r * 0.92, r * 0.72),
    );
    let tab = Rect::from_min_max(
        c + vec2(-r * 0.92, -r * 0.68),
        c + vec2(-r * 0.12, -r * 0.25),
    );
    p.rect_filled(tab, r * 0.18, col);
    p.rect_filled(body, r * 0.2, col);
}

/// 文件（折角文档描边）
pub fn file(p: &Painter, c: Pos2, r: f32, col: Color32) {
    let s = st(col, r * 0.17);
    let rect = Rect::from_center_size(c, vec2(r * 1.32, r * 1.64));
    let fold = r * 0.42;
    let tl = rect.left_top();
    let tr_pre = rect.right_top() - vec2(fold, 0.0);
    let tr_post = rect.right_top() + vec2(0.0, fold);
    let br = rect.right_bottom();
    let bl = rect.left_bottom();
    p.line_segment([tl, tr_pre], s);
    p.line_segment([tr_pre, tr_post], s);
    p.line_segment([tr_post, br], s);
    p.line_segment([br, bl], s);
    p.line_segment([bl, tl], s);
    p.line_segment([tr_pre, tr_pre + vec2(0.0, fold)], s);
    p.line_segment([tr_pre + vec2(0.0, fold), tr_post], s);
}
