#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod install;
mod theme;

use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, Frame, Layout, Margin,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
};
use i18n::{tr, UiLang};
use install::{InstallEvent, InstallOptions};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use theme::{bold, mono, prop, Mode, Theme, WinSurface};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Welcome,
    Options,
    Installing,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AppMode {
    Install,
    Uninstall,
}

struct SetupApp {
    mode: AppMode,
    step: Step,
    lang: UiLang,
    theme: Theme,
    win: WinSurface,
    uncloaked: bool,
    logo: Option<egui::TextureHandle>,

    agreed_license: bool,
    opts: InstallOptions,
    uninstall_dir: PathBuf,
    uninstall_started: bool,

    progress: f32,
    logs: Vec<String>,
    err_msg: Option<String>,
    finished_ok: bool,

    tx: Sender<InstallEvent>,
    rx: Receiver<InstallEvent>,
}

impl SetupApp {
    fn new(cc: &eframe::CreationContext<'_>, mode: AppMode, uninstall_dir: PathBuf) -> Self {
        setup_fonts(&cc.egui_ctx);
        let theme = Theme::dark();
        theme.apply(&cc.egui_ctx);

        let win = WinSurface::from_cc(cc);
        win.apply_theme(true);

        let logo = image::load_from_memory(install::MARK_PNG).ok().map(|img| {
            let rgba = img.to_rgba8();
            let sz = [rgba.width() as usize, rgba.height() as usize];
            let ci = egui::ColorImage::from_rgba_unmultiplied(sz, rgba.as_raw());
            cc.egui_ctx
                .load_texture("gh_mark", ci, egui::TextureOptions::LINEAR)
        });

        let (tx, rx) = channel();
        Self {
            mode,
            step: Step::Welcome,
            lang: UiLang::detect_system(),
            theme,
            win,
            uncloaked: false,
            logo,
            agreed_license: false,
            opts: InstallOptions::default(),
            uninstall_dir,
            uninstall_started: false,
            progress: 0.0,
            logs: Vec::new(),
            err_msg: None,
            finished_ok: false,
            tx,
            rx,
        }
    }

    fn toggle_theme(&mut self, ctx: &egui::Context) {
        self.theme = match self.theme.mode {
            Mode::Dark => Theme::light(),
            Mode::Light => Theme::dark(),
        };
        self.theme.apply(ctx);
        self.win.apply_theme(self.theme.mode == Mode::Dark);
    }

