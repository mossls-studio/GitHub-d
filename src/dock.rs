//! AE 风格模块化可停靠工作区系统。
//!
//! 支持：
//! - 二叉树水平/垂直分栏，任意拖动分隔条调节比例
//! - 同格多标签页切换、关闭标签与从菜单恢复面板
//! - 按住面板标签拖拽到任意格的 左 / 右 / 上 / 下 / 合并标签 五个热区实时重新停靠
//! - 预设工作区 + 保存/另存为/删除/重置自定义工作区

use crate::md;
use crate::theme::{bold, prop, Theme};
use eframe::egui::{
    self, pos2, vec2, Align2, CornerRadius, Pos2, Rect, Sense, Stroke, StrokeKind, Ui,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum PanelKind {
    Repos,
    Items,
    Detail,
    Notifications,
    Search,
    Profile,
}

impl PanelKind {
    pub const ALL: [PanelKind; 6] = [
        PanelKind::Repos,
        PanelKind::Items,
        PanelKind::Detail,
        PanelKind::Notifications,
        PanelKind::Search,
        PanelKind::Profile,
    ];

    pub fn title_l(self, lang: crate::i18n::UiLang) -> &'static str {
        crate::i18n::tr(lang, self.title())
    }

    pub fn title(self) -> &'static str {
        match self {
            PanelKind::Repos => "仓库",
            PanelKind::Items => "列表",
            PanelKind::Detail => "详情",
            PanelKind::Notifications => "通知",
            PanelKind::Search => "全局搜索",
            PanelKind::Profile => "个人中心",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum DockNode {
    Leaf {
        tabs: Vec<PanelKind>,
        active: usize,
    },
    Split {
        horizontal: bool,
        ratio: f32,
        first: Box<DockNode>,
        second: Box<DockNode>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DropZone {
    Center,
    Left,
    Right,
    Top,
    Bottom,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workspace {
    pub name: String,
    pub builtin: bool,
    pub root: DockNode,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceState {
    pub active: String,
    pub workspaces: Vec<Workspace>,
}

impl Default for WorkspaceState {
    fn default() -> Self {
        Self {
            active: "默认三栏".to_string(),
            workspaces: builtin_workspaces(),
        }
    }
}

pub fn builtin_workspaces() -> Vec<Workspace> {
    vec![
        Workspace {
            name: "默认三栏".to_string(),
            builtin: true,
            root: DockNode::Split {
                horizontal: true,
                ratio: 0.21,
                first: Box::new(DockNode::Leaf {
                    tabs: vec![PanelKind::Repos],
                    active: 0,
                }),
                second: Box::new(DockNode::Split {
                    horizontal: true,
                    ratio: 0.56,
                    first: Box::new(DockNode::Leaf {
                        tabs: vec![PanelKind::Items],
                        active: 0,
                    }),
                    second: Box::new(DockNode::Leaf {
                        tabs: vec![PanelKind::Detail],
                        active: 0,
                    }),
                }),
            },
        },
        Workspace {
            name: "阅读宽屏".to_string(),
            builtin: true,
            root: DockNode::Split {
                horizontal: true,
                ratio: 0.20,
                first: Box::new(DockNode::Leaf {
                    tabs: vec![PanelKind::Repos],
                    active: 0,
                }),
                second: Box::new(DockNode::Split {
                    horizontal: false,
                    ratio: 0.42,
                    first: Box::new(DockNode::Leaf {
                        tabs: vec![PanelKind::Items],
                        active: 0,
                    }),
                    second: Box::new(DockNode::Leaf {
                        tabs: vec![PanelKind::Detail],
                        active: 0,
                    }),
                }),
            },
        },
        Workspace {
            name: "多任务监控".to_string(),
            builtin: true,
            root: DockNode::Split {
                horizontal: true,
                ratio: 0.20,
                first: Box::new(DockNode::Leaf {
                    tabs: vec![PanelKind::Repos],
                    active: 0,
                }),
                second: Box::new(DockNode::Split {
                    horizontal: true,
                    ratio: 0.50,
                    first: Box::new(DockNode::Leaf {
                        tabs: vec![PanelKind::Items, PanelKind::Notifications],
                        active: 0,
                    }),
                    second: Box::new(DockNode::Leaf {
                        tabs: vec![PanelKind::Detail, PanelKind::Search],
                        active: 0,
                    }),
                }),
            },
        },
    ]
}

impl WorkspaceState {
    pub fn ensure_valid(&mut self) {
        if self.workspaces.is_empty() {
            *self = Self::default();
            return;
        }
        if !self.workspaces.iter().any(|w| w.name == self.active) {
            self.active = self.workspaces[0].name.clone();
        }
    }

    pub fn current_root(&self) -> &DockNode {
        self.workspaces
            .iter()
            .find(|w| w.name == self.active)
            .map(|w| &w.root)
            .unwrap_or(&self.workspaces[0].root)
    }

    pub fn current_root_mut(&mut self) -> &mut DockNode {
        let idx = self
            .workspaces
            .iter()
            .position(|w| w.name == self.active)
            .unwrap_or(0);
        &mut self.workspaces[idx].root
    }

    pub fn is_current_builtin(&self) -> bool {
        self.workspaces
            .iter()
            .find(|w| w.name == self.active)
            .map(|w| w.builtin)
            .unwrap_or(true)
    }

    pub fn switch(&mut self, name: &str) {
        if self.workspaces.iter().any(|w| w.name == name) {
            self.active = name.to_string();
        }
    }

    pub fn save_as(&mut self, name: String, root: DockNode) {
        let trimmed = name.trim().to_string();
        if trimmed.is_empty() {
            return;
        }
        if let Some(w) = self.workspaces.iter_mut().find(|w| w.name == trimmed) {
            w.root = root;
        } else {
            self.workspaces.push(Workspace {
                name: trimmed.clone(),
                builtin: false,
                root,
            });
        }
        self.active = trimmed;
    }

    pub fn delete_active(&mut self) -> bool {
        let Some(pos) = self.workspaces.iter().position(|w| w.name == self.active) else {
            return false;
        };
        if self.workspaces[pos].builtin || self.workspaces.len() <= 1 {
            return false;
        }
        self.workspaces.remove(pos);
        self.active = self.workspaces[0].name.clone();
        true
    }

    pub fn reset_builtins(&mut self) {
        let customs: Vec<Workspace> = self
            .workspaces
            .iter()
            .filter(|w| !w.builtin)
            .cloned()
            .collect();
        self.workspaces = builtin_workspaces();
        self.workspaces.extend(customs);
        self.ensure_valid();
    }
}

impl DockNode {
    pub fn count_panels(&self) -> usize {
        match self {
            DockNode::Leaf { tabs, .. } => tabs.len(),
            DockNode::Split { first, second, .. } => first.count_panels() + second.count_panels(),
        }
    }

    pub fn contains(&self, kind: PanelKind) -> bool {
        match self {
            DockNode::Leaf { tabs, .. } => tabs.contains(&kind),
            DockNode::Split { first, second, .. } => {
                first.contains(kind) || second.contains(kind)
            }
        }
    }

    pub fn ensure_panel_focused(&mut self, kind: PanelKind) {
        if self.focus_existing(kind) {
            return;
        }
        self.insert_into_best_leaf(kind);
    }

    fn focus_existing(&mut self, kind: PanelKind) -> bool {
        match self {
            DockNode::Leaf { tabs, active } => {
                if let Some(pos) = tabs.iter().position(|&k| k == kind) {
                    *active = pos;
                    true
                } else {
                    false
                }
            }
            DockNode::Split { first, second, .. } => {
                first.focus_existing(kind) || second.focus_existing(kind)
            }
        }
    }

    fn insert_into_best_leaf(&mut self, kind: PanelKind) {
        match self {
            DockNode::Leaf { tabs, active } => {
                tabs.push(kind);
                *active = tabs.len() - 1;
            }
            DockNode::Split { first, second, .. } => {
                // 优先插到第二个分支（右侧/下方主内容区），Repos 例外插到第一个分支
                if kind == PanelKind::Repos {
                    first.insert_into_best_leaf(kind);
                } else {
                    second.insert_into_best_leaf(kind);
                }
            }
        }
    }

    /// 移除指定面板并折叠空节点。返回 true 表示移除了面板且树仍然非空
    pub fn remove_panel(&mut self, kind: PanelKind) -> bool {
        if self.count_panels() <= 1 {
            return false;
        }
        let (removed, empty) = self.remove_inner(kind);
        if empty {
            false
        } else {
            removed
        }
    }

    fn remove_inner(&mut self, kind: PanelKind) -> (bool, bool) {
        match self {
            DockNode::Leaf { tabs, active } => {
                if let Some(pos) = tabs.iter().position(|&k| k == kind) {
                    tabs.remove(pos);
                    if tabs.is_empty() {
                        return (true, true);
                    }
                    if *active >= tabs.len() {
                        *active = tabs.len() - 1;
                    }
                    (true, false)
                } else {
                    (false, false)
                }
            }
            DockNode::Split { first, second, .. } => {
                let (r1, e1) = first.remove_inner(kind);
                if e1 {
                    let replacement = (**second).clone();
                    *self = replacement;
                    return (true, false);
                }
                if r1 {
                    return (true, false);
                }
                let (r2, e2) = second.remove_inner(kind);
                if e2 {
                    let replacement = (**first).clone();
                    *self = replacement;
                    return (true, false);
                }
                (r2, false)
            }
        }
    }

    pub fn dock_panel(&mut self, moving: PanelKind, target_leaf_id: usize, zone: DropZone) {
        // 如果目标就是自身所在的唯一单标签叶节点，无需动作
        if self.leaf_is_single_with(target_leaf_id, moving) {
            return;
        }
        // 先定位目标格里的锚点面板，避免 remove_panel 折叠叶节点导致 leaf_id 偏移从而丢失面板
        let anchor = self.leaf_anchor(target_leaf_id, moving);
        let _ = self.remove_panel(moving);
        let inserted = match anchor {
            Some(a) => self.insert_at_anchor(moving, a, zone),
            None => false,
        };
        if !inserted {
            self.insert_into_best_leaf(moving);
        }
    }

    fn leaf_anchor(&self, target_id: usize, moving: PanelKind) -> Option<PanelKind> {
        let mut cursor = 0usize;
        fn walk(
            node: &DockNode,
            target: usize,
            moving: PanelKind,
            cur: &mut usize,
        ) -> Option<Option<PanelKind>> {
            match node {
                DockNode::Leaf { tabs, .. } => {
                    let id = *cur;
                    *cur += 1;
                    if id == target {
                        Some(tabs.iter().copied().find(|&k| k != moving))
                    } else {
                        None
                    }
                }
                DockNode::Split { first, second, .. } => {
                    walk(first, target, moving, cur).or_else(|| walk(second, target, moving, cur))
                }
            }
        }
        walk(self, target_id, moving, &mut cursor).flatten()
    }

    fn leaf_is_single_with(&self, target_id: usize, kind: PanelKind) -> bool {
        let mut cursor = 0usize;
        fn walk(node: &DockNode, target: usize, kind: PanelKind, cur: &mut usize) -> Option<bool> {
            match node {
                DockNode::Leaf { tabs, .. } => {
                    let id = *cur;
                    *cur += 1;
                    if id == target {
                        Some(tabs.len() == 1 && tabs[0] == kind)
                    } else {
                        None
                    }
                }
                DockNode::Split { first, second, .. } => {
                    walk(first, target, kind, cur).or_else(|| walk(second, target, kind, cur))
                }
            }
        }
        walk(self, target_id, kind, &mut cursor).unwrap_or(false)
    }

    fn insert_at_anchor(&mut self, moving: PanelKind, anchor: PanelKind, zone: DropZone) -> bool {
        match self {
            DockNode::Leaf { tabs, active } => {
                if !tabs.contains(&anchor) {
                    return false;
                }
                match zone {
                    DropZone::Center => {
                        if let Some(pos) = tabs.iter().position(|&k| k == moving) {
                            *active = pos;
                        } else {
                            tabs.push(moving);
                            *active = tabs.len() - 1;
                        }
                    }
                    DropZone::Left | DropZone::Right | DropZone::Top | DropZone::Bottom => {
                        let existing = DockNode::Leaf {
                            tabs: tabs.clone(),
                            active: *active,
                        };
                        let new_leaf = DockNode::Leaf {
                            tabs: vec![moving],
                            active: 0,
                        };
                        let horizontal = matches!(zone, DropZone::Left | DropZone::Right);
                        let new_first = matches!(zone, DropZone::Left | DropZone::Top);
                        *self = if new_first {
                            DockNode::Split {
                                horizontal,
                                ratio: if horizontal { 0.35 } else { 0.45 },
                                first: Box::new(new_leaf),
                                second: Box::new(existing),
                            }
                        } else {
                            DockNode::Split {
                                horizontal,
                                ratio: if horizontal { 0.65 } else { 0.55 },
                                first: Box::new(existing),
                                second: Box::new(new_leaf),
                            }
                        };
                    }
                }
                true
            }
            DockNode::Split { first, second, .. } => {
                first.insert_at_anchor(moving, anchor, zone)
                    || second.insert_at_anchor(moving, anchor, zone)
            }
        }
    }
}

#[derive(Default)]
pub struct DockRuntime {
    pub dragging: Option<PanelKind>,
}

struct LeafTarget {
    leaf_id: usize,
    rect: Rect,
}

const TAB_BAR_H: f32 = 28.0;
const SPLIT_GAP: f32 = 1.0;

pub fn render_dock<F>(
    ui: &mut Ui,
    root: &mut DockNode,
    runtime: &mut DockRuntime,
    t: &Theme,
    lang: crate::i18n::UiLang,
    total_rect: Rect,
    render_panel: &mut F,
) -> bool
where
    F: FnMut(&mut Ui, PanelKind),
{
    let total_panels = root.count_panels();
    let mut split_counter = 0usize;
    let mut leaf_counter = 0usize;
    let mut leaf_targets = Vec::new();
    let mut close_req: Option<PanelKind> = None;
    let mut ratio_changed = false;

    render_node(
        ui,
        root,
        total_rect,
        total_panels,
        runtime,
        t,
        lang,
        &mut split_counter,
        &mut leaf_counter,
        &mut leaf_targets,
        &mut close_req,
        &mut ratio_changed,
        render_panel,
    );

    let mut structure_changed = false;
    if let Some(kind) = close_req {
        if root.remove_panel(kind) {
            structure_changed = true;
        }
    }

    // 拖拽停靠预览与落点判定
    if let Some(moving) = runtime.dragging {
        let pointer = ui.ctx().pointer_latest_pos();
        let mut drop_hit: Option<(usize, DropZone, Rect)> = None;
        if let Some(pos) = pointer {
            for target in &leaf_targets {
                if target.rect.contains(pos) {
                    let zone = detect_drop_zone(target.rect, pos);
                    let preview = preview_rect(target.rect, zone);
                    drop_hit = Some((target.leaf_id, zone, preview));
                    break;
                }
            }
        }

        if let Some((_, _, preview)) = drop_hit {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("dock_preview"),
            ));
            painter.rect_filled(preview, CornerRadius::same(6), t.accent_muted.linear_multiply(0.75));
            painter.rect_stroke(
                preview,
                CornerRadius::same(6),
                Stroke::new(2.0, t.accent_emphasis),
                StrokeKind::Inside,
            );
        }

        if let Some(pos) = pointer {
            let tip_painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                egui::Id::unique("dock_drag_chip"),
            ));
            let chip_rect = Rect::from_min_size(pos + vec2(12.0, 12.0), vec2(88.0, 24.0));
            tip_painter.rect_filled(chip_rect, CornerRadius::same(6), t.bg_overlay);
            tip_painter.rect_stroke(
                chip_rect,
                CornerRadius::same(6),
                Stroke::new(1.0, t.accent_emphasis),
                StrokeKind::Inside,
            );
            tip_painter.text(
                chip_rect.center(),
                Align2::CENTER_CENTER,
                moving.title_l(lang),
                bold(12.0),
                t.fg_default,
            );
        }

        if ui.input(|i| i.pointer.any_released()) {
            if let Some((leaf_id, zone, _)) = drop_hit {
                root.dock_panel(moving, leaf_id, zone);
                structure_changed = true;
            }
            runtime.dragging = None;
        }
    }

    ratio_changed || structure_changed
}

#[allow(clippy::too_many_arguments)]
fn render_node<F>(
    ui: &mut Ui,
    node: &mut DockNode,
    rect: Rect,
    total_panels: usize,
    runtime: &mut DockRuntime,
    t: &Theme,
    lang: crate::i18n::UiLang,
    split_id: &mut usize,
    leaf_id: &mut usize,
    leaf_targets: &mut Vec<LeafTarget>,
    close_req: &mut Option<PanelKind>,
    ratio_changed: &mut bool,
    render_panel: &mut F,
) where
    F: FnMut(&mut Ui, PanelKind),
{
    match node {
        DockNode::Split {
            horizontal,
            ratio,
            first,
            second,
        } => {
            let sid = *split_id;
            *split_id += 1;
            *ratio = ratio.clamp(0.12, 0.88);

            let (r1, sep_rect, r2) = if *horizontal {
                let avail = (rect.width() - SPLIT_GAP).max(40.0);
                let w1 = (avail * *ratio).round();
                let r1 = Rect::from_min_max(rect.min, pos2(rect.min.x + w1, rect.max.y));
                let sep = Rect::from_min_max(
                    pos2(r1.max.x, rect.min.y),
                    pos2(r1.max.x + SPLIT_GAP, rect.max.y),
                );
                let r2 = Rect::from_min_max(pos2(sep.max.x, rect.min.y), rect.max);
                (r1, sep, r2)
            } else {
                let avail = (rect.height() - SPLIT_GAP).max(40.0);
                let h1 = (avail * *ratio).round();
                let r1 = Rect::from_min_max(rect.min, pos2(rect.max.x, rect.min.y + h1));
                let sep = Rect::from_min_max(
                    pos2(rect.min.x, r1.max.y),
                    pos2(rect.max.x, r1.max.y + SPLIT_GAP),
                );
                let r2 = Rect::from_min_max(pos2(rect.min.x, sep.max.y), rect.max);
                (r1, sep, r2)
            };

            render_node(
                ui,
                first,
                r1,
                total_panels,
                runtime,
                t,
                lang,
                split_id,
                leaf_id,
                leaf_targets,
                close_req,
                ratio_changed,
                render_panel,
            );
            render_node(
                ui,
                second,
                r2,
                total_panels,
                runtime,
                t,
                lang,
                split_id,
                leaf_id,
                leaf_targets,
                close_req,
                ratio_changed,
                render_panel,
            );

            // 分隔条交互（可自由拖动调整比例）
            let sep_resp = ui.interact(
                sep_rect.expand(3.0),
                ui.scope_id().with(("dock_split", sid)),
                Sense::drag(),
            );
            if sep_resp.hovered() || sep_resp.dragged() {
                ui.ctx().set_cursor_icon(if *horizontal {
                    egui::CursorIcon::ResizeHorizontal
                } else {
                    egui::CursorIcon::ResizeVertical
                });
            }
            if sep_resp.dragged() {
                if let Some(pos) = ui.ctx().pointer_interact_pos() {
                    let next = if *horizontal {
                        (pos.x - rect.min.x) / rect.width().max(1.0)
                    } else {
                        (pos.y - rect.min.y) / rect.height().max(1.0)
                    };
                    *ratio = next.clamp(0.12, 0.88);
                }
            }
            if sep_resp.drag_stopped() {
                *ratio_changed = true;
            }

            let p = ui.painter_at(sep_rect);
            let line_col = if sep_resp.hovered() || sep_resp.dragged() {
                t.accent_emphasis
            } else {
                t.border_default
            };
            if *horizontal {
                p.vline(sep_rect.center().x, sep_rect.y_range(), Stroke::new(1.0, line_col));
            } else {
                p.hline(sep_rect.x_range(), sep_rect.center().y, Stroke::new(1.0, line_col));
            }
        }
        DockNode::Leaf { tabs, active } => {
            let lid = *leaf_id;
            *leaf_id += 1;
            leaf_targets.push(LeafTarget { leaf_id: lid, rect });

            if tabs.is_empty() {
                return;
            }
            if *active >= tabs.len() {
                *active = tabs.len() - 1;
            }

            let tab_bar_rect =
                Rect::from_min_max(rect.min, pos2(rect.max.x, (rect.min.y + TAB_BAR_H).min(rect.max.y)));
            let content_rect = Rect::from_min_max(pos2(rect.min.x, tab_bar_rect.max.y), rect.max);

            // 标签栏背景与底线
            let p = ui.painter_at(tab_bar_rect);
            p.rect_filled(tab_bar_rect, 0.0, t.bg_muted);
            p.hline(
                tab_bar_rect.x_range(),
                tab_bar_rect.bottom() - 0.5,
                Stroke::new(1.0, t.border_default),
            );

            let mut x = tab_bar_rect.min.x;
            for (ti, &kind) in tabs.iter().enumerate() {
                let is_act = ti == *active;
                let title = kind.title_l(lang);
                let font = if is_act { bold(12.0) } else { prop(12.0) };
                let tw = md::text_width(&p, title, &font);
                let show_close = total_panels > 1;
                let tab_w = tw + 18.0 + if show_close { 16.0 } else { 0.0 };
                let tab_rect = Rect::from_min_size(
                    pos2(x, tab_bar_rect.min.y),
                    vec2(tab_w.min((tab_bar_rect.right() - x).max(40.0)), TAB_BAR_H),
                );
                let tab_resp = ui.interact(
                    tab_rect,
                    ui.scope_id().with(("dock_tab", lid, kind)),
                    Sense::click_and_drag(),
                );
                if tab_resp.clicked() {
                    *active = ti;
                }
                if tab_resp.drag_started() {
                    runtime.dragging = Some(kind);
                }

                let tp = ui.painter_at(tab_rect);
                if is_act {
                    tp.rect_filled(tab_rect, CornerRadius::ZERO, t.bg_default);
                    tp.rect_filled(
                        Rect::from_min_size(tab_rect.min, vec2(tab_rect.width(), 2.0)),
                        0.0,
                        t.accent_emphasis,
                    );
                    tp.vline(
                        tab_rect.right() - 0.5,
                        tab_rect.y_range(),
                        Stroke::new(1.0, t.border_default),
                    );
                } else if tab_resp.hovered() {
                    tp.rect_filled(tab_rect, CornerRadius::ZERO, t.bg_inset);
                }

                tp.text(
                    pos2(tab_rect.left() + 9.0, tab_rect.center().y + 1.0),
                    Align2::LEFT_CENTER,
                    title,
                    font,
                    if is_act { t.fg_default } else { t.fg_muted },
                );

                if show_close {
                    let close_rect = Rect::from_center_size(
                        pos2(tab_rect.right() - 10.0, tab_rect.center().y + 1.0),
                        vec2(14.0, 14.0),
                    );
                    let close_resp = ui.interact(
                        close_rect,
                        ui.scope_id().with(("dock_tab_close", lid, kind)),
                        Sense::click(),
                    );
                    if close_resp.hovered() {
                        tp.rect_filled(close_rect, CornerRadius::same(3), t.btn_bg_hover);
                    }
                    let cc = close_rect.center();
                    let col = if close_resp.hovered() {
                        t.fg_default
                    } else {
                        t.fg_subtle
                    };
                    tp.line_segment([cc + vec2(-3.0, -3.0), cc + vec2(3.0, 3.0)], Stroke::new(1.2, col));
                    tp.line_segment([cc + vec2(3.0, -3.0), cc + vec2(-3.0, 3.0)], Stroke::new(1.2, col));
                    if close_resp.clicked() {
                        *close_req = Some(kind);
                    }
                }

                x += tab_rect.width() + 1.0;
                if x + 40.0 > tab_bar_rect.right() {
                    break;
                }
            }

            let active_kind = tabs[*active];
            ui.scope_builder(egui::UiBuilder::new().max_rect(content_rect), |ui| {
                ui.set_clip_rect(content_rect);
                render_panel(ui, active_kind);
            });
        }
    }
}

fn detect_drop_zone(rect: Rect, pos: Pos2) -> DropZone {
    let rx = ((pos.x - rect.min.x) / rect.width().max(1.0)).clamp(0.0, 1.0);
    let ry = ((pos.y - rect.min.y) / rect.height().max(1.0)).clamp(0.0, 1.0);
    if (0.28..=0.72).contains(&rx) && (0.28..=0.72).contains(&ry) {
        return DropZone::Center;
    }
    let dl = rx;
    let dr = 1.0 - rx;
    let dt = ry;
    let db = 1.0 - ry;
    let m = dl.min(dr).min(dt).min(db);
    if (m - dl).abs() < 1e-4 {
        DropZone::Left
    } else if (m - dr).abs() < 1e-4 {
        DropZone::Right
    } else if (m - dt).abs() < 1e-4 {
        DropZone::Top
    } else {
        DropZone::Bottom
    }
}

fn preview_rect(rect: Rect, zone: DropZone) -> Rect {
    match zone {
        DropZone::Center => rect.shrink(4.0),
        DropZone::Left => Rect::from_min_max(rect.min, pos2(rect.center().x, rect.max.y)).shrink(3.0),
        DropZone::Right => Rect::from_min_max(pos2(rect.center().x, rect.min.y), rect.max).shrink(3.0),
        DropZone::Top => Rect::from_min_max(rect.min, pos2(rect.max.x, rect.center().y)).shrink(3.0),
        DropZone::Bottom => Rect::from_min_max(pos2(rect.min.x, rect.center().y), rect.max).shrink(3.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docking_earlier_leaf_onto_later_leaf_never_loses_panel() {
        for zone in [DropZone::Top, DropZone::Bottom, DropZone::Center] {
            let mut root = builtin_workspaces().remove(0).root;
            assert_eq!(root.count_panels(), 3);
            // leaf 0 = Repos, leaf 1 = Items, leaf 2 = Detail
            root.dock_panel(PanelKind::Repos, 2, zone);
            assert_eq!(root.count_panels(), 3);
            assert!(root.contains(PanelKind::Repos));
            assert!(root.contains(PanelKind::Items));
            assert!(root.contains(PanelKind::Detail));
        }
    }
}
