#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod i18n;
mod install;
mod theme;

use eframe::egui::{
    self, vec2, Align, Align2, Color32, CornerRadius, FontFamily, Frame, Layout, Margin,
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
        Frame::new()
            .fill(t.bg_muted)
            .inner_margin(Margin::symmetric(18, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (lr, _) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                    if let Some(tex) = &self.logo {
                        egui::Image::new((tex.id(), vec2(26.0, 26.0)))
                            .tint(t.fg_default)
                            .paint_at(ui, lr);
                    } else {
                        ui.painter_at(lr)
                            .circle_filled(lr.center(), 12.0, t.fg_default);
                    }
                    ui.add_space(6.0);
                    let title_key = if self.mode == AppMode::Uninstall {
                        "GitHub-d 卸载程序"
                    } else {
                        "GitHub-d 安装向导"
                    };
                    ui.label(
                        RichText::new(tr(lang, title_key))
                            .font(bold(15.5))
                            .color(t.fg_default),
                    );
                    Frame::new()
                        .fill(t.accent_muted)
                        .corner_radius(10)
                        .inner_margin(Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("v{}", install::APP_VERSION))
                                    .font(mono(11.0))
                                    .color(t.accent_fg),
                            );
                        });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let theme_lbl = if t.mode == Mode::Dark {
                            "Light"
                        } else {
                            "Dark"
                        };
                        if chip_btn(ui, theme_lbl, false, &t).clicked() {
                            want_toggle_theme = true;
                        }
                        ui.add_space(4.0);
                        for l in UiLang::ALL.into_iter().rev() {
                            if chip_btn(ui, l.short_name(), self.lang == l, &t).clicked() {
                                self.lang = l;
                            }
                        }
                    });
                });
            });
        if want_toggle_theme {
            self.toggle_theme(ui.ctx());
        }
        let y = ui.cursor().top();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            y,
            Stroke::new(1.0, t.border_default),
        );
    }

    fn draw_stepper(&self, ui: &mut Ui) {
        let t = &self.theme;
        let lang = self.lang;
        let steps = [
            (Step::Welcome, "1", tr(lang, "欢迎与协议")),
            (Step::Options, "2", tr(lang, "安装选项")),
            (Step::Installing, "3", tr(lang, "正在安装")),
            (Step::Done, "4", tr(lang, "完成")),
        ];
        let cur_idx = match self.step {
            Step::Welcome => 0usize,
            Step::Options => 1,
            Step::Installing => 2,
            Step::Done => 3,
        };

        Frame::new()
            .fill(t.bg_default)
            .inner_margin(Margin::symmetric(20, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, (_, num, label)) in steps.iter().enumerate() {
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
                        let (dr, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
                        let dp = ui.painter_at(dr);
                        dp.circle_filled(dr.center(), 9.5, dot_bg);
                        if !done && !active {
                            dp.circle_stroke(
                                dr.center(),
                                9.5,
                                Stroke::new(1.0, t.border_default),
                            );
                        }
                        dp.text(
                            dr.center(),
                            Align2::CENTER_CENTER,
                            if done { "✓" } else { num },
                            bold(10.5),
                            dot_fg,
                        );
                        ui.label(
                            RichText::new(*label)
                                .font(if active { bold(12.0) } else { prop(12.0) })
                                .color(if active || done {
                                    t.fg_default
                                } else {
                                    t.fg_muted
                                }),
                        );
                        if i + 1 < steps.len() {
                            let (lr, _) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::hover());
                            ui.painter_at(lr).hline(
                                lr.left() + 2.0..=lr.right() - 2.0,
                                lr.center().y,
                                Stroke::new(1.5, if done { t.success } else { t.border_muted }),
                            );
                        }
                    }
                });
            });
        let y = ui.cursor().top();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            y,
            Stroke::new(1.0, t.border_muted),
        );
    }

    fn draw_install_flow(&mut self, ui: &mut Ui) {
        self.draw_stepper(ui);
        let t = self.theme.clone();
        let lang = self.lang;

        Frame::new()
            .inner_margin(Margin::symmetric(22, 16))
            .show(ui, |ui| match self.step {
                Step::Welcome => {
                    Frame::new()
                        .fill(t.bg_muted)
                        .stroke(Stroke::new(1.0, t.border_default))
                        .corner_radius(8)
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("GitHub-d")
                                    .font(bold(16.0))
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

                    Frame::new()
                        .fill(t.bg_inset)
                        .stroke(Stroke::new(1.0, t.border_default))
                        .corner_radius(6)
                        .inner_margin(Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ScrollArea::vertical()
                                .id_salt("license_scroll")
                                .max_height(185.0)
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
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let next_btn = ui.add_enabled(
                            self.agreed_license,
                            egui::Button::new(
                                RichText::new(tr(lang, "下一步"))
                                    .font(bold(12.5))
                                    .color(t.btn_primary_fg),
                            )
                            .fill(if self.agreed_license {
                                t.btn_primary_bg
                            } else {
                                t.btn_bg
                            })
                            .corner_radius(6)
                            .min_size(vec2(96.0, 32.0)),
                        );
                        if next_btn.clicked() {
                            self.step = Step::Options;
                        }
                    });
                }
                Step::Options => {
                    ui.label(
                        RichText::new(tr(lang, "安装目录"))
                            .font(bold(13.0))
                            .color(t.fg_default),
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let w = (ui.available_width() - 96.0).max(200.0);
                        ui.add(
                            TextEdit::singleline(&mut self.opts.install_dir)
                                .desired_width(w)
                                .font(mono(12.0)),
                        );
                        if primer_btn(ui, tr(lang, "浏览…"), &t, false).clicked() {
                            if let Some(dir) = install::pick_folder(&self.opts.install_dir) {
                                self.opts.install_dir = dir;
                            }
                        }
                    });
                    if install::existing_installed_exe(&self.opts.install_dir) {
                        ui.add_space(6.0);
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
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.checkbox(
                                &mut self.opts.create_desktop_shortcut,
                                RichText::new(tr(lang, "创建桌面快捷方式"))
                                    .font(prop(12.5))
                                    .color(t.fg_default),
                            );
                            ui.add_space(6.0);
                            ui.checkbox(
                                &mut self.opts.create_start_menu,
                                RichText::new(tr(lang, "添加到开始菜单 / 应用启动器"))
                                    .font(prop(12.5))
                                    .color(t.fg_default),
                            );
                            ui.add_space(6.0);
                            ui.checkbox(
                                &mut self.opts.register_uninstaller,
                                RichText::new(tr(lang, "注册系统「应用和功能」卸载入口（推荐）"))
                                    .font(prop(12.5))
                                    .color(t.fg_default),
                            );
                        });
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        if primer_btn(ui, tr(lang, "上一步"), &t, false).clicked() {
                            self.step = Step::Welcome;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primer_btn(ui, tr(lang, "开始安装"), &t, true).clicked() {
                                self.step = Step::Installing;
                                self.progress = 0.02;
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
                    draw_log_box(ui, &self.logs, 210.0, &t);
                    if let Some(err) = self.err_msg.clone() {
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&err).font(prop(12.0)).color(t.danger));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primer_btn(ui, tr(lang, "上一步"), &t, false).clicked() {
                                    self.step = Step::Options;
                                    self.err_msg = None;
                                }
                            });
                        });
                    }
                }
                Step::Done => {
                    Frame::new()
                        .fill(t.success_muted)
                        .stroke(Stroke::new(1.0, t.success))
                        .corner_radius(8)
                        .inner_margin(Margin::symmetric(16, 14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                RichText::new(tr(lang, "GitHub-d 安装完成！"))
                                    .font(bold(16.0))
                                    .color(t.success),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(&self.opts.install_dir)
                                    .font(mono(12.0))
                                    .color(t.fg_default),
                            );
                        });
                    ui.add_space(12.0);
                    draw_log_box(ui, &self.logs, 165.0, &t);
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if primer_btn(ui, tr(lang, "打开目录"), &t, false).clicked() {
                            install::open_dir(&self.opts.install_dir);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if primer_btn(ui, tr(lang, "立即启动 GitHub-d"), &t, true).clicked() {
                                install::launch_installed(&self.opts.install_dir);
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            if primer_btn(ui, tr(lang, "完成"), &t, false).clicked() {
                                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        });
                    });
                }
            });
    }

    fn draw_uninstall_flow(&mut self, ui: &mut Ui) {
        let t = self.theme.clone();
        let lang = self.lang;
        Frame::new()
            .inner_margin(Margin::symmetric(22, 18))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr(lang, "确认卸载 GitHub-d"))
                        .font(bold(16.0))
                        .color(t.fg_default),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(self.uninstall_dir.to_string_lossy().as_ref())
                        .font(mono(12.0))
                        .color(t.fg_muted),
                );
                ui.add_space(12.0);
                if self.uninstall_started {
                    draw_progress_bar(ui, self.progress, &t);
                    ui.add_space(10.0);
                    draw_log_box(ui, &self.logs, 195.0, &t);
                    if self.finished_ok {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr(lang, "卸载完成，目录将在退出后自动清理。"))
                                    .font(prop(12.5))
                                    .color(t.success),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if primer_btn(ui, tr(lang, "完成"), &t, true).clicked() {
                                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });
                        });
                    }
                } else {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        let danger_btn = egui::Button::new(
                            RichText::new(tr(lang, "确认卸载 GitHub-d"))
                                .font(bold(12.5))
                                .color(Color32::WHITE),
                        )
                        .fill(t.danger)
                        .corner_radius(6)
                        .min_size(vec2(140.0, 32.0));
                        if ui.add(danger_btn).clicked() {
                            self.uninstall_started = true;
                            install::spawn_uninstall(
                                self.uninstall_dir.clone(),
                                self.tx.clone(),
                                ui.ctx().clone(),
                            );
                        }
                    });
                }
            });
    }
}

