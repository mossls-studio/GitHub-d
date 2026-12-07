//! GitHub-d：GitHub 第三方桌面客户端。
//!
//! 入口只做三件事：装字体、起窗口、把界面交给 `app::App`。
//!
//! 开发参数：
//! - `--selftest`：不起窗口，跑一遍数据层（取 token → 仓库 → 列表 → 详情）并打印结果
//! - `--shot <路径>`：界面就绪后把窗口存成 BMP 然后退出（配合 `--shot-delay-ms`）

mod api;
mod app;
mod cache;
mod diff;
mod dock;
mod download;
mod i18n;
mod icons;
mod img;
mod md;
mod model;
mod shot;
mod state;
mod theme;
mod timing;
mod translate;
mod win;

use eframe::egui::{self, FontFamily};
use std::sync::mpsc::channel;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let load_first = |paths: &[&str]| -> Option<Arc<egui::FontData>> {
        paths
            .iter()
            .find_map(|p| std::fs::read(p).ok())
            .map(|b| Arc::new(egui::FontData::from_owned(b)))
    };

    #[cfg(windows)]
    let (ui_paths, bold_paths, mono_paths, cjk_paths, cjk_bold_paths, ja_paths, ja_bold_paths, sym_paths): (
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
    ) = (
        &[r"C:\Windows\Fonts\Roboto-Regular.ttf", r"C:\Windows\Fonts\segoeui.ttf"],
        &[r"C:\Windows\Fonts\Roboto-Bold.ttf", r"C:\Windows\Fonts\Roboto-Medium.ttf", r"C:\Windows\Fonts\segoeuib.ttf"],
        &[r"C:\Windows\Fonts\RobotoMono-Regular.ttf", r"C:\Windows\Fonts\CascadiaMono.ttf"],
        &[r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\Deng.ttf"],
        &[r"C:\Windows\Fonts\Dengb.ttf", r"C:\Windows\Fonts\simhei.ttf", r"C:\Windows\Fonts\msyh.ttc"],
        &[r"C:\Windows\Fonts\YuGothR.ttc", r"C:\Windows\Fonts\meiryo.ttc"],
        &[r"C:\Windows\Fonts\YuGothB.ttc", r"C:\Windows\Fonts\meiryob.ttc"],
        &[r"C:\Windows\Fonts\seguiemj.ttf", r"C:\Windows\Fonts\seguisym.ttf"],
    );

    #[cfg(target_os = "macos")]
    let (ui_paths, bold_paths, mono_paths, cjk_paths, cjk_bold_paths, ja_paths, ja_bold_paths, sym_paths): (
        &[&str],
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
        &[
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
        ],
        &[
            "/System/Library/Fonts/PingFang.ttc",
            "/System/Library/Fonts/STHeiti Medium.ttc",
        ],
        &[
            "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
            "/System/Library/Fonts/Hiragino Sans GB.ttc",
        ],
        &["/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc"],
        &[
            "/System/Library/Fonts/Apple Color Emoji.ttc",
            "/System/Library/Fonts/Apple Symbols.ttf",
        ],
    );

    #[cfg(all(unix, not(target_os = "macos")))]
    let (ui_paths, bold_paths, mono_paths, cjk_paths, cjk_bold_paths, ja_paths, ja_bold_paths, sym_paths): (
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
        &[&str],
    ) = (
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ],
        &[
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
        ],
        &[
            "/usr/share/fonts/truetype/noto/NotoSansMono-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        ],
        &[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        ],
        &[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Bold.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        ],
        &[],
        &[],
        &[
            "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
            "/usr/share/fonts/truetype/noto/NotoSansSymbols2-Regular.ttf",
        ],
    );

    if let Some(f) = load_first(ui_paths) {
        fonts.font_data.insert("ui".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Proportional)
            .or_default()
            .insert(0, "ui".to_owned());
    }
    if let Some(f) = load_first(bold_paths) {
        fonts.font_data.insert("uibold".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Name("bold".into()))
            .or_default()
            .push("uibold".to_owned());
    }
    if let Some(f) = load_first(mono_paths) {
        fonts.font_data.insert("code".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Monospace)
            .or_default()
            .insert(0, "code".to_owned());
    }
    if let Some(f) = load_first(cjk_paths) {
        fonts.font_data.insert("cjk".to_owned(), f);
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push("cjk".to_owned());
        }
    }
    if let Some(f) = load_first(cjk_bold_paths) {
        fonts.font_data.insert("cjk_bold".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Name("bold".into()))
            .or_default()
            .push("cjk_bold".to_owned());
    }
    if let Some(f) = load_first(ja_paths) {
        fonts.font_data.insert("ja".to_owned(), f);
        for fam in [FontFamily::Proportional, FontFamily::Monospace] {
            fonts.families.entry(fam).or_default().push("ja".to_owned());
        }
    }
    if let Some(f) = load_first(ja_bold_paths) {
        fonts.font_data.insert("ja_bold".to_owned(), f);
        fonts
            .families
            .entry(FontFamily::Name("bold".into()))
            .or_default()
            .push("ja_bold".to_owned());
    }
    for (idx, p) in sym_paths.iter().enumerate() {
        if let Ok(b) = std::fs::read(p) {
            let key = format!("sym_{idx}");
            fonts.font_data.insert(key.clone(), Arc::new(egui::FontData::from_owned(b)));
            for fam in [
                FontFamily::Proportional,
                FontFamily::Monospace,
                FontFamily::Name("bold".into()),
            ] {
                fonts.families.entry(fam).or_default().push(key.clone());
            }
        }
    }

    ctx.set_fonts(fonts);
    timing::mark("字体：set_fonts 完成");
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
    let (viewer, repos) = match c.repos() {
        Ok(v) => v,
        Err(e) => {
            eprintln!("仓库列表失败：{e}");
            std::process::exit(1);
        }
    };
    println!(
        "仓库：login={} 数量={} 耗时={} ms",
        viewer.login,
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

    // 顺带验一下 PR 文件变更与 ETag 304 接口
    let pr_target = items
        .items
        .iter()
        .find(|it| it.kind == model::ItemKind::PullRequest)
        .map(|it| (first.owner.clone(), first.name.clone(), it.number))
        .or_else(|| {
            c.items("rust-lang", "rust", true, false)
                .ok()
                .and_then(|p| {
                    p.items
                        .into_iter()
                        .find(|it| it.kind == model::ItemKind::PullRequest)
                        .map(|it| ("rust-lang".to_string(), "rust".to_string(), it.number))
                })
        });
    if let Some((po, pn, pnum)) = pr_target {
        let t = Instant::now();
        match c.pr_files(&po, &pn, pnum, None) {
            Ok(api::PrFilesResp::Fresh { files, etag }) => {
                println!(
                    "PR文件：{po}/{pn}#{pnum} 文件数={} etag={} 耗时={} ms",
                    files.len(),
                    etag.is_some(),
                    t.elapsed().as_millis()
                );
                if let Some(tag) = etag.as_deref() {
                    let t2 = Instant::now();
                    match c.pr_files(&po, &pn, pnum, Some(tag)) {
                        Ok(api::PrFilesResp::NotModified) => {
                            println!("PR文件 ETag 304 命中：耗时={} ms", t2.elapsed().as_millis());
                        }
                        Ok(api::PrFilesResp::Fresh { .. }) => {
                            println!("PR文件 ETag 复验返回 200（可能刚更新）");
                        }
                        Err(e) => {
                            eprintln!("PR文件 ETag 校验失败：{e}");
                            std::process::exit(1);
                        }
                    }
                }
            }
            Ok(api::PrFilesResp::NotModified) => println!("PR文件：304 Not Modified"),
            Err(e) => {
                eprintln!("PR文件失败：{e}");
                std::process::exit(1);
            }
        }
    }

    let t = Instant::now();
    match c.search_issues("repo:rust-lang/rust is:open") {
        Ok((total, hits)) => println!(
            "全局搜索：总命中={} 返回={} 耗时={} ms",
            total,
            hits.len(),
            t.elapsed().as_millis()
        ),
        Err(e) => {
            eprintln!("全局搜索失败：{e}");
            std::process::exit(1);
        }
    }

    let t = Instant::now();
    match c.notifications(false) {
        Ok(list) => println!("通知：未读={} 耗时={} ms", list.len(), t.elapsed().as_millis()),
        Err(e) => println!("通知跳过/提示：{e}"),
    }

    let t = Instant::now();
    match c.repo_labels("rust-lang", "rust") {
        Ok(list) => println!(
            "标签接口正常：{} 个标签 耗时={} ms",
            list.len(),
            t.elapsed().as_millis()
        ),
        Err(e) => {
            eprintln!("标签接口失败：{e}");
            std::process::exit(1);
        }
    }

    let t = Instant::now();
    match c.repo_home("rust-lang", "rust") {
        Ok(home) => println!(
            "项目首页接口正常：branch={} entries={} readme={} 耗时={} ms",
            home.default_branch,
            home.entries.len(),
            home.readme.is_some(),
            t.elapsed().as_millis()
        ),
        Err(e) => {
            eprintln!("项目首页接口失败：{e}");
            std::process::exit(1);
        }
    }

    let t = Instant::now();
    match c.viewer_profile() {
        Ok(p) => println!(
            "个人主页接口正常：pinned={} top={} 贡献={} 耗时={} ms",
            p.pinned.len(),
            p.top_repos.len(),
            p.contributions.total,
            t.elapsed().as_millis()
        ),
        Err(e) => {
            eprintln!("个人主页接口失败：{e}");
            std::process::exit(1);
        }
    }

    let t = Instant::now();
    match c.viewer_orgs(&viewer.login) {
        Ok(orgs) => {
            let names: Vec<&str> = orgs.iter().map(|o| o.login.as_str()).collect();
            println!(
                "组织接口正常：count={} orgs={:?} 耗时={} ms",
                orgs.len(),
                names,
                t.elapsed().as_millis()
            );
            if let Some(first_org) = orgs.first() {
                let td = Instant::now();
                match c.org_detail(&first_org.login) {
                    Ok(od) => println!(
                        "组织详情正常：{} repos={} members={} readme={} 耗时={} ms",
                        od.login,
                        od.repos.len(),
                        od.members.len(),
                        od.readme.is_some(),
                        td.elapsed().as_millis()
                    ),
                    Err(e) => {
                        eprintln!("组织详情失败：{e}");
                        std::process::exit(1);
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("组织接口失败：{e}");
            std::process::exit(1);
        }
    }

    println!("数据层自检通过");
}

fn main() -> eframe::Result<()> {
    timing::start();
    timing::mark("main 入口");

    let args: Vec<String> = std::env::args().collect();

    if args.iter().any(|a| a == "--selftest") {
        selftest();
        return Ok(());
    }

    if args.iter().any(|a| a == "--cred-probe") {
        api::cred_probe();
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

    // 关键：取 token + 拉数据在窗口初始化之前就起线程，
    // 网络耗时和 eframe/winit/glow 的初始化重叠，而不是排队
    let st = state::load();
    let store = Arc::new(cache::Store::open());
    let cached_repos = store.load_repos();
    if cached_repos.is_some() {
        timing::mark("本地 SQLite 缓存已读");
    }
    let prefetch_repo = force_repo
        .clone()
        .or_else(|| st.last_repo.clone())
        .or_else(|| {
            cached_repos
                .as_ref()
                .and_then(|(_, repos)| repos.first().map(|r| r.name_with_owner.clone()))
        });
    let cached_items = prefetch_repo
        .as_deref()
        .and_then(|full| store.load_items(full, 0));

    let ctx_slot: Arc<OnceLock<egui::Context>> = Arc::new(OnceLock::new());
    let (tx, rx) = channel();
    {
        let tx = tx.clone();
        let prefetch_repo = prefetch_repo.clone();
        let ctx_slot = ctx_slot.clone();
        let wake = move || {
            if let Some(ctx) = ctx_slot.get() {
                ctx.request_repaint();
            }
        };
        std::thread::spawn(move || {
            match api::token_fast() {
                Ok(tok) => {
                    timing::mark("token 已拿到");
                    let client = Arc::new(api::Client::new(tok));
                    let _ = tx.send(app::Msg::Token(Ok(client.clone())));
                    wake();

                    // 上次那个仓库的列表和仓库列表并行发，两个请求一起等
                    if let Some(full) = prefetch_repo {
                        let mut parts = full.splitn(2, '/');
                        let owner = parts.next().unwrap_or_default().to_string();
                        let name = parts.next().unwrap_or_default().to_string();
                        if !owner.is_empty() && !name.is_empty() {
                            let _ = tx.send(app::Msg::Prefetch {
                                repo: full.clone(),
                            });
                            wake();
                            let tx2 = tx.clone();
                            let c2 = client.clone();
                            let wake2 = wake.clone();
                            std::thread::spawn(move || {
                                let t0 = Instant::now();
                                let res = c2.items(&owner, &name, true, false);
                                timing::mark("预取列表请求返回（网络层）");
                                let _ = tx2.send(app::Msg::Items {
                                    repo: full,
                                    filter: 0,
                                    res,
                                    ms: t0.elapsed().as_millis(),
                                });
                                wake2();
                            });
                        }
                    }

                    let t0 = Instant::now();
                    let res = client.repos();
                    timing::mark("仓库列表请求返回（网络层）");
                    let _ = tx.send(app::Msg::Repos {
                        res,
                        ms: t0.elapsed().as_millis(),
                    });
                    wake();
                }
                Err(e) => {
                    let _ = tx.send(app::Msg::Token(Err(e)));
                    wake();
                }
            }
        });
    }
    timing::mark("取数线程已启动");

    let mut vp = egui::ViewportBuilder::default()
        .with_min_inner_size([640.0, 420.0])
        .with_resizable(true)
        .with_title("GitHub-d");
    if let Ok(img) = image::load_from_memory(include_bytes!("../assets/github-icon-64.png")) {
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        vp = vp.with_icon(Arc::new(egui::IconData {
            rgba: rgba.into_raw(),
            width: w,
            height: h,
        }));
    }
    if shot_path.is_none() {
        let size = st
            .win_size
            .filter(|[w, h]| *w >= 640.0 && *w <= 4000.0 && *h >= 420.0 && *h <= 3000.0)
            .unwrap_or([1320.0, 820.0]);
        vp = vp.with_inner_size(size);
        if let Some([x, y]) = st
            .win_pos
            .filter(|[x, y]| *x >= -500.0 && *x <= 5000.0 && *y >= -500.0 && *y <= 3000.0)
        {
            vp = vp.with_position([x, y]);
        }
        if st.maximized == Some(true) {
            vp = vp.with_maximized(true);
        }
    } else {
        vp = vp.with_inner_size([1320.0, 820.0]);
    }

    let opts = eframe::NativeOptions {
        viewport: vp,
        ..Default::default()
    };

    let store_for_app = store.clone();
    let cached_repos_for_app = cached_repos.clone();
    let cached_items_for_app = cached_items.clone();
    let prefetch_repo_for_app = prefetch_repo.clone();
    let ctx_slot_for_app = ctx_slot.clone();
    eframe::run_native(
        "github-d",
        opts,
        Box::new(move |cc| {
            timing::mark("窗口与渲染器已就绪（进入 App 创建）");
            setup_fonts(&cc.egui_ctx);
            timing::mark("字体已加载");
            Ok(Box::new(app::App::new(
                cc,
                shot_path.clone(),
                shot_delay,
                force_repo.clone(),
                light,
                tx.clone(),
                rx,
                st.clone(),
                store_for_app.clone(),
                cached_repos_for_app.clone(),
                cached_items_for_app.clone(),
                prefetch_repo_for_app.clone(),
                ctx_slot_for_app.clone(),
            )))
        }),
    )
}
