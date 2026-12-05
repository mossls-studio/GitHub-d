//! GitHub-d：GitHub 第三方桌面客户端。
//!
//! 入口只做三件事：装字体、起窗口、把界面交给 `app::App`。
//!
//! 开发参数：
//! - `--selftest`：不起窗口，跑一遍数据层（取 token → 仓库 → 列表 → 详情）并打印结果
//! - `--shot <路径>`：界面就绪后把窗口存成 BMP 然后退出（配合 `--shot-delay-ms`）

mod api;
mod app;
mod icons;
mod md;
mod model;
mod shot;
mod theme;

use eframe::egui::{self, FontFamily};
use std::sync::Arc;
use std::time::Instant;

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let load = |path: &str| -> Option<Arc<egui::FontData>> {
        std::fs::read(path)
            .ok()
            .map(|b| Arc::new(egui::FontData::from_owned(b)))
    };

    // 正文：Segoe UI（Primer 在 Windows 上的界面字体）
    if let Some(f) = load(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts.font_data.insert("ui".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".to_owned());
    }

    // 粗体：单独一族，供标题与强调用
    if let Some(f) = load(r"C:\Windows\Fonts\segoeuib.ttf") {
        fonts.font_data.insert("uibold".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Name("bold".into()))
            .or_default()
            .push("uibold".to_owned());
    }

    // 等宽：Cascadia Mono
    if let Some(f) = load(r"C:\Windows\Fonts\CascadiaMono.ttf") {
        fonts.font_data.insert("code".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "code".to_owned());
    }

    // 中文兜底：等线
    if let Some(f) = load(r"C:\Windows\Fonts\Deng.ttf") {
        fonts.font_data.insert("cjk".to_owned(), f);
        for fam in [
            FontFamily::Proportional,
            FontFamily::Monospace,
            FontFamily::Name("bold".into()),
        ] {
            fonts.families.entry(fam).or_default().push("cjk".to_owned());
        }
    }

    ctx.set_fonts(fonts);
}

/// 数据层自检：不起窗口，只验证 token、三个 GraphQL 查询与解析
fn selftest() {
    let tok = match api::token_from_git() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("取 token 失败：{e}");
            std::process::exit(1);
        }
    };
    println!("token 长度 {}（不打印内容）", tok.len());

    let c = api::Client::new(tok);

    let t = Instant::now();
    let (login, repos) = match c.repos() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("仓库列表失败：{e}");
            std::process::exit(1);
        }
    };
    println!(
        "仓库：login={} 数量={} 耗时={} ms",
        login,
        repos.len(),
        t.elapsed().as_millis()
    );
    for r in repos.iter().take(3) {
        println!(
            "  {} ★{} issue {} PR {}{}",
            r.name_with_owner,
            r.stars,
            r.open_issues,
            r.open_prs,
            if r.is_private { " [私有]" } else { "" }
        );
    }

    let Some(first) = repos.first() else {
        println!("没有仓库，结束");
        return;
    };

    let t = Instant::now();
    let items = match c.items(&first.owner, &first.name, true, false) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("列表失败：{e}");
            std::process::exit(1);
        }
    };
    println!(
        "列表：{} issue={} PR={} 条目={} 耗时={} ms",
        first.name_with_owner,
        items.issue_total,
        items.pr_total,
        items.items.len(),
        t.elapsed().as_millis()
    );

    let (owner, name, number) = match items.items.first() {
        Some(it) => (first.owner.clone(), first.name.clone(), it.number),
        None => ("rust-lang".to_string(), "rust".to_string(), 1u64),
    };

    let t = Instant::now();
    match c.detail(&owner, &name, number) {
        Ok(d) => println!(
            "详情：{}/{}#{} 「{}」 状态={:?} 评论={} 正文 {} 字 耗时={} ms",
            owner,
            name,
            d.number,
            d.title,
            d.state,
            d.comment_total,
            d.body.chars().count(),
            t.elapsed().as_millis()
        ),
        Err(e) => {
            eprintln!("详情失败：{e}");
            std::process::exit(1);
        }
    }

    println!("数据层自检通过");
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--selftest") {
        selftest();
        return Ok(());
    }

    let shot_path = args
        .windows(2)
        .find(|w| w[0] == "--shot")
        .map(|w| w[1].clone());
    let shot_delay = args
        .windows(2)
        .find(|w| w[0] == "--shot-delay-ms")
        .and_then(|w| w[1].parse::<u64>().ok())
        .unwrap_or(6000);
    let force_repo = args
        .windows(2)
        .find(|w| w[0] == "--repo")
        .map(|w| w[1].clone());
    let light = args.iter().any(|a| a == "--light");

    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1320.0, 820.0])
            .with_min_inner_size([960.0, 600.0])
            .with_resizable(true)
            .with_title("GitHub-d"),
        ..Default::default()
    };

    eframe::run_native(
        "github-d",
        opts,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(app::App::new(
                cc,
                shot_path.clone(),
                shot_delay,
                force_repo.clone(),
                light,
            )))
        }),
    )
}