    fn poll_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                InstallEvent::Progress { pct, log } => {
                    self.progress = pct.clamp(0.0, 1.0);
                    if !log.is_empty() {
                        self.logs.push(log);
                    }
                }
                InstallEvent::Done => {
                    self.progress = 1.0;
                    self.finished_ok = true;
                    if self.mode == AppMode::Install {
                        self.step = Step::Done;
                    }
                }
                InstallEvent::Error(e) => {
                    self.err_msg = Some(e.clone());
                    self.logs.push(format!("ERROR: {e}"));
                }
            }
        }
    }

    fn draw_header(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let lang = self.lang;
        let mut want_toggle_theme = false;

        let resp = egui::Panel::top("setup_header")
            .exact_size(54.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.bg_muted).inner_margin(Margin::symmetric(22, 0)))
            .show(ui, |ui| {
                ui.set_height(54.0);
                ui.horizontal_centered(|ui| {
                    let (lr, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    if let Some(tex) = &self.logo {
                        egui::Image::new((tex.id(), vec2(24.0, 24.0)))
                            .tint(t.fg_default)
                            .paint_at(ui, lr);
                    } else {
                        ui.painter_at(lr)
                            .circle_filled(lr.center(), 11.0, t.fg_default);
                    }
                    ui.add_space(4.0);
                    let title_key = if self.mode == AppMode::Uninstall {
                        "GitHub-d 卸载程序"
                    } else {
                        "GitHub-d 安装向导"
                    };
                    ui.label(
                        RichText::new(tr(lang, title_key))
                            .font(bold(15.0))
                            .color(t.fg_default),
                    );
                    let ver_str = format!("v{}", install::APP_VERSION);
                    let ver_font = mono(11.0);
                    let ver_w = ui
                        .painter()
                        .layout_no_wrap(ver_str.clone(), ver_font.clone(), t.accent_fg)
                        .size()
                        .x;
                    let (vr, _) = ui.allocate_exact_size(vec2(ver_w + 14.0, 20.0), Sense::hover());
                    let vp = ui.painter_at(vr);
                    vp.rect_filled(vr, CornerRadius::same(10), t.accent_muted);
                    vp.text(
                        vr.center(),
                        Align2::CENTER_CENTER,
                        ver_str,
                        ver_font,
                        t.accent_fg,
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let theme_lbl = if t.mode == Mode::Dark {
                            "Light"
                        } else {
                            "Dark"
                        };
                        if chip_btn(ui, theme_lbl, false, &t).clicked() {
                            want_toggle_theme = true;
                        }
                        ui.add_space(2.0);
                        for l in UiLang::ALL.into_iter().rev() {
                            if chip_btn(ui, l.short_name(), self.lang == l, &t).clicked() {
                                self.lang = l;
                            }
                        }
                    });
                });
            });

        let r = resp.response.rect;
        ui.painter().hline(
            r.x_range(),
            r.bottom() - 0.5,
            Stroke::new(1.0, t.border_default),
        );

        if want_toggle_theme {
            self.toggle_theme(ui.ctx());
        }
    }

    fn draw_footer(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let lang = self.lang;

        let resp = egui::Panel::bottom("setup_footer")
            .exact_size(56.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.bg_muted).inner_margin(Margin::symmetric(22, 0)))
            .show(ui, |ui| {
                ui.set_height(56.0);
                ui.horizontal_centered(|ui| match self.mode {
                    AppMode::Install => match self.step {
                        Step::Welcome => {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primer_btn(
                                    ui,
                                    tr(lang, "下一步"),
                                    &t,
                                    true,
                                    self.agreed_license,
                                )
                                .clicked()
                                {
                                    self.step = Step::Options;
                                }
                            });
                        }
                        Step::Options => {
                            if primer_btn(ui, tr(lang, "上一步"), &t, false, true).clicked() {
                                self.step = Step::Welcome;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let dir_ok = !self.opts.install_dir.trim().is_empty();
                                if primer_btn(ui, tr(lang, "开始安装"), &t, true, dir_ok).clicked() {
                                    self.step = Step::Installing;
                                    self.progress = 0.04;
                                    self.logs.clear();
                                    self.err_msg = None;
                                    self.finished_ok = false;
                                    install::spawn_install(
                                        self.opts.clone(),
                                        self.tx.clone(),
                                        ui.ctx().clone(),
                                    );
                                }
                            });
                        }
                        Step::Installing => {
                            if let Some(_) = &self.err_msg {
                                if primer_btn(ui, tr(lang, "上一步"), &t, false, true).clicked() {
                                    self.step = Step::Options;
                                    self.err_msg = None;
                                }
                            } else {
                                ui.label(
                                    RichText::new(tr(lang, "正在安装 GitHub-d，请稍候…"))
                                        .font(prop(12.0))
                                        .color(t.fg_muted),
                                );
                            }
                        }
                        Step::Done => {
                            if primer_btn(ui, tr(lang, "打开目录"), &t, false, true).clicked() {
                                install::open_dir(&self.opts.install_dir);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primer_btn(ui, tr(lang, "立即启动 GitHub-d"), &t, true, true)
                                    .clicked()
                                {
                                    install::launch_installed(&self.opts.install_dir);
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                ui.add_space(8.0);
                                if primer_btn(ui, tr(lang, "完成"), &t, false, true).clicked() {
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        }
                    },
                    AppMode::Uninstall => {
                        if !self.uninstall_started {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if danger_btn(ui, tr(lang, "确认卸载 GitHub-d"), &t).clicked() {
                                    self.uninstall_started = true;
                                    install::spawn_uninstall(
                                        self.uninstall_dir.clone(),
                                        self.tx.clone(),
                                        ui.ctx().clone(),
                                    );
                                }
                            });
                        } else if self.finished_ok {
                            ui.label(
                                RichText::new(tr(lang, "卸载完成，目录将在退出后自动清理。"))
                                    .font(prop(12.0))
                                    .color(t.success),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primer_btn(ui, tr(lang, "完成"), &t, true, true).clicked() {
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        }
                    }
                });
            });

        let r = resp.response.rect;
        ui.painter().hline(
            r.x_range(),
            r.top() + 0.5,
            Stroke::new(1.0, t.border_default),
        );
    }

    fn draw_stepper(&self, ui: &mut Ui) {
        let t = &self.theme;
        let lang = self.lang;
        let labels = [
            tr(lang, "欢迎与协议"),
            tr(lang, "安装选项"),
            tr(lang, "正在安装"),
            tr(lang, "完成"),
        ];
        let cur_idx = match self.step {
            Step::Welcome => 0usize,
            Step::Options => 1,
            Step::Installing => 2,
            Step::Done => 3,
        };

        let avail_w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(avail_w, 38.0), Sense::hover());
        let p = ui.painter_at(rect);

        // 底部全宽细分割线
        p.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, t.border_muted),
        );

        let pad_x = 22.0;
        let font_active = bold(12.0);
        let font_normal = prop(12.0);
        let mut widths = [0.0f32; 4];
        for (i, lbl) in labels.iter().enumerate() {
            let f = if i == cur_idx { &font_active } else { &font_normal };
            let tw = p
                .layout_no_wrap((*lbl).to_string(), f.clone(), t.fg_default)
                .size()
                .x;
            widths[i] = 20.0 + 6.0 + tw;
        }
        let sum_items: f32 = widths.iter().sum();
        let inner_w = (avail_w - pad_x * 2.0).max(sum_items);
        let gap = ((inner_w - sum_items) / 3.0).max(16.0);

        let mut x = rect.left() + pad_x;
        let cy = rect.center().y - 1.0;

        for (i, lbl) in labels.iter().enumerate() {
            let done = i < cur_idx || (self.step == Step::Done && i == 3);
            let active = i == cur_idx;
            let dot_bg = if done {
                t.success
            } else if active {
                t.accent_emphasis
            } else {
                t.bg_muted
            };
            let dot_fg = if done || active {
                t.btn_primary_fg
            } else {
                t.fg_muted
            };

            let c = pos2(x + 9.5, cy);
            p.circle_filled(c, 9.5, dot_bg);
            if !done && !active {
                p.circle_stroke(c, 9.5, Stroke::new(1.0, t.border_default));
            }
            if done {
                // 手绘矢量对勾，杜绝缺字豆腐块
                let s = Stroke::new(1.8, dot_fg);
                p.line_segment([pos2(c.x - 4.0, c.y + 0.2), pos2(c.x - 1.0, c.y + 3.2)], s);
                p.line_segment([pos2(c.x - 1.0, c.y + 3.2), pos2(c.x + 4.2, c.y - 3.0)], s);
            } else {
                p.text(
                    c,
                    Align2::CENTER_CENTER,
                    (i + 1).to_string(),
                    bold(10.5),
                    dot_fg,
                );
            }

            let text_x = x + 26.0;
            let f = if active {
                font_active.clone()
            } else {
                font_normal.clone()
            };
            let tc = if active || done {
                t.fg_default
            } else {
                t.fg_muted
            };
            p.text(pos2(text_x, cy), Align2::LEFT_CENTER, *lbl, f, tc);

            let item_right = x + widths[i];
            if i + 1 < labels.len() {
                let line_x1 = item_right + 8.0;
                let line_x2 = item_right + gap - 8.0;
                if line_x2 > line_x1 {
                    p.hline(
                        line_x1..=line_x2,
                        cy,
                        Stroke::new(1.5, if done { t.success } else { t.border_muted }),
                    );
                }
            }
            x = item_right + gap;
        }
    }

    fn draw_install_flow(&mut self, ui: &mut Ui) {
        self.draw_stepper(ui);
        let t = self.theme.clone();
        let lang = self.lang;

        Frame::new()
            .inner_margin(Margin::symmetric(22, 14))
            .show(ui, |ui| {
                let content_w = ui.available_width();
                match self.step {
                    Step::Welcome => {
                        Frame::new()
                            .fill(t.bg_muted)
                            .stroke(Stroke::new(1.0, t.border_default))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_width((content_w - 30.0).max(100.0));
                                ui.label(
                                    RichText::new("GitHub-d")
                                        .font(bold(15.5))
                                        .color(t.fg_default),
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(tr(
                                        lang,
                                        "轻量级跨平台 GitHub 原生桌面客户端（Rust + egui + Primer 设计语言）",
                                    ))
                                    .font(prop(12.5))
                                    .color(t.fg_muted),
                                );
                            });
                        ui.add_space(10.0);

                        // 自适应剩余高度，留足下方协议勾选框空间
                        let lic_h = (ui.available_height() - 48.0).max(110.0);
                        Frame::new()
                            .fill(t.bg_inset)
                            .stroke(Stroke::new(1.0, t.border_default))
                            .corner_radius(6)
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_width((content_w - 26.0).max(100.0));
                                ScrollArea::vertical()
                                    .id_salt("license_scroll")
                                    .max_height(lic_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(install::LICENSE_TXT)
                                                .font(mono(11.0))
                                                .color(t.fg_muted),
                                        );
                                    });
                            });
                        ui.add_space(10.0);
                        ui.checkbox(
                            &mut self.agreed_license,
                            RichText::new(tr(lang, "我已阅读并同意 MIT 开源协议"))
                                .font(prop(12.5))
                                .color(t.fg_default),
                        );
                    }
                    Step::Options => {
                        ui.label(
                            RichText::new(tr(lang, "安装目录"))
                                .font(bold(13.0))
                                .color(t.fg_default),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let btn_w = 92.0;
                            let gap = 8.0;
                            let input_w = (content_w - btn_w - gap).max(200.0);
                            ui.add_sized(
                                vec2(input_w, 32.0),
                                TextEdit::singleline(&mut self.opts.install_dir)
                                    .font(mono(12.0))
                                    .align(Align2::LEFT_CENTER),
                            );
                            ui.add_space(gap);
                            if primer_btn_w(ui, tr(lang, "浏览…"), &t, false, true, btn_w).clicked()
                            {
                                if let Some(dir) = install::pick_folder(&self.opts.install_dir) {
                                    self.opts.install_dir = dir;
                                }
                            }
                        });
                        if install::existing_installed_exe(&self.opts.install_dir) {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(tr(
                                    lang,
                                    "检测到目标目录已存在旧版本，安装时将自动覆盖升级。",
                                ))
                                .font(prop(12.0))
                                .color(t.accent_fg),
                            );
                        }
                        ui.add_space(14.0);
                        Frame::new()
                            .fill(t.bg_muted)
                            .stroke(Stroke::new(1.0, t.border_default))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(14, 14))
                            .show(ui, |ui| {
                                ui.set_width((content_w - 30.0).max(100.0));
                                ui.checkbox(
                                    &mut self.opts.create_desktop_shortcut,
                                    RichText::new(tr(lang, "创建桌面快捷方式"))
                                        .font(prop(12.5))
                                        .color(t.fg_default),
                                );
                                ui.add_space(8.0);
                                ui.checkbox(
                                    &mut self.opts.create_start_menu,
                                    RichText::new(tr(lang, "添加到开始菜单 / 应用启动器"))
                                        .font(prop(12.5))
                                        .color(t.fg_default),
                                );
                                ui.add_space(8.0);
                                ui.checkbox(
                                    &mut self.opts.register_uninstaller,
                                    RichText::new(tr(
                                        lang,
                                        "注册系统「应用和功能」卸载入口（推荐）",
                                    ))
                                    .font(prop(12.5))
                                    .color(t.fg_default),
                                );
                            });
                    }
                    Step::Installing => {
                        ui.label(
                            RichText::new(if self.err_msg.is_some() {
                                tr(lang, "安装失败")
                            } else {
                                tr(lang, "正在安装 GitHub-d，请稍候…")
                            })
                            .font(bold(14.0))
                            .color(if self.err_msg.is_some() {
                                t.danger
                            } else {
                                t.fg_default
                            }),
                        );
                        ui.add_space(10.0);
                        draw_progress_bar(ui, self.progress, &t);
                        ui.add_space(12.0);
                        let log_h = (ui.available_height() - if self.err_msg.is_some() { 36.0 } else { 8.0 }).max(140.0);
                        draw_log_box(ui, &self.logs, log_h, &t);
                        if let Some(err) = self.err_msg.clone() {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&err).font(prop(12.0)).color(t.danger));
                        }
                    }
                    Step::Done => {
                        Frame::new()
                            .fill(t.success_muted)
                            .stroke(Stroke::new(1.0, t.success))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(16, 14))
                            .show(ui, |ui| {
                                ui.set_width((content_w - 34.0).max(100.0));
                                ui.label(
                                    RichText::new(tr(lang, "GitHub-d 安装完成！"))
                                        .font(bold(15.5))
                                        .color(t.success),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(&self.opts.install_dir)
                                        .font(mono(12.0))
                                        .color(t.fg_default),
                                );
                            });
                        ui.add_space(12.0);
                        let log_h = (ui.available_height() - 8.0).max(140.0);
                        draw_log_box(ui, &self.logs, log_h, &t);
                    }
                }
            });
    }

    fn draw_uninstall_flow(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let lang = self.lang;
        Frame::new()
            .inner_margin(Margin::symmetric(22, 16))
            .show(ui, |ui| {
                let content_w = ui.available_width();
                Frame::new()
                    .fill(t.bg_muted)
                    .stroke(Stroke::new(1.0, t.border_default))
                    .corner_radius(8)
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.set_width((content_w - 30.0).max(100.0));
                        ui.label(
                            RichText::new(tr(lang, "确认卸载 GitHub-d"))
                                .font(bold(15.5))
                                .color(t.fg_default),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(self.uninstall_dir.to_string_lossy().as_ref())
                                .font(mono(12.0))
                                .color(t.fg_muted),
                        );
                    });
                ui.add_space(12.0);
                if self.uninstall_started {
                    draw_progress_bar(ui, self.progress, &t);
                    ui.add_space(10.0);
                    let log_h = (ui.available_height() - 8.0).max(140.0);
                    draw_log_box(ui, &self.logs, log_h, &t);
                }
            });
    }
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_events();
        let t = self.theme.clone();
        ui.painter().rect_filled(ui.max_rect(), 0.0, t.bg_default);

        self.draw_header(ui);
        self.draw_footer(ui);

        egui::CentralPanel::default()
            .frame(Frame::new().fill(t.bg_default))
            .show(ui, |ui| match self.mode {
                AppMode::Install => self.draw_install_flow(ui),
                AppMode::Uninstall => self.draw_uninstall_flow(ui),
            });

        if !self.uncloaked {
            self.uncloaked = true;
            self.win.set_cloak(false);
        }
    }
}