impl eframe::App for SetupApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_events();
        let t = self.theme.clone();
        ui.painter().rect_filled(ui.max_rect(), 0.0, t.bg_default);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(t.bg_default))
            .show(ui, |ui| {
                self.draw_header(ui);
                match self.mode {
                    AppMode::Install => self.draw_install_flow(ui),
                    AppMode::Uninstall => self.draw_uninstall_flow(ui),
                }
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

fn primer_btn(ui: &mut Ui, label: &str, t: &Theme, primary: bool) -> egui::Response {
    let f = bold(12.5);
    let tw = ui
        .painter()
        .layout_no_wrap(label.to_string(), f.clone(), t.fg_default)
        .size()
        .x;
    let (rect, resp) = ui.allocate_exact_size(vec2((tw + 26.0).max(84.0), 32.0), Sense::click());
    let bg = if primary {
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
    let fg = if primary { t.btn_primary_fg } else { t.btn_fg };
    let p = ui.painter_at(rect);
    p.rect_filled(rect, CornerRadius::same(6), bg);
    if !primary {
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

fn draw_progress_bar(ui: &mut Ui, progress: f32, t: &Theme) {
    let pct = progress.clamp(0.0, 1.0);
    ui.horizontal(|ui| {
        let bar_w = (ui.available_width() - 52.0).max(160.0);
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
        ui.label(
            RichText::new(format!("{:.0}%", pct * 100.0))
                .font(mono(12.0))
                .color(t.fg_default),
        );
    });
}

fn draw_log_box(ui: &mut Ui, logs: &[String], h: f32, t: &Theme) {
    Frame::new()
        .fill(t.bg_inset)
        .stroke(Stroke::new(1.0, t.border_default))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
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
    let (ui_p, bold_p, mono_p, cjk_p, cjk_b, ja_p): (&[&str], &[&str], &[&str], &[&str], &[&str], &[&str]) = (
        &[r"C:\Windows\Fonts\Roboto-Regular.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
        &[r"C:\Windows\Fonts\Roboto-Bold.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
        &[r"C:\Windows\Fonts\RobotoMono-Regular.ttf", r"C:\Windows\Fonts\CascadiaMono.ttf"],
        &[r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\Deng.ttf"],
        &[r"C:\Windows\Fonts\Dengb.ttf", r"C:\Windows\Fonts\simhei.ttf"],
        &[r"C:\Windows\Fonts\YuGothR.ttc", r"C:\Windows\Fonts\meiryo.ttc"],
    );

    #[cfg(target_os = "macos")]
    let (ui_p, bold_p, mono_p, cjk_p, cjk_b, ja_p): (&[&str], &[&str], &[&str], &[&str], &[&str], &[&str]) = (
        &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/HelveticaNeue.ttc"],
        &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/HelveticaNeue.ttc"],
        &["/System/Library/Fonts/SFNSMono.ttf", "/System/Library/Fonts/Menlo.ttc"],
        &["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"],
        &["/System/Library/Fonts/PingFang.ttc"],
        &["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc"],
    );

    #[cfg(all(unix, not(target_os = "macos")))]
    let (ui_p, bold_p, mono_p, cjk_p, cjk_b, ja_p): (&[&str], &[&str], &[&str], &[&str], &[&str], &[&str]) = (
        &["/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"],
        &["/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"],
        &["/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf"],
        &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"],
        &["/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc"],
        &[],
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
        .with_inner_size([640.0, 480.0])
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