fn chip_btn(ui: &mut Ui, label: &str, selected: bool, t: &Theme) -> egui::Response {
    let f = prop(11.5);
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_string(), f.clone(), t.fg_default)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 14.0, 22.0), Sense::click());
    let bg = if selected {
        t.accent_muted
    } else if resp.hovered() {
        t.btn_bg_hover
    } else {
        t.btn_bg
    };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(11), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(
            1.0,
            if selected {
                t.accent_emphasis
            } else {
                t.border_default
            },
        ),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        f,
        if selected { t.accent_fg } else { t.fg_muted },
    );
    resp
}

fn primer_btn(ui: &mut Ui, label: &str, t: &Theme, primary: bool, enabled: bool) -> egui::Response {
    let f = bold(12.5);
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_string(), f.clone(), t.fg_default)
        .size()
        .x;
    primer_btn_w(ui, label, t, primary, enabled, (tw + 28.0).max(88.0))
}

fn primer_btn_w(
    ui: &mut Ui,
    label: &str,
    t: &Theme,
    primary: bool,
    enabled: bool,
    width: f32,
) -> egui::Response {
    let f = bold(12.5);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), sense);
    let bg = if !enabled {
        t.btn_bg
    } else if primary {
        if resp.hovered() {
            t.btn_primary_bg_hover
        } else {
            t.btn_primary_bg
        }
    } else if resp.hovered() {
        t.btn_bg_hover
    } else {
        t.btn_bg
    };
    let fg = if !enabled {
        t.fg_muted
    } else if primary {
        t.btn_primary_fg
    } else {
        t.btn_fg
    };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(6), bg);
    if !primary || !enabled {
        p.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, t.btn_border),
            StrokeKind::Inside,
        );
    }
    p.text(rect.center(), Align2::CENTER_CENTER, label, f, fg);
    resp
}

fn danger_btn(ui: &mut Ui, label: &str, t: &Theme) -> egui::Response {
    let f = bold(12.5);
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_string(), f.clone(), t.fg_default)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(vec2((tw + 28.0).max(120.0), 32.0), Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(220, 60, 55)
    } else {
        t.danger
    };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.text(rect.center(), Align2::CENTER_CENTER, label, f, Color32::WHITE);
    resp
}

fn draw_progress_bar(ui: &mut Ui, progress: f32, t: &Theme) {
    let pct = progress.clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        let bar_w = (ui.available_width() - 48.0).max(160.0);
        let (rect, _) = ui.allocate_exact_size(vec2(bar_w, 12.0), Sense::hover());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, CornerRadius::same(6), t.bg_inset);
        p.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(1.0, t.border_default),
            StrokeKind::Inside,
        );
        if pct > 0.01 {
            let fill_w = (rect.width() * pct).max(10.0);
            let fill_r = egui::Rect::from_min_size(rect.min, vec2(fill_w, rect.height()));
            p.rect_filled(fill_r, CornerRadius::same(6), t.success);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{:.0}%", pct * 100.0))
                    .font(mono(12.0))
                    .color(t.fg_default),
            );
        });
    });
}

fn draw_log_box(ui: &mut Ui, logs: &[String], h: f32, t: &Theme) {
    let box_w = ui.available_width();
    Frame::new()
        .fill(t.bg_inset)
        .stroke(Stroke::new(1.0, t.border_default))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width((box_w - 22.0).max(100.0));
            ScrollArea::vertical()
                .id_salt("install_log_scroll")
                .max_height(h)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in logs {
                        ui.label(RichText::new(line).font(mono(11.0)).color(t.fg_muted));
                    }
                });
        });
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let load_first = |paths: &[&str]| -> Option<Arc<egui::FontData>> {
        paths
            .iter()
            .find_map(|p| std::fs::read(p).ok())
            .map(|b| Arc::new(egui::FontData::from_owned(b)))
    };

    #[cfg(windows)]
    let (ui_p, bold_p, mono_p, cjk_p, cjk_b, ja_p, sym_p): (
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
    ) = (
        &[r"C:\Windows\Fonts\Roboto-Regular.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
        &[r"C:\Windows\Fonts\Roboto-Bold.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
        &[r"C:\Windows\Fonts\RobotoMono-Regular.ttf", r"C:\Windows\Fonts\CascadiaMono.ttf"],
        &[r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\Deng.ttf"],
        &[r"C:\Windows\Fonts\Dengb.ttf", r"C:\Windows\Fonts\simhei.ttf"],
        &[r"C:\Windows\Fonts\YuGothR.ttc", r"C:\Windows\Fonts\meiryo.ttc"],
        &[r"C:\Windows\Fonts\seguisym.ttf", r"C:\Windows\Fonts\seguiemj.ttf"],
    );

    #[cfg(target_os = "macos")]
    let (ui_p, bold_p, mono_p, cjk_p, cjk_b, ja_p, sym_p): (
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
    ) = (
        &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/HelveticaNeue.ttc"],
        &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/HelveticaNeue.ttc"],
        &["/System/Library/Fonts/SFNSMono.ttf", "/System/Library/Fonts/Menlo.ttc"],
        &["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"],
        &["/System/Library/Fonts/PingFang.ttc"],
        &["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc"],
        &["/System/Library/Fonts/Apple Symbols.ttf"],
    );

    #[cfg(all(unix, not(target_os = "macos")))]
    let (ui_p, bold_p, mono_p, cjk_p, cjk_b, ja_p, sym_p): (
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
    ) = (
        &["/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"],
        &["/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"],
        &["/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"],
        &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"],
        &["/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"],
        &[],
        &["/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf"],
    );

    if let Some(f) = load_first(ui_p) {
        fonts.font_data.insert("ui".to_owned(), f);
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "ui".to_owned());
    }
    if let Some(f) = load_first(bold_p) {
        fonts.font_data.insert("uibold".to_owned(), f);
        fonts.families.entry(FontFamily::Name("bold".into())).or_default().push("uibold".to_owned());
    }
    if let Some(f) = load_first(mono_p) {
        fonts.font_data.insert("code".to_owned(), f);
        fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "code".to_owned());
    }
    if let Some(f) = load_first(cjk_p) {
        fonts.font_data.insert("cjk".to_owned(), f);
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push("cjk".to_owned());
        }
    }
    if let Some(f) = load_first(cjk_b) {
        fonts.font_data.insert("cjk_bold".to_owned(), f);
        fonts.families.entry(FontFamily::Name("bold".into())).or_default().push("cjk_bold".to_owned());
    }
    if let Some(f) = load_first(ja_p) {
        fonts.font_data.insert("ja".to_owned(), f);
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push("ja".to_owned());
        }
    }
    if let Some(f) = load_first(sym_p) {
        fonts.font_data.insert("sym".to_owned(), f);
        for fam in [FontFamily::Proportional, FontFamily::Monospace, FontFamily::Name("bold".into())] {
            fonts.families.entry(fam).or_default().push("sym".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(install::ICON_PNG).ok()?;
    let rgba = img.to_rgba8();
    Some(egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--selftest") {
        match install::verify_payload() {
            Ok(bytes) => {
                println!(
                    "安装器自检通过：version={} payload_gz={} bytes extracted={} bytes",
                    install::APP_VERSION,
                    install::PAYLOAD_GZ.len(),
                    bytes
                );
                return Ok(());
            }
            Err(e) => {
                eprintln!("安装器自检失败：{e}");
                std::process::exit(1);
            }
        }
    }

    let is_uninstall = args.iter().any(|a| a == "--uninstall");
    let uninstall_dir = args
        .windows(2)
        .find(|w| w[0] == "--dir")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or_else(|| PathBuf::from(install::default_install_dir()));
    let mode = if is_uninstall {
        AppMode::Uninstall
    } else {
        AppMode::Install
    };

    let mut vp = egui::ViewportBuilder::default()
        .with_title("GitHub-d Setup")
        .with_inner_size([660.0, 500.0])
        .with_resizable(false);
    if let Some(ic) = load_window_icon() {
        vp = vp.with_icon(Arc::new(ic));
    }

    let opts = eframe::NativeOptions {
        viewport: vp,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "github-d-setup",
        opts,
        Box::new(move |cc| {
            let win = WinSurface::from_cc(cc);
            win.set_cloak(true);
            Ok(Box::new(SetupApp::new(cc, mode, uninstall_dir)))
        }),
    )
}
