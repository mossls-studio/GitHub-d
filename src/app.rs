//! 界面：顶栏 / 仓库侧栏 / issue·PR 列表 / 详情面板 / 状态栏。
//!
//! 列表用 ScrollArea::show_rows 做虚拟化：只画可见行，60 条和 6000 条一个成本。

use crate::api::Client;
use crate::icons;
use crate::md;
use crate::model::*;
use crate::theme::{bold, mono, prop, Mode, Theme};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Painter,
    Pos2, Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const REPO_ROW_H: f32 = 48.0;
const ITEM_ROW_H: f32 = 58.0;

pub enum Msg {
    Token(Result<Arc<Client>, String>),
    /// 启动时并行预取「上次那个仓库」的列表
    Prefetch {
        repo: String,
    },
    Repos {
        res: Result<(Viewer, Vec<Repo>), String>,
        ms: u128,
    },
    Items {
        repo: String,
        filter: u8,
        res: Result<ItemsPayload, String>,
        ms: u128,
    },
    MoreItems {
        repo: String,
        filter: u8,
        kind: ItemKind,
        res: Result<(Vec<Item>, Option<String>, bool), String>,
        ms: u128,
    },
    Detail {
        seq: u64,
        repo: String,
        number: u64,
        res: Result<Detail, String>,
        ms: u128,
    },
    PrFiles {
        seq: u64,
        repo: String,
        number: u64,
        res: Result<crate::api::PrFilesResp, String>,
        ms: u128,
    },
    Notifications {
        res: Result<Vec<Notification>, String>,
        ms: u128,
    },
    MarkedRead {
        id: String,
        res: Result<(), String>,
    },
    Search {
        seq: u64,
        res: Result<(u64, Vec<SearchHit>), String>,
        ms: u128,
    },
    CommentAdded {
        repo: String,
        number: u64,
        res: Result<Comment, String>,
        ms: u128,
    },
    StateChanged {
        repo: String,
        number: u64,
        res: Result<State, String>,
        ms: u128,
    },
    IssueCreated {
        repo: String,
        res: Result<u64, String>,
        ms: u128,
    },
    RepoLabels {
        repo: String,
        res: Result<Vec<Label>, String>,
    },
    LabelsUpdated {
        repo: String,
        number: u64,
        res: Result<Vec<Label>, String>,
        ms: u128,
    },
    Avatar(Result<Vec<u8>, String>),
    Translated {
        gen: u64,
        key: String,
        res: Result<String, String>,
    },
    TranslateTest {
        res: Result<String, String>,
        ms: u128,
    },
    RepoHome {
        repo: String,
        res: Result<RepoHome, String>,
        ms: u128,
    },
    RepoObj {
        repo: String,
        path: String,
        res: Result<RepoObject, String>,
    },
    RepoBranches {
        repo: String,
        res: Result<Vec<String>, String>,
    },
    BranchRoot {
        repo: String,
        branch: String,
        res: Result<(Vec<TreeEntry>, Option<String>, String), String>,
    },
    RepoReleases {
        repo: String,
        res: Result<Vec<ReleaseItem>, String>,
    },
    ProfileData(Result<UserProfile, String>),
    StarsData(Result<Vec<StarredRepo>, String>),
    GistsData(Result<Vec<GistItem>, String>),
    OrgsData(Result<Vec<OrgItem>, String>),
    OrgDetailData {
        login: String,
        res: Result<OrgDetail, String>,
    },
    ProfileSaved(Result<(), String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProfileTab {
    Overview,
    Repos,
    Stars,
    Gists,
    Orgs,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrgSubTab {
    Overview,
    Repos,
    People,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OrgRepoSort {
    Pushed,
    Stars,
    Name,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    Profile,
    Orgs,
    Appearance,
    Translate,
    Download,
    Storage,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FolderPickTarget {
    DownloadModal,
    SettingsDefault,
    SettingsPreset,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Conversation,
    Files,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailView {
    Item,
    File,
    Releases,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Code,
    Issues,
    PullRequests,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StateFilter {
    Open,
    Closed,
    All,
}

pub struct App {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    client: Option<Arc<Client>>,
    theme: Theme,

    login: String,
    viewer: Viewer,
    github_logo: Option<egui::TextureHandle>,
    refresh_tex: Option<egui::TextureHandle>,
    avatar_tex: Option<egui::TextureHandle>,
    avatar_loading: bool,
    profile_menu_open: bool,
    profile_btn_rect: Option<Rect>,

    dock_runtime: crate::dock::DockRuntime,
    workspace_menu_open: bool,
    workspace_btn_rect: Option<Rect>,
    workspace_save_open: bool,
    workspace_save_name: String,

    translate_modal_open: bool,
    settings_tab: SettingsTab,
    ui_lang: crate::i18n::UiLang,
    translator: Arc<crate::translate::Translator>,
    images: crate::img::ImageStore,
    trans_tx: Sender<(u64, String, crate::translate::TranslateConfig, String)>,
    trans_gen: u64,
    trans_mem: HashMap<String, String>,
    trans_pending: HashSet<String>,
    trans_test_input: String,
    trans_test_output: Option<String>,
    trans_test_err: Option<String>,
    trans_test_loading: bool,

    repo_home: Option<RepoHome>,
    repo_home_repo: String,
    repo_home_loading: bool,
    repo_home_error: Option<String>,
    active_branch: String,
    branches: Vec<String>,
    branches_loading: bool,
    branch_menu_open: bool,
    branch_btn_rect: Option<Rect>,
    releases: Vec<ReleaseItem>,
    releases_loading: bool,
    releases_error: Option<String>,
    expanded_releases: HashSet<String>,
    toggled_releases: HashSet<String>,
    toggled_asset_groups: HashSet<(String, crate::download::Platform)>,
    downloads: crate::download::DownloadManager,
    download_modal_open: bool,
    download_pending: Option<(String, String, u64, crate::download::Platform)>,
    download_dir_draft: String,
    preset_label_draft: String,
    preset_path_draft: String,
    folder_pick_rx: Option<Receiver<(FolderPickTarget, String)>>,
    code_path: String,
    code_entries: Vec<TreeEntry>,
    code_file: Option<(String, Option<String>, bool, u64)>,
    selected_file_path: Option<String>,
    file_preview_md: bool,
    code_loading: bool,

    profile_tab: ProfileTab,
    profile: Option<UserProfile>,
    profile_loading: bool,
    profile_error: Option<String>,
    stars: Vec<StarredRepo>,
    stars_filter: String,
    stars_loading: bool,
    gists: Vec<GistItem>,
    gists_loading: bool,
    selected_gist_file: Option<(String, String)>,
    orgs: Vec<OrgItem>,
    orgs_loading: bool,
    active_org: Option<String>,
    org_detail: Option<OrgDetail>,
    org_detail_loading: bool,
    org_detail_err: Option<String>,
    org_sub_tab: OrgSubTab,
    org_repo_filter: String,
    org_repo_lang: String,
    org_repo_sort: OrgRepoSort,

    edit_name: String,
    edit_bio: String,
    edit_company: String,
    edit_location: String,
    edit_blog: String,
    profile_saving: bool,
    profile_save_msg: Option<String>,
    profile_save_err: Option<String>,
    repos: Vec<Repo>,
    repos_loading: bool,
    repos_error: Option<String>,
    repo_filter: String,
    selected_repo: Option<usize>,

    tab: Tab,
    state_filter: StateFilter,
    items: ItemsPayload,
    items_loading: bool,
    items_loading_more: bool,
    items_error: Option<String>,
    items_repo: String,
    items_filter: u8,
    item_filter: String,
    selected_item: Option<u64>,

    detail: Option<Detail>,
    detail_view: DetailView,
    detail_loading: bool,
    detail_error: Option<String>,
    detail_seq: u64,
    detail_tab: DetailTab,
    detail_wide: bool,
    comment_collapsed: bool,
    pr_files_loading: bool,
    pr_files_error: Option<String>,
    pr_files_seq: u64,
    diff: crate::diff::DiffState,

    jump_input: String,
    focus_jump: bool,
    notifications: Vec<Notification>,
    notif_loading: bool,
    notif_error: Option<String>,
    notif_show_all: bool,

    search_query: String,
    search_hits: Vec<SearchHit>,
    search_total: u64,
    search_loading: bool,
    search_error: Option<String>,
    search_seq: u64,

    comment_draft: String,
    comment_preview: bool,
    comment_submitting: bool,
    comment_error: Option<String>,

    state_confirm: bool,
    state_submitting: bool,

    new_issue_open: bool,
    new_issue_title: String,
    new_issue_body: String,
    new_issue_preview: bool,
    new_issue_submitting: bool,
    new_issue_error: Option<String>,

    repo_labels_repo: String,
    repo_labels: Vec<Label>,
    repo_labels_loading: bool,
    label_editor_open: bool,
    label_draft: Vec<String>,
    label_filter: String,
    label_submitting: bool,
    label_error: Option<String>,

    status: String,
    last_ms: Option<u128>,
    state: crate::state::State,
    store: Arc<crate::cache::Store>,

    // 开发用：--shot 模式
    shot: Option<String>,
    shot_delay: Duration,
    shot_requested: bool,
    force_repo: Option<String>,
    start: Instant,
    first_frame_done: bool,
    win: crate::win::WinSurface,
    cloaked: bool,
    frame_count: u8,
    last_win_save: Instant,
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shot: Option<String>,
        shot_delay_ms: u64,
        force_repo: Option<String>,
        light: bool,
        tx: Sender<Msg>,
        rx: Receiver<Msg>,
        state: crate::state::State,
        store: Arc<crate::cache::Store>,
        cached_repos: Option<(Viewer, Vec<Repo>)>,
        cached_items: Option<ItemsPayload>,
        prefetch_repo: Option<String>,
        ctx_slot: Arc<OnceLock<egui::Context>>,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        let _ = ctx_slot.set(ctx.clone());
        let dark = if light {
            false
        } else {
            state.dark.unwrap_or(true)
        };
        let theme = if dark { Theme::dark() } else { Theme::light() };
        theme.apply(&ctx);
        let mut win = crate::win::WinSurface::from_cc(cc);
        win.apply_theme(dark, theme.bg_default);
        win.set_cloak(true);
        crate::timing::mark("App::new 主题已应用");

        let github_logo = load_texture_from_bytes(
            &ctx,
            "github_logo",
            include_bytes!("../assets/github-mark.png"),
        );
        let refresh_tex = load_texture_from_bytes(
            &ctx,
            "icon_refresh",
            include_bytes!("../assets/icon-refresh.png"),
        );
        let avatar_tex = crate::state::load_avatar_bytes()
            .and_then(|b| load_texture_from_bytes(&ctx, "user_avatar", &b));

        let translator = Arc::new(crate::translate::Translator::new());
        let (trans_tx, trans_rx) =
            channel::<(u64, String, crate::translate::TranslateConfig, String)>();
        let trans_rx = Arc::new(std::sync::Mutex::new(trans_rx));
        for _ in 0..3 {
            let translator = translator.clone();
            let msg_tx = tx.clone();
            let wakeup_ctx = ctx.clone();
            let rx = trans_rx.clone();
            std::thread::spawn(move || loop {
                let job = {
                    let Ok(guard) = rx.lock() else { break };
                    guard.recv().ok()
                };
                let Some((gen, key, cfg, text)) = job else { break };
                let res = translator.translate(&cfg, &text);
                let _ = msg_tx.send(Msg::Translated { gen, key, res });
                wakeup_ctx.request_repaint();
            });
        }

        if let Some(scale) = state.ui_scale {
            ctx.set_zoom_factor(scale.clamp(0.85, 1.35));
        }

        let init_lang = state
            .ui_lang
            .unwrap_or_else(crate::i18n::UiLang::detect_system);

        let init_tab = match state.default_tab.as_deref() {
            Some("issues") => Tab::Issues,
            Some("prs") => Tab::PullRequests,
            _ => Tab::Code,
        };

        let mut app = Self {
            ctx,
            tx,
            rx,
            client: None,
            theme,
            login: String::new(),
            viewer: Viewer::default(),
            github_logo,
            refresh_tex,
            avatar_tex,
            avatar_loading: false,
            profile_menu_open: false,
            profile_btn_rect: None,
            dock_runtime: crate::dock::DockRuntime::default(),
            workspace_menu_open: false,
            workspace_btn_rect: None,
            workspace_save_open: false,
            workspace_save_name: String::new(),
            translate_modal_open: false,
            settings_tab: SettingsTab::Profile,
            ui_lang: init_lang,
            translator,
            images: crate::img::ImageStore::new(),
            trans_tx,
            trans_gen: 0,
            trans_mem: HashMap::new(),
            trans_pending: HashSet::new(),
            trans_test_input: "Fast native GitHub desktop client built with Rust and egui.".to_string(),
            trans_test_output: None,
            trans_test_err: None,
            trans_test_loading: false,
            repo_home: None,
            repo_home_repo: String::new(),
            repo_home_loading: false,
            repo_home_error: None,
            active_branch: String::new(),
            branches: Vec::new(),
            branches_loading: false,
            branch_menu_open: false,
            branch_btn_rect: None,
            releases: Vec::new(),
            releases_loading: false,
            releases_error: None,
            expanded_releases: HashSet::new(),
            toggled_releases: HashSet::new(),
            toggled_asset_groups: HashSet::new(),
            downloads: crate::download::DownloadManager::new(),
            download_modal_open: false,
            download_pending: None,
            download_dir_draft: state.download.default_dir.clone(),
            preset_label_draft: String::new(),
            preset_path_draft: String::new(),
            folder_pick_rx: None,
            code_path: String::new(),
            code_entries: Vec::new(),
            code_file: None,
            selected_file_path: None,
            file_preview_md: false,
            code_loading: false,
            profile_tab: ProfileTab::Overview,
            profile: None,
            profile_loading: false,
            profile_error: None,
            stars: Vec::new(),
            stars_filter: String::new(),
            stars_loading: false,
            gists: Vec::new(),
            gists_loading: false,
            selected_gist_file: None,
            orgs: Vec::new(),
            orgs_loading: false,
            active_org: None,
            org_detail: None,
            org_detail_loading: false,
            org_detail_err: None,
            org_sub_tab: OrgSubTab::Overview,
            org_repo_filter: String::new(),
            org_repo_lang: String::new(),
            org_repo_sort: OrgRepoSort::Pushed,
            edit_name: String::new(),
            edit_bio: String::new(),
            edit_company: String::new(),
            edit_location: String::new(),
            edit_blog: String::new(),
            profile_saving: false,
            profile_save_msg: None,
            profile_save_err: None,
            repos: Vec::new(),
            repos_loading: true,
            repos_error: None,
            repo_filter: String::new(),
            selected_repo: None,
            tab: init_tab,
            state_filter: StateFilter::Open,
            items: ItemsPayload::default(),
            items_loading: false,
            items_loading_more: false,
            items_error: None,
            items_repo: String::new(),
            items_filter: 0,
            item_filter: String::new(),
            selected_item: None,
            detail: None,
            detail_view: DetailView::Item,
            detail_loading: false,
            detail_error: None,
            detail_seq: 0,
            detail_tab: DetailTab::Conversation,
            detail_wide: false,
            comment_collapsed: false,
            pr_files_loading: false,
            pr_files_error: None,
            pr_files_seq: 0,
            diff: crate::diff::DiffState::default(),
            jump_input: String::new(),
            focus_jump: false,
            notifications: Vec::new(),
            notif_loading: false,
            notif_error: None,
            notif_show_all: false,
            search_query: String::new(),
            search_hits: Vec::new(),
            search_total: 0,
            search_loading: false,
            search_error: None,
            search_seq: 0,
            comment_draft: String::new(),
            comment_preview: false,
            comment_submitting: false,
            comment_error: None,
            state_confirm: false,
            state_submitting: false,
            new_issue_open: false,
            new_issue_title: String::new(),
            new_issue_body: String::new(),
            new_issue_preview: false,
            new_issue_submitting: false,
            new_issue_error: None,
            repo_labels_repo: String::new(),
            repo_labels: Vec::new(),
            repo_labels_loading: false,
            label_editor_open: false,
            label_draft: Vec::new(),
            label_filter: String::new(),
            label_submitting: false,
            label_error: None,
            status: "正在读取本机凭据…".to_string(),
            last_ms: None,
            state,
            store,
            shot,
            shot_delay: Duration::from_millis(shot_delay_ms),
            shot_requested: false,
            force_repo,
            start: Instant::now(),
            first_frame_done: false,
            win,
            cloaked: true,
            frame_count: 0,
            last_win_save: Instant::now(),
        };

        if let Some((viewer, repos)) = cached_repos {
            if !repos.is_empty() {
                app.login = viewer.login.clone();
                app.viewer = viewer;
                app.repos = repos;
                let idx = match app.force_repo.clone() {
                    Some(fr) => app.force_select(&fr),
                    None => match app.state.last_repo.clone() {
                        Some(l) => app
                            .repos
                            .iter()
                            .position(|r| r.name_with_owner.eq_ignore_ascii_case(&l))
                            .unwrap_or(0),
                        None => 0,
                    },
                };
                app.selected_repo = Some(idx);
                let cur_full = app.repos[idx].name_with_owner.clone();
                if let Some(payload) = cached_items {
                    if prefetch_repo
                        .as_deref()
                        .map(|p| p.eq_ignore_ascii_case(&cur_full))
                        .unwrap_or(true)
                    {
                        app.items = payload;
                        app.items_repo = cur_full;
                        app.items_filter = 0;
                    }
                }
                app.status = "已显示缓存 · 正在后台刷新…".to_string();
            }
        }

        app
    }

    // ---------- 消息与请求 ----------

    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            self.handle(msg);
        }
        let picked = self
            .folder_pick_rx
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        if let Some((target, path)) = picked {
            self.folder_pick_rx = None;
            match target {
                FolderPickTarget::DownloadModal => {
                    self.download_dir_draft = path;
                }
                FolderPickTarget::SettingsDefault => {
                    self.state.download.default_dir = path;
                    crate::state::save(&self.state);
                }
                FolderPickTarget::SettingsPreset => {
                    self.preset_path_draft = path;
                }
            }
        }
    }

    fn spawn_folder_pick(&mut self, target: FolderPickTarget, initial: String) {
        let (tx, rx) = channel();
        self.folder_pick_rx = Some(rx);
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            if let Some(path) = crate::download::pick_folder_dialog(&initial) {
                let _ = tx.send((target, path));
                ctx.request_repaint();
            }
        });
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Token(Ok(client)) => {
                self.client = Some(client);
                self.status = "已取得凭据，正在拉仓库列表…".to_string();
                crate::timing::mark("token 已取得（界面收到）");
                self.request_notifications();
                if self.selected_repo.is_some() && self.tab == Tab::Code {
                    self.request_repo_home();
                }
            }
            Msg::Token(Err(e)) => {
                self.repos_loading = false;
                self.repos_error = Some(e.clone());
                self.status = e;
            }
            Msg::Repos { res, ms } => {
                self.repos_loading = false;
                self.last_ms = Some(ms);
                crate::timing::mark("仓库列表已到达（界面收到）");
                match res {
                    Ok((viewer, repos)) => {
                        self.login = viewer.login.clone();
                        self.viewer = viewer.clone();
                        self.repos_error = None;
                        self.status = format!(
                            "{} 个仓库 · {} ms · 1 次 GraphQL 请求",
                            repos.len(),
                            ms
                        );
                        if !viewer.avatar_url.is_empty() && !self.avatar_loading {
                            self.request_avatar(viewer.avatar_url.clone());
                        }
                        let prev_full = self
                            .selected_repo
                            .and_then(|i| self.repos.get(i))
                            .map(|r| r.name_with_owner.clone());
                        self.repos = repos;
                        for recent in self.state.recent_repos.clone().into_iter().rev() {
                            if !self
                                .repos
                                .iter()
                                .any(|r| r.name_with_owner.eq_ignore_ascii_case(&recent))
                            {
                                self.force_select(&recent);
                            }
                        }
                        if !self.repos.is_empty() {
                            if let Some(prev) = prev_full {
                                let idx = self
                                    .repos
                                    .iter()
                                    .position(|r| r.name_with_owner.eq_ignore_ascii_case(&prev))
                                    .unwrap_or_else(|| match self.force_repo.clone() {
                                        Some(fr) => self.force_select(&fr),
                                        None => 0,
                                    });
                                self.selected_repo = Some(idx);
                            } else {
                                let forced = self.force_repo.clone();
                                let last = self.state.last_repo.clone();
                                let idx = match forced {
                                    Some(fr) => self.force_select(&fr),
                                    None => match last {
                                        Some(l) => self
                                            .repos
                                            .iter()
                                            .position(|r| {
                                                r.name_with_owner.eq_ignore_ascii_case(&l)
                                            })
                                            .unwrap_or(0),
                                        None => 0,
                                    },
                                };
                                self.select_repo(idx);
                            }
                        } else {
                            self.selected_repo = None;
                        }
                        self.store
                            .save_repos(self.viewer.clone(), self.repos.clone());
                    }
                    Err(e) => {
                        self.repos_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::Prefetch { repo } => {
                self.items_repo = repo;
                self.items_filter = self.filter_code();
                self.items_loading = true;
                crate::timing::mark("预取已登记（列表请求在飞）");
            }
            Msg::Items {
                repo,
                filter,
                res,
                ms,
            } => {
                let cur_repo = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                    .unwrap_or_default();
                // 过期结果直接丢：仓库或筛选状态已经变了
                if (!cur_repo.is_empty() && !repo.eq_ignore_ascii_case(&cur_repo))
                    || filter != self.filter_code()
                {
                    return;
                }
                self.items_repo = repo.clone();
                self.items_filter = filter;
                self.items_loading = false;
                self.items_loading_more = false;
                self.last_ms = Some(ms);
                match res {
                    Ok(payload) => {
                        self.items_error = None;
                        self.status = format!(
                            "{} 个 issue · {} 个 PR · {} ms · 1 次 GraphQL 请求",
                            payload.issue_total, payload.pr_total, ms
                        );
                        self.items = payload.clone();
                        crate::timing::mark("issue/PR 列表已到达（界面收到）");
                        self.store.save_items(repo, filter, payload);
                    }
                    Err(e) => {
                        self.items_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::MoreItems {
                repo,
                filter,
                kind,
                res,
                ms,
            } => {
                let cur_repo = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                    .unwrap_or_default();
                if (!cur_repo.is_empty() && !repo.eq_ignore_ascii_case(&cur_repo))
                    || filter != self.filter_code()
                {
                    return;
                }
                self.items_loading_more = false;
                self.last_ms = Some(ms);
                match res {
                    Ok((more, cursor, has_next)) => {
                        let added = more.len();
                        for it in more {
                            if !self
                                .items
                                .items
                                .iter()
                                .any(|x| x.kind == it.kind && x.number == it.number)
                            {
                                self.items.items.push(it);
                            }
                        }
                        self.items
                            .items
                            .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
                        match kind {
                            ItemKind::Issue => {
                                self.items.issue_cursor = cursor;
                                self.items.issue_has_next = has_next;
                            }
                            ItemKind::PullRequest => {
                                self.items.pr_cursor = cursor;
                                self.items.pr_has_next = has_next;
                            }
                        }
                        self.status = format!("追加 {} 条 · {} ms", added, ms);
                        self.store.save_items(repo, filter, self.items.clone());
                    }
                    Err(e) => {
                        self.status = e;
                    }
                }
            }
            Msg::Detail {
                seq,
                repo,
                number,
                res,
                ms,
            } => {
                if seq != self.detail_seq {
                    return;
                }
                self.detail_loading = false;
                self.last_ms = Some(ms);
                match res {
                    Ok(d) => {
                        self.detail_error = None;
                        self.status = format!("#{} 详情 · {} ms · 1 次 GraphQL 请求", d.number, ms);
                        self.detail = Some(d.clone());
                        self.store.save_detail(repo, number, d);
                    }
                    Err(e) => {
                        self.detail_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::PrFiles {
                seq,
                repo,
                number,
                res,
                ms,
            } => {
                if seq != self.pr_files_seq {
                    return;
                }
                self.pr_files_loading = false;
                self.last_ms = Some(ms);
                match res {
                    Ok(crate::api::PrFilesResp::NotModified) => {
                        self.pr_files_error = None;
                        self.status = format!("Diff 已是最新（304）· {} ms", ms);
                    }
                    Ok(crate::api::PrFilesResp::Fresh { files, etag }) => {
                        self.pr_files_error = None;
                        self.status = format!("{} 个变更文件 · {} ms · REST", files.len(), ms);
                        self.diff.set_files(files.clone());
                        self.store.save_pr_files(repo, number, etag, files);
                    }
                    Err(e) => {
                        self.pr_files_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::Notifications { res, ms } => {
                self.notif_loading = false;
                match res {
                    Ok(list) => {
                        self.notif_error = None;
                        self.notifications = list;
                    }
                    Err(e) => {
                        self.notif_error = Some(e);
                    }
                }
                if self.state.layout.current_root().contains(crate::dock::PanelKind::Notifications) {
                    self.last_ms = Some(ms);
                }
            }
            Msg::MarkedRead { id, res } => match res {
                Ok(()) => {
                    for n in &mut self.notifications {
                        if n.id == id {
                            n.unread = false;
                        }
                    }
                    if !self.notif_show_all {
                        self.notifications.retain(|n| n.unread);
                    }
                    self.status = "已标为已读".to_string();
                }
                Err(e) => {
                    self.status = e;
                }
            },
            Msg::Search { seq, res, ms } => {
                if seq != self.search_seq {
                    return;
                }
                self.search_loading = false;
                self.last_ms = Some(ms);
                match res {
                    Ok((total, hits)) => {
                        self.search_error = None;
                        self.search_total = total;
                        self.search_hits = hits;
                        self.status = format!("全局搜索命中 {} 条 · {} ms", total, ms);
                    }
                    Err(e) => {
                        self.search_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::CommentAdded {
                repo,
                number,
                res,
                ms,
            } => {
                self.comment_submitting = false;
                self.last_ms = Some(ms);
                match res {
                    Ok(comment) => {
                        self.comment_draft.clear();
                        self.comment_preview = false;
                        self.comment_error = None;
                        let cur_repo = self
                            .selected_repo
                            .and_then(|i| self.repos.get(i))
                            .map(|r| r.name_with_owner.clone())
                            .unwrap_or_default();
                        if cur_repo.eq_ignore_ascii_case(&repo) {
                            for it in &mut self.items.items {
                                if it.number == number {
                                    it.comment_count = it.comment_count.saturating_add(1);
                                }
                            }
                            if self.selected_item == Some(number) {
                                if let Some(d) = &mut self.detail {
                                    d.comments.push(comment);
                                    d.comment_total = d.comment_total.saturating_add(1);
                                    self.store.save_detail(repo, number, d.clone());
                                }
                            }
                        }
                        self.status = format!("已发表评论 · {} ms", ms);
                    }
                    Err(e) => {
                        self.comment_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::StateChanged {
                repo,
                number,
                res,
                ms,
            } => {
                self.state_submitting = false;
                self.state_confirm = false;
                self.last_ms = Some(ms);
                match res {
                    Ok(new_state) => {
                        let cur_repo = self
                            .selected_repo
                            .and_then(|i| self.repos.get(i))
                            .map(|r| r.name_with_owner.clone())
                            .unwrap_or_default();
                        if cur_repo.eq_ignore_ascii_case(&repo) {
                            for it in &mut self.items.items {
                                if it.number == number {
                                    it.state = new_state;
                                }
                            }
                            if self.selected_item == Some(number) {
                                if let Some(d) = &mut self.detail {
                                    d.state = new_state;
                                    self.store.save_detail(repo, number, d.clone());
                                }
                            }
                        }
                        let verb = if new_state == State::Open {
                            "已重新打开"
                        } else {
                            "已关闭"
                        };
                        self.status = format!("{verb} #{number} · {ms} ms");
                    }
                    Err(e) => {
                        self.comment_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::IssueCreated { repo, res, ms } => {
                self.new_issue_submitting = false;
                self.last_ms = Some(ms);
                match res {
                    Ok(number) => {
                        self.new_issue_open = false;
                        self.new_issue_title.clear();
                        self.new_issue_body.clear();
                        self.new_issue_preview = false;
                        self.new_issue_error = None;
                        self.status = format!("已创建 #{number} · {ms} ms");
                        let cur_repo = self
                            .selected_repo
                            .and_then(|i| self.repos.get(i))
                            .map(|r| r.name_with_owner.clone())
                            .unwrap_or_default();
                        if cur_repo.eq_ignore_ascii_case(&repo) {
                            self.request_items();
                            self.open_item(number);
                        }
                    }
                    Err(e) => {
                        self.new_issue_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::RepoLabels { repo, res } => {
                self.repo_labels_loading = false;
                if !self.repo_labels_repo.eq_ignore_ascii_case(&repo) {
                    return;
                }
                match res {
                    Ok(list) => {
                        self.repo_labels = list;
                    }
                    Err(e) => {
                        self.label_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::LabelsUpdated {
                repo,
                number,
                res,
                ms,
            } => {
                self.label_submitting = false;
                self.last_ms = Some(ms);
                match res {
                    Ok(new_labels) => {
                        self.label_editor_open = false;
                        self.label_error = None;
                        let cur_repo = self
                            .selected_repo
                            .and_then(|i| self.repos.get(i))
                            .map(|r| r.name_with_owner.clone())
                            .unwrap_or_default();
                        if cur_repo.eq_ignore_ascii_case(&repo) {
                            for it in &mut self.items.items {
                                if it.number == number {
                                    it.labels = new_labels.clone();
                                }
                            }
                            if self.selected_item == Some(number) {
                                if let Some(d) = &mut self.detail {
                                    d.labels = new_labels;
                                    self.store.save_detail(repo, number, d.clone());
                                }
                            }
                        }
                        self.status = format!("已更新标签 · {ms} ms");
                    }
                    Err(e) => {
                        self.label_error = Some(e.clone());
                        self.status = e;
                    }
                }
            }
            Msg::Avatar(res) => {
                self.avatar_loading = false;
                if let Ok(bytes) = res {
                    if let Some(tex) = load_texture_from_bytes(&self.ctx, "user_avatar", &bytes) {
                        self.avatar_tex = Some(tex);
                        crate::state::save_avatar_bytes(&bytes);
                    }
                }
            }
            Msg::Translated { gen, key, res } => {
                self.trans_pending.remove(&key);
                if gen != self.trans_gen {
                    return;
                }
                match res {
                    Ok(text) => {
                        self.store.save_translation(key.clone(), text.clone());
                        self.trans_mem.insert(key, text);
                    }
                    Err(e) => {
                        self.status = format!("翻译失败：{e}");
                    }
                }
            }
            Msg::TranslateTest { res, ms } => {
                self.trans_test_loading = false;
                match res {
                    Ok(txt) => {
                        self.trans_test_err = None;
                        self.trans_test_output = Some(format!("{txt}  （{ms} ms）"));
                    }
                    Err(e) => {
                        self.trans_test_err = Some(e);
                    }
                }
            }
            Msg::RepoHome { repo, res, ms } => {
                let cur = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                    .unwrap_or_default();
                if !cur.is_empty() && !cur.eq_ignore_ascii_case(&repo) {
                    return;
                }
                self.repo_home_loading = false;
                match res {
                    Ok(home) => {
                        self.repo_home_error = None;
                        if self.code_path.is_empty() && self.code_file.is_none() {
                            self.code_entries = home.entries.clone();
                        }
                        if self.active_branch.is_empty() {
                            self.active_branch = home.default_branch.clone();
                        }
                        self.repo_home = Some(home.clone());
                        self.repo_home_repo = repo.clone();
                        self.store.save_repo_home(repo, home);
                        if self.tab == Tab::Code {
                            self.last_ms = Some(ms);
                        }
                    }
                    Err(e) => {
                        self.repo_home_error = Some(e.clone());
                        if self.repo_home.is_none() {
                            self.status = e;
                        }
                    }
                }
            }
            Msg::RepoObj { repo, path, res } => {
                let cur = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                    .unwrap_or_default();
                if !cur.is_empty() && !cur.eq_ignore_ascii_case(&repo) {
                    return;
                }
                self.code_loading = false;
                match res {
                    Ok(RepoObject::Dir(entries)) => {
                        self.code_path = path;
                        self.code_entries = entries;
                        self.code_file = None;
                    }
                    Ok(RepoObject::File {
                        name: _,
                        text,
                        is_binary,
                        size,
                    }) => {
                        self.code_file = Some((path.clone(), text, is_binary, size));
                        self.selected_file_path = Some(path);
                        self.file_preview_md = false;
                        self.detail_view = DetailView::File;
                        self.state
                            .layout
                            .current_root_mut()
                            .ensure_panel_focused(crate::dock::PanelKind::Detail);
                    }
                    Err(e) => {
                        self.status = e;
                    }
                }
            }
            Msg::RepoBranches { repo, res } => {
                let cur = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                    .unwrap_or_default();
                if !cur.is_empty() && !cur.eq_ignore_ascii_case(&repo) {
                    return;
                }
                self.branches_loading = false;
                match res {
                    Ok(list) => self.branches = list,
                    Err(e) => self.status = e,
                }
            }
            Msg::BranchRoot { repo, branch, res } => {
                let cur = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                    .unwrap_or_default();
                if !cur.is_empty() && !cur.eq_ignore_ascii_case(&repo) {
                    return;
                }
                self.repo_home_loading = false;
                match res {
                    Ok((entries, readme, readme_name)) => {
                        self.active_branch = branch;
                        self.code_path.clear();
                        self.code_entries = entries.clone();
                        self.code_file = None;
                        self.selected_file_path = None;
                        if let Some(h) = &mut self.repo_home {
                            h.entries = entries;
                            h.readme = readme;
                            h.readme_name = readme_name;
                        }
                    }
                    Err(e) => self.status = e,
                }
            }
            Msg::RepoReleases { repo, res } => {
                let cur = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                    .unwrap_or_default();
                if !cur.is_empty() && !cur.eq_ignore_ascii_case(&repo) {
                    return;
                }
                self.releases_loading = false;
                match res {
                    Ok(list) => {
                        self.releases_error = None;
                        self.releases = list;
                    }
                    Err(e) => {
                        self.releases_error = Some(e);
                    }
                }
            }
            Msg::ProfileData(res) => {
                self.profile_loading = false;
                match res {
                    Ok(p) => {
                        self.profile_error = None;
                        self.edit_name = p.name.clone();
                        self.edit_bio = p.bio.clone();
                        self.edit_company = p.company.clone();
                        self.edit_location = p.location.clone();
                        self.edit_blog = p.website_url.clone();
                        self.profile = Some(p);
                    }
                    Err(e) => {
                        self.profile_error = Some(e);
                    }
                }
            }
            Msg::StarsData(res) => {
                self.stars_loading = false;
                match res {
                    Ok(list) => self.stars = list,
                    Err(e) => self.profile_error = Some(e),
                }
            }
            Msg::GistsData(res) => {
                self.gists_loading = false;
                match res {
                    Ok(list) => self.gists = list,
                    Err(e) => self.profile_error = Some(e),
                }
            }
            Msg::OrgsData(res) => {
                self.orgs_loading = false;
                match res {
                    Ok(list) => self.orgs = list,
                    Err(e) => self.profile_error = Some(e),
                }
            }
            Msg::OrgDetailData { login, res } => {
                if self.active_org.as_deref() == Some(login.as_str()) {
                    self.org_detail_loading = false;
                    match res {
                        Ok(d) => {
                            self.org_detail_err = None;
                            self.org_detail = Some(d);
                        }
                        Err(e) => {
                            self.org_detail_err = Some(e);
                        }
                    }
                }
            }
            Msg::ProfileSaved(res) => {
                self.profile_saving = false;
                match res {
                    Ok(()) => {
                        self.profile_save_err = None;
                        self.profile_save_msg = Some("个人资料已保存到 GitHub".to_string());
                        self.request_profile();
                    }
                    Err(e) => {
                        self.profile_save_msg = None;
                        self.profile_save_err = Some(e);
                    }
                }
            }
        }
    }

    fn request_repos(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.repos_loading = true;
        self.repos_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.repos();
            let _ = tx.send(Msg::Repos {
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn filter_code(&self) -> u8 {
        match self.state_filter {
            StateFilter::Open => 0,
            StateFilter::Closed => 1,
            StateFilter::All => 2,
        }
    }

    fn request_items(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name) = (repo.owner.clone(), repo.name.clone());
        let full = repo.name_with_owner.clone();
        let (open_only, closed_only) = match self.state_filter {
            StateFilter::Open => (true, false),
            StateFilter::Closed => (false, true),
            StateFilter::All => (false, false),
        };
        let filter = self.filter_code();

        self.items_loading = true;
        self.items_error = None;
        self.items_repo = full.clone();
        self.items_filter = filter;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.items(&owner, &name, open_only, closed_only);
            let _ = tx.send(Msg::Items {
                repo: full,
                filter,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_more(&mut self) {
        if self.items_loading || self.items_loading_more {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (kind, cursor) = match self.tab {
            Tab::Issues => (
                ItemKind::Issue,
                self.items
                    .issue_has_next
                    .then(|| self.items.issue_cursor.clone())
                    .flatten(),
            ),
            Tab::PullRequests => (
                ItemKind::PullRequest,
                self.items
                    .pr_has_next
                    .then(|| self.items.pr_cursor.clone())
                    .flatten(),
            ),
            Tab::Code => return,
        };
        let Some(after) = cursor else {
            return;
        };

        let (owner, name) = (repo.owner.clone(), repo.name.clone());
        let full = repo.name_with_owner.clone();
        let (open_only, closed_only) = match self.state_filter {
            StateFilter::Open => (true, false),
            StateFilter::Closed => (false, true),
            StateFilter::All => (false, false),
        };
        let filter = self.filter_code();
        self.items_loading_more = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = match kind {
                ItemKind::Issue => client.more_issues(&owner, &name, open_only, closed_only, &after),
                ItemKind::PullRequest => client.more_prs(&owner, &name, open_only, closed_only, &after),
            };
            let _ = tx.send(Msg::MoreItems {
                repo: full,
                filter,
                kind,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn refresh_all(&mut self) {
        self.request_repos();
        if self.selected_repo.is_some() {
            self.request_items();
        }
        if let Some(n) = self.selected_item {
            self.request_detail(n);
            if self.detail_tab == DetailTab::Files
                && self
                    .detail
                    .as_ref()
                    .map(|d| d.kind == ItemKind::PullRequest)
                    .unwrap_or(false)
            {
                self.request_pr_files(n);
            }
        }
    }

    fn request_notifications(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.notif_loading = true;
        self.notif_error = None;
        let all = self.notif_show_all;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.notifications(all);
            let _ = tx.send(Msg::Notifications {
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_mark_read(&mut self, id: String) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.mark_thread_read(&id);
            let _ = tx.send(Msg::MarkedRead { id, res });
            ctx.request_repaint();
        });
    }

    fn request_search(&mut self) {
        let q = self.search_query.trim().to_string();
        if q.is_empty() {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        self.search_loading = true;
        self.search_error = None;
        self.search_seq += 1;
        let seq = self.search_seq;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.search_issues(&q);
            let _ = tx.send(Msg::Search {
                seq,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn parse_repo_input(raw: &str) -> Option<String> {
        let s = raw.trim();
        let path = s
            .strip_prefix("https://github.com/")
            .or_else(|| s.strip_prefix("http://github.com/"))
            .or_else(|| s.strip_prefix("github.com/"))
            .unwrap_or(s)
            .trim_matches('/');
        let mut parts = path.split('/');
        let owner = parts.next()?.trim();
        let name = parts.next()?.trim().trim_end_matches(".git");
        if owner.is_empty() || name.is_empty() || owner.contains(' ') || name.contains(' ') {
            return None;
        }
        Some(format!("{owner}/{name}"))
    }

    fn open_external_repo(&mut self, full: &str) {
        let idx = self.force_select(full);
        let canonical = self.repos[idx].name_with_owner.clone();
        self.state
            .layout
            .current_root_mut()
            .ensure_panel_focused(crate::dock::PanelKind::Items);
        self.selected_repo = None;
        self.select_repo(idx);

        self.state
            .recent_repos
            .retain(|r| !r.eq_ignore_ascii_case(&canonical));
        self.state.recent_repos.insert(0, canonical);
        self.state.recent_repos.truncate(12);
        crate::state::save(&self.state);
    }

    fn open_repo_and_item(&mut self, repo: &str, number: u64) {
        self.open_external_repo(repo);
        self.open_item(number);
    }

    fn current_item_url(&self) -> Option<String> {
        let repo = self
            .selected_repo
            .and_then(|i| self.repos.get(i))
            .map(|r| r.name_with_owner.as_str())?;
        let num = self.selected_item?;
        let seg = match self
            .detail
            .as_ref()
            .map(|d| d.kind)
            .or_else(|| {
                self.items
                    .items
                    .iter()
                    .find(|it| it.number == num)
                    .map(|it| it.kind)
            })
            .unwrap_or(ItemKind::Issue)
        {
            ItemKind::PullRequest => "pull",
            ItemKind::Issue => "issues",
        };
        Some(format!("https://github.com/{repo}/{seg}/{num}"))
    }

    fn step_selection(&mut self, delta: isize) {
        let numbers: Vec<u64> = self
            .visible_items()
            .into_iter()
            .map(|it| it.number)
            .collect();
        if numbers.is_empty() {
            return;
        }
        let next = match self
            .selected_item
            .and_then(|cur| numbers.iter().position(|&n| n == cur))
        {
            Some(pos) => {
                let target = (pos as isize + delta).clamp(0, numbers.len() as isize - 1) as usize;
                numbers[target]
            }
            None => numbers[0],
        };
        if self.selected_item != Some(next) {
            self.open_item(next);
        }
    }

    fn request_pr_files(&mut self, number: u64) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name) = (repo.owner.clone(), repo.name.clone());
        let full = repo.name_with_owner.clone();

        let etag = if let Some((tag, cached_files)) = self.store.load_pr_files(&full, number) {
            if self.diff.files.is_empty() && !cached_files.is_empty() {
                self.diff.set_files(cached_files);
                self.status = "已显示缓存 Diff · 正在校验 ETag…".to_string();
            }
            tag
        } else {
            None
        };

        self.pr_files_loading = true;
        self.pr_files_error = None;
        self.pr_files_seq += 1;
        let seq = self.pr_files_seq;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.pr_files(&owner, &name, number, etag.as_deref());
            let _ = tx.send(Msg::PrFiles {
                seq,
                repo: full,
                number,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_detail(&mut self, number: u64) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name) = (repo.owner.clone(), repo.name.clone());
        let full = repo.name_with_owner.clone();

        self.detail_loading = true;
        self.detail_error = None;
        self.detail_seq += 1;
        let seq = self.detail_seq;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.detail(&owner, &name, number);
            let _ = tx.send(Msg::Detail {
                seq,
                repo: full,
                number,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_add_comment(&mut self, number: u64) {
        let body = self.comment_draft.trim().to_string();
        if body.is_empty() || self.comment_submitting {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        self.comment_submitting = true;
        self.comment_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.add_comment(&owner, &name, number, &body);
            let _ = tx.send(Msg::CommentAdded {
                repo: full,
                number,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_set_state(&mut self, number: u64, open: bool) {
        if self.state_submitting {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        self.state_submitting = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.set_issue_state(&owner, &name, number, open);
            let _ = tx.send(Msg::StateChanged {
                repo: full,
                number,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_create_issue(&mut self) {
        let title = self.new_issue_title.trim().to_string();
        if title.is_empty() || self.new_issue_submitting {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        let body = self.new_issue_body.clone();
        self.new_issue_submitting = true;
        self.new_issue_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.create_issue(&owner, &name, &title, &body);
            let _ = tx.send(Msg::IssueCreated {
                repo: full,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_repo_labels(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        if self.repo_labels_repo.eq_ignore_ascii_case(&full) && !self.repo_labels.is_empty() {
            return;
        }
        self.repo_labels_repo = full.clone();
        self.repo_labels.clear();
        self.repo_labels_loading = true;
        self.label_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.repo_labels(&owner, &name);
            let _ = tx.send(Msg::RepoLabels { repo: full, res });
            ctx.request_repaint();
        });
    }

    fn request_set_labels(&mut self, number: u64) {
        if self.label_submitting {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        let labels = self.label_draft.clone();
        self.label_submitting = true;
        self.label_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.set_issue_labels(&owner, &name, number, &labels);
            let _ = tx.send(Msg::LabelsUpdated {
                repo: full,
                number,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_avatar(&mut self, url: String) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.avatar_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.fetch_avatar(&url);
            let _ = tx.send(Msg::Avatar(res));
            ctx.request_repaint();
        });
    }

    fn request_translate_test(&mut self) {
        let text = self.trans_test_input.trim().to_string();
        if text.is_empty() || self.trans_test_loading {
            return;
        }
        self.trans_test_loading = true;
        self.trans_test_err = None;
        self.trans_test_output = None;
        let cfg = self.state.translate.clone();
        let translator = self.translator.clone();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = translator.translate(&cfg, &text);
            let _ = tx.send(Msg::TranslateTest {
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn lookup_or_queue_tr(&mut self, text: &str) -> Option<String> {
        let cfg = &self.state.translate;
        if !cfg.enabled || !crate::translate::needs_translate(text, &cfg.target_lang) {
            return None;
        }
        let key = crate::translate::cache_key(&cfg.target_lang, text);
        if let Some(v) = self.trans_mem.get(&key) {
            return Some(v.clone());
        }
        if let Some(v) = self.store.load_translation(&key) {
            self.trans_mem.insert(key, v.clone());
            return Some(v);
        }
        if !self.trans_pending.contains(&key) {
            self.trans_pending.insert(key.clone());
            let _ = self
                .trans_tx
                .send((self.trans_gen, key, cfg.clone(), text.to_string()));
        }
        None
    }

    fn clear_translations(&mut self) {
        self.trans_gen = self.trans_gen.wrapping_add(1);
        self.trans_mem.clear();
        self.trans_pending.clear();
        self.store.clear_translations();
        self.status = "已清空本地翻译缓存，正在重新翻译…".to_string();
        self.ctx.request_repaint();
    }

    fn request_repo_home(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        self.repo_home_loading = true;
        self.repo_home_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let t0 = Instant::now();
            let res = client.repo_home(&owner, &name);
            let _ = tx.send(Msg::RepoHome {
                repo: full,
                res,
                ms: t0.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    fn request_repo_object(&mut self, path: String) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        let branch = if self.active_branch.is_empty() {
            "HEAD"
        } else {
            self.active_branch.as_str()
        };
        let expr = if path.is_empty() {
            format!("{branch}:")
        } else {
            format!("{branch}:{path}")
        };
        self.code_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.repo_object(&owner, &name, &expr);
            let _ = tx.send(Msg::RepoObj {
                repo: full,
                path,
                res,
            });
            ctx.request_repaint();
        });
    }

    fn request_branches(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        self.branches_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.repo_branches(&owner, &name);
            let _ = tx.send(Msg::RepoBranches { repo: full, res });
            ctx.request_repaint();
        });
    }

    fn request_branch_root(&mut self, branch: String) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        self.repo_home_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.repo_branch_root(&owner, &name, &branch);
            let _ = tx.send(Msg::BranchRoot {
                repo: full,
                branch,
                res,
            });
            ctx.request_repaint();
        });
    }

    fn request_releases(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)) else {
            return;
        };
        let (owner, name, full) = (
            repo.owner.clone(),
            repo.name.clone(),
            repo.name_with_owner.clone(),
        );
        self.releases_loading = true;
        self.releases_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.repo_releases(&owner, &name);
            let _ = tx.send(Msg::RepoReleases { repo: full, res });
            ctx.request_repaint();
        });
    }

    fn request_profile(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.profile_loading = true;
        self.profile_error = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.viewer_profile();
            let _ = tx.send(Msg::ProfileData(res));
            ctx.request_repaint();
        });
    }

    fn request_stars(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.stars_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.viewer_stars();
            let _ = tx.send(Msg::StarsData(res));
            ctx.request_repaint();
        });
    }

    fn request_gists(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.gists_loading = true;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.viewer_gists();
            let _ = tx.send(Msg::GistsData(res));
            ctx.request_repaint();
        });
    }

    fn request_orgs(&mut self) {
        let Some(client) = self.client.clone() else {
            return;
        };
        self.orgs_loading = true;
        let login = if self.viewer.login.is_empty() {
            self.login.clone()
        } else {
            self.viewer.login.clone()
        };
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.viewer_orgs(&login);
            let _ = tx.send(Msg::OrgsData(res));
            ctx.request_repaint();
        });
    }

    fn open_org(&mut self, org_login: &str) {
        let login = org_login.trim().to_string();
        if login.is_empty() {
            return;
        }
        self.active_org = Some(login.clone());
        self.org_sub_tab = OrgSubTab::Overview;
        self.org_repo_filter.clear();
        self.org_repo_lang.clear();
        self.org_repo_sort = OrgRepoSort::Pushed;
        self.org_detail = None;
        self.org_detail_err = None;
        self.state
            .layout
            .current_root_mut()
            .ensure_panel_focused(crate::dock::PanelKind::Profile);
        self.request_org_detail(&login);
    }

    fn request_org_detail(&mut self, org_login: &str) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let login = org_login.trim().to_string();
        if login.is_empty() {
            return;
        }
        self.org_detail_loading = true;
        self.org_detail_err = None;
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.org_detail(&login);
            let _ = tx.send(Msg::OrgDetailData { login, res });
            ctx.request_repaint();
        });
    }

    fn request_save_profile(&mut self) {
        if self.profile_saving {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        self.profile_saving = true;
        self.profile_save_msg = None;
        self.profile_save_err = None;
        let (n, b, c, l, bl) = (
            self.edit_name.clone(),
            self.edit_bio.clone(),
            self.edit_company.clone(),
            self.edit_location.clone(),
            self.edit_blog.clone(),
        );
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        std::thread::spawn(move || {
            let res = client.update_profile(&n, &b, &c, &l, &bl);
            let _ = tx.send(Msg::ProfileSaved(res));
            ctx.request_repaint();
        });
    }

    /// `--repo owner/name`：选中指定仓库；不在列表里就临时插一条（用于截图自查公开仓库）
    fn force_select(&mut self, full: &str) -> usize {
        let lower = full.to_lowercase();
        if let Some(i) = self
            .repos
            .iter()
            .position(|r| r.name_with_owner.to_lowercase() == lower)
        {
            return i;
        }
        let mut parts = full.splitn(2, '/');
        let owner = parts.next().unwrap_or_default().to_string();
        let name = parts.next().unwrap_or_default().to_string();
        self.repos.insert(
            0,
            Repo {
                name_with_owner: format!("{owner}/{name}"),
                owner,
                name,
                description: String::new(),
                is_private: false,
                stars: 0,
                open_issues: 0,
                open_prs: 0,
                updated_at: String::new(),
                lang: None,
            },
        );
        0
    }

    fn select_repo(&mut self, idx: usize) {
        if self.selected_repo == Some(idx) {
            return;
        }
        let full = self.repos[idx].name_with_owner.clone();
        self.selected_repo = Some(idx);
        self.selected_item = None;
        self.detail = None;
        self.detail_view = DetailView::Item;
        self.detail_error = None;
        self.code_path.clear();
        self.code_file = None;
        self.selected_file_path = None;
        self.active_branch.clear();
        self.branches.clear();
        self.branch_menu_open = false;
        self.releases.clear();
        self.releases_error = None;
        self.repo_home_error = None;
        if let Some(cached_home) = self.store.load_repo_home(&full) {
            self.code_entries = cached_home.entries.clone();
            self.active_branch = cached_home.default_branch.clone();
            self.repo_home = Some(cached_home);
            self.repo_home_repo = full.clone();
        } else {
            self.repo_home = None;
            self.code_entries.clear();
            self.repo_home_repo.clear();
        }
        if self.tab == Tab::Code {
            self.request_repo_home();
        }

        // 启动预取已经覆盖这个仓库（同一筛选）就别重复发请求
        let prefetched =
            self.items_repo.eq_ignore_ascii_case(&full) && self.items_filter == self.filter_code();
        if prefetched {
            crate::timing::mark("命中启动预取，不重复请求列表");
        } else {
            if let Some(cached) = self.store.load_items(&full, self.filter_code()) {
                self.items = cached;
                self.items_repo = full.clone();
                self.items_filter = self.filter_code();
                self.items_error = None;
                self.status = "已显示缓存 · 正在刷新…".to_string();
            } else {
                self.items = ItemsPayload::default();
                self.items_error = None;
            }
            self.request_items();
        }

        self.state.last_repo = Some(full);
        crate::state::save(&self.state);
    }

    fn close_detail(&mut self) {
        self.selected_item = None;
        self.detail_wide = false;
        self.detail_tab = DetailTab::Conversation;
        self.pr_files_loading = false;
        self.pr_files_error = None;
        self.state_confirm = false;
        self.comment_error = None;
        self.label_editor_open = false;
        self.label_error = None;
        self.diff.clear();
    }

    fn open_item(&mut self, number: u64) {
        self.selected_item = Some(number);
        self.selected_file_path = None;
        self.detail_view = DetailView::Item;
        self.state
            .layout
            .current_root_mut()
            .ensure_panel_focused(crate::dock::PanelKind::Detail);
        self.detail_tab = DetailTab::Conversation;
        self.detail_wide = false;
        self.pr_files_loading = false;
        self.pr_files_error = None;
        self.state_confirm = false;
        self.comment_draft.clear();
        self.comment_preview = false;
        self.comment_error = None;
        self.label_editor_open = false;
        self.label_error = None;
        self.diff.clear();
        let cached = self
            .selected_repo
            .and_then(|i| self.repos.get(i))
            .and_then(|r| self.store.load_detail(&r.name_with_owner, number));
        self.detail = cached;
        self.detail_error = None;
        self.request_detail(number);
    }

    fn toggle_theme(&mut self) {
        self.theme = match self.theme.mode {
            Mode::Dark => Theme::light(),
            Mode::Light => Theme::dark(),
        };
        self.theme.apply(&self.ctx);
        self.win
            .apply_theme(self.theme.mode == Mode::Dark, self.theme.bg_default);
        self.state.dark = Some(self.theme.mode == Mode::Dark);
        crate::state::save(&self.state);
    }

    /// `--shot` 模式：数据到齐后自动打开第一条，凑满三栏再截图退出
    fn maybe_shoot(&mut self) {
        let Some(path) = self.shot.clone() else {
            return;
        };
        if self.shot_requested {
            return;
        }
        self.ctx
            .request_repaint_after(Duration::from_millis(120));

        if self.start.elapsed() < self.shot_delay {
            return;
        }

        if self.selected_item.is_none() && !self.items.items.is_empty() {
            let n = self.items.items[0].number;
            self.open_item(n);
            return;
        }

        let busy = self.repos_loading || self.items_loading || self.detail_loading;
        let ready = self.selected_item.is_none() || self.detail.is_some();
        if busy || !ready {
            return;
        }

        self.shot_requested = true;
        crate::timing::mark("已请求窗口截图");
        self.ctx.request_screenshot(move |img| {
            match crate::shot::write_bmp(&path, &img) {
                Ok(()) => println!(
                    "截图已保存：{path}（{}x{}）",
                    img.width(),
                    img.height()
                ),
                Err(e) => eprintln!("写截图失败：{e}"),
            }
            std::process::exit(0);
        });
    }

    fn visible_items(&self) -> Vec<&Item> {
        let f = self.item_filter.trim().to_lowercase();
        self.items
            .items
            .iter()
            .filter(|it| {
                let kind_ok = match self.tab {
                    Tab::Issues => it.kind == ItemKind::Issue,
                    Tab::PullRequests => it.kind == ItemKind::PullRequest,
                    Tab::Code => false,
                };
                if !kind_ok {
                    return false;
                }
                if f.is_empty() {
                    return true;
                }
                it.title.to_lowercase().contains(&f)
                    || it.author.to_lowercase().contains(&f)
                    || format!("#{}", it.number).contains(&f)
                    || it.labels.iter().any(|l| l.name.to_lowercase().contains(&f))
            })
            .collect()
    }

    // ---------- 布局 ----------

    fn header(&mut self, ui: &mut Ui, t: &Theme) {
        let mut want_refresh = false;
        let mut want_focus_panel: Option<crate::dock::PanelKind> = None;
        let mut want_jump: Option<String> = None;
        let mut want_toggle_profile = false;
        let mut want_toggle_ws = false;
        let mut want_open_translate = false;
        let mut want_new_issue = false;

        let unread_count = self.notifications.iter().filter(|n| n.unread).count();

        egui::Panel::top("header")
            .exact_size(52.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.bg_muted).inner_margin(Margin::symmetric(14, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // GitHub 官方标志
                    let (logo_rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    if let Some(tex) = &self.github_logo {
                        egui::Image::new((tex.id(), vec2(24.0, 24.0)))
                            .tint(t.fg_default)
                            .paint_at(ui, logo_rect);
                    } else {
                        ui.painter_at(logo_rect)
                            .circle_filled(logo_rect.center(), 11.0, t.fg_default);
                    }

                    ui.label(
                        RichText::new("GitHub-d")
                            .font(bold(15.0))
                            .color(t.fg_default),
                    );

                    ui.add_space(6.0);
                    let lang = self.ui_lang;
                    let ws_disp = crate::i18n::tr(lang, &self.state.layout.active);
                    let ws_label = format!("{}{}", crate::i18n::tr(lang, "工作区："), ws_disp);
                    let ws_resp = chip_button(ui, &ws_label, self.workspace_menu_open, t)
                        .on_hover_text("切换、保存或自定义 AE 风格工作区布局");
                    self.workspace_btn_rect = Some(ws_resp.rect);
                    if ws_resp.clicked() {
                        want_toggle_ws = true;
                    }

                    ui.add_space(4.0);
                    let jump_resp = ui.add(
                        TextEdit::singleline(&mut self.jump_input)
                            .hint_text(crate::i18n::tr(lang, "直达 owner/repo (Ctrl+K)…"))
                            .desired_width(175.0),
                    );
                    if self.focus_jump {
                        jump_resp.request_focus();
                        self.focus_jump = false;
                    }
                    if jump_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        if let Some(full) = Self::parse_repo_input(&self.jump_input) {
                            want_jump = Some(full);
                        } else if !self.jump_input.trim().is_empty() {
                            self.status = "请输入 owner/repo 或 GitHub 仓库链接".to_string();
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // 个人头像按钮（点击展开类似 GitHub 网页版的账号菜单）
                        let (av_rect, av_resp) =
                            ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                        self.profile_btn_rect = Some(av_rect);
                        let av_p = ui.painter_at(av_rect);
                        if let Some(tex) = &self.avatar_tex {
                            egui::Image::new((tex.id(), vec2(28.0, 28.0)))
                                .corner_radius(CornerRadius::same(14))
                                .paint_at(ui, av_rect);
                        } else {
                            avatar(
                                &av_p,
                                av_rect.center(),
                                14.0,
                                if self.login.is_empty() {
                                    "G"
                                } else {
                                    &self.login
                                },
                                t,
                            );
                        }
                        let ring_col = if self.profile_menu_open || av_resp.hovered() {
                            t.accent_emphasis
                        } else {
                            t.border_default
                        };
                        av_p.circle_stroke(av_rect.center(), 13.5, Stroke::new(1.2, ring_col));
                        if av_resp.clicked() {
                            want_toggle_profile = true;
                        }

                        let bell_tip = if unread_count > 0 {
                            format!("通知收件箱（{unread_count} 条未读）")
                        } else {
                            "通知收件箱".to_string()
                        };
                        if icon_button(
                            ui,
                            icons::bell,
                            false,
                            unread_count > 0,
                            &bell_tip,
                            t,
                        )
                        .clicked()
                        {
                            want_focus_panel = Some(crate::dock::PanelKind::Notifications);
                        }

                        if icon_button(
                            ui,
                            icons::globe,
                            self.state.translate.enabled,
                            false,
                            "全局内容翻译设置",
                            t,
                        )
                        .clicked()
                        {
                            want_open_translate = true;
                        }

                        if self.selected_repo.is_some()
                            && icon_button(ui, icons::plus, false, false, "新建 Issue", t).clicked()
                        {
                            want_new_issue = true;
                        }

                        if icon_tex_button(
                            ui,
                            self.refresh_tex.as_ref(),
                            icons::refresh,
                            "刷新全部数据 (F5)",
                            t,
                        )
                        .clicked()
                        {
                            want_refresh = true;
                        }

                        if icon_button(ui, icons::search, false, false, "跨仓全局搜索", t)
                            .clicked()
                        {
                            want_focus_panel = Some(crate::dock::PanelKind::Search);
                        }
                    });
                });
            });

        if want_toggle_ws {
            self.workspace_menu_open = !self.workspace_menu_open;
            self.profile_menu_open = false;
        }
        if want_toggle_profile {
            self.profile_menu_open = !self.profile_menu_open;
            self.workspace_menu_open = false;
        }
        if want_open_translate {
            if self.translate_modal_open && self.settings_tab == SettingsTab::Translate {
                self.translate_modal_open = false;
            } else {
                self.translate_modal_open = true;
                self.settings_tab = SettingsTab::Translate;
            }
            self.profile_menu_open = false;
            self.workspace_menu_open = false;
        }
        if want_new_issue {
            self.new_issue_open = true;
            self.new_issue_error = None;
            self.profile_menu_open = false;
            self.workspace_menu_open = false;
        }
        if let Some(kind) = want_focus_panel {
            self.state.layout.current_root_mut().ensure_panel_focused(kind);
            crate::state::save(&self.state);
            if kind == crate::dock::PanelKind::Notifications
                && self.notifications.is_empty()
                && !self.notif_loading
            {
                self.request_notifications();
            }
        }
        if let Some(full) = want_jump {
            self.jump_input.clear();
            self.open_external_repo(&full);
        }
        if want_refresh {
            self.refresh_all();
            self.request_notifications();
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, t: &Theme) {
        let mut clicked: Option<usize> = None;

        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            ui.label(
                RichText::new(crate::i18n::tr(self.ui_lang, "仓库"))
                    .font(bold(13.0))
                    .color(t.fg_default),
            );
            ui.label(
                RichText::new(self.repos.len().to_string())
                    .font(prop(12.0))
                    .color(t.fg_muted),
            );
            if self.repos_loading {
                ui.add_space(4.0);
                let (r, _) = ui.allocate_exact_size(vec2(20.0, 16.0), Sense::hover());
                icons::dots(&ui.painter_at(r), r.center(), 5.0, t.fg_muted);
            }
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let w = (ui.available_width() - 24.0).max(80.0);
            ui.add(
                TextEdit::singleline(&mut self.repo_filter)
                    .hint_text("筛选仓库…")
                    .desired_width(w),
            );
        });
        ui.add_space(8.0);

        if let Some(err) = &self.repos_error {
            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_space(14.0);
                ui.label(RichText::new(err).font(prop(12.5)).color(t.danger));
            });
        }

        let f = self.repo_filter.trim().to_lowercase();
        let filtered: Vec<usize> = (0..self.repos.len())
            .filter(|i| {
                f.is_empty()
                    || self.repos[*i]
                        .name_with_owner
                        .to_lowercase()
                        .contains(&f)
            })
            .collect();

        let selected = self.selected_repo;
        let tr_names: Vec<Option<String>> =
            if self.state.translate.enabled && self.state.translate.repo_name {
                filtered
                    .iter()
                    .map(|&idx| {
                        let name = self.repos[idx].name.clone();
                        self.lookup_or_queue_tr(&name)
                    })
                    .collect()
            } else {
                vec![None; filtered.len()]
            };
        let bilingual = self.state.translate.bilingual;

        let lang = self.ui_lang;
        ScrollArea::vertical()
            .id_salt("repos_scroll")
            .auto_shrink([false, false])
            .show_rows(ui, REPO_ROW_H, filtered.len(), |ui, range| {
                for i in range {
                    let idx = filtered[i];
                    let repo = &self.repos[idx];
                    let tr_name = tr_names.get(i).and_then(|x| x.as_deref());
                    if draw_repo_row(ui, repo, selected == Some(idx), tr_name, bilingual, t, lang)
                        .clicked()
                    {
                        clicked = Some(idx);
                    }
                }
            });

        if let Some(idx) = clicked {
            self.select_repo(idx);
        }
    }

    fn main_panel(&mut self, ui: &mut Ui, t: &Theme) {
        let mut want_tab: Option<Tab> = None;
        let mut want_filter: Option<StateFilter> = None;
        let mut clicked_item: Option<u64> = None;

        {
            if self.selected_repo.is_none() {
                empty_state(ui, t, "从左侧选一个仓库", "一次 GraphQL 请求拉完 issue 与 PR");
                return;
            }

            if let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)).cloned() {
                if !repo.description.trim().is_empty() {
                    let desc_tr = if self.state.translate.enabled && self.state.translate.repo_desc
                    {
                        self.lookup_or_queue_tr(&repo.description)
                    } else {
                        None
                    };
                    let shown = match desc_tr {
                        Some(tr) if self.state.translate.bilingual => {
                            format!("{tr}  ·  {}", repo.description)
                        }
                        Some(tr) => tr,
                        None => repo.description.clone(),
                    };
                    Frame::new()
                        .inner_margin(Margin::symmetric(16, 4))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(shown).font(prop(12.0)).color(t.fg_muted),
                                )
                                .selectable(true)
                                .wrap(),
                            );
                        });
                }
            }

            // 标签页
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                if tab_button(
                    ui,
                    Some(icons::code),
                    "Code",
                    None,
                    self.tab == Tab::Code,
                    t,
                )
                .clicked()
                {
                    want_tab = Some(Tab::Code);
                }
                if tab_button(
                    ui,
                    Some(icons::issue_open),
                    "Issues",
                    Some(self.items.issue_total),
                    self.tab == Tab::Issues,
                    t,
                )
                .clicked()
                {
                    want_tab = Some(Tab::Issues);
                }
                if tab_button(
                    ui,
                    Some(icons::pr_open),
                    "Pull requests",
                    Some(self.items.pr_total),
                    self.tab == Tab::PullRequests,
                    t,
                )
                .clicked()
                {
                    want_tab = Some(Tab::PullRequests);
                }
            });
            let y = ui.cursor().top();
            let xr = ui.available_rect_before_wrap().x_range();
            ui.painter()
                .hline(xr, y, Stroke::new(1.0, t.border_default));

            if let Some(tab) = want_tab {
                self.tab = tab;
                if tab == Tab::Code
                    && (self.repo_home.is_none() || self.repo_home_repo.is_empty())
                {
                    self.request_repo_home();
                }
            }

            if self.tab == Tab::Code {
                self.repo_home_view(ui, t);
                return;
            }

            // 状态筛选 + 新建 Issue
            ui.add_space(10.0);
            let mut want_new_issue = false;
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                for (label, f) in [
                    (crate::i18n::tr(self.ui_lang, "开放"), StateFilter::Open),
                    (crate::i18n::tr(self.ui_lang, "已关闭"), StateFilter::Closed),
                    (crate::i18n::tr(self.ui_lang, "全部"), StateFilter::All),
                ] {
                    if chip_button(ui, label, self.state_filter == f, t).clicked() {
                        want_filter = Some(f);
                    }
                }
                if self.items_loading {
                    ui.add_space(6.0);
                    let (r, _) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::hover());
                    icons::dots(&ui.painter_at(r), r.center(), 5.0, t.fg_muted);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(14.0);
                    if primer_button(ui, crate::i18n::tr(self.ui_lang, "新建 Issue"), t, true)
                        .clicked()
                    {
                        want_new_issue = true;
                    }
                    let fw = (ui.available_width() - 8.0).clamp(100.0, 190.0);
                    ui.add(
                        TextEdit::singleline(&mut self.item_filter)
                            .hint_text(crate::i18n::tr(self.ui_lang, "筛选标题 / 作者 / #号"))
                            .desired_width(fw),
                    );
                });
            });
            if want_new_issue {
                self.new_issue_open = true;
                self.new_issue_error = None;
            }
            ui.add_space(10.0);

            let visible = self.visible_items();
            let net_err = self.items_error.as_deref().or(self.repos_error.as_deref());
            let mut want_retry = false;
            let mut abort_empty_err = false;
            if let Some(err) = net_err {
                if visible.is_empty() && self.items.items.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(err).font(prop(13.0)).color(t.danger));
                        ui.add_space(8.0);
                        if primer_button(ui, "重试", t, false).clicked() {
                            want_retry = true;
                        }
                    });
                    abort_empty_err = true;
                } else {
                    Frame::new()
                        .fill(t.bg_muted)
                        .stroke(Stroke::new(1.0, t.danger))
                        .corner_radius(6)
                        .inner_margin(Margin::symmetric(12, 6))
                        .outer_margin(Margin::symmetric(14, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("当前显示本地缓存 · 网络异常：{err}"))
                                        .font(prop(12.0))
                                        .color(t.danger),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if primer_button(ui, "重试", t, false).clicked() {
                                        want_retry = true;
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                }
            }

            if !abort_empty_err && visible.is_empty() && !self.items_loading {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("这里没有内容")
                            .font(bold(15.0))
                            .color(t.fg_muted),
                    );
                    ui.label(
                        RichText::new("换个状态筛选，或清空上方筛选框")
                            .font(prop(12.5))
                            .color(t.fg_subtle),
                    );
                });
                return;
            }
            if abort_empty_err {
                if want_retry {
                    self.refresh_all();
                }
                return;
            }

            let selected = self.selected_item;
            let (has_next, total_for_tab, loaded_for_tab) = match self.tab {
                Tab::Issues => (
                    self.items.issue_has_next,
                    self.items.issue_total,
                    self.items
                        .items
                        .iter()
                        .filter(|it| it.kind == ItemKind::Issue)
                        .count(),
                ),
                Tab::PullRequests => (
                    self.items.pr_has_next,
                    self.items.pr_total,
                    self.items
                        .items
                        .iter()
                        .filter(|it| it.kind == ItemKind::PullRequest)
                        .count(),
                ),
                Tab::Code => (false, 0, 0),
            };
            let mut want_more = false;
            let footer_h = if has_next || self.items_loading_more { 48.0 } else { 0.0 };
            let list_h = (ui.available_height() - footer_h).max(120.0);

            let visible_owned: Vec<Item> = visible.into_iter().cloned().collect();
            let tr_titles: Vec<Option<String>> =
                if self.state.translate.enabled && self.state.translate.item_title {
                    visible_owned
                        .iter()
                        .map(|it| self.lookup_or_queue_tr(&it.title))
                        .collect()
                } else {
                    vec![None; visible_owned.len()]
                };
            let lang = self.ui_lang;
            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), list_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show_rows(ui, ITEM_ROW_H, visible_owned.len(), |ui, range| {
                            for i in range {
                                let it = &visible_owned[i];
                                let tr_title = tr_titles.get(i).and_then(|x| x.as_deref());
                                if draw_item_row(
                                    ui,
                                    it,
                                    selected == Some(it.number),
                                    tr_title,
                                    t,
                                    lang,
                                )
                                .clicked()
                                {
                                    clicked_item = Some(it.number);
                                }
                            }
                        });
                },
            );

            if has_next || self.items_loading_more {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("已加载 {} / {} 条", loaded_for_tab, total_for_tab))
                                    .font(prop(12.0))
                                    .color(t.fg_muted),
                            );
                            ui.add_space(10.0);
                            let label = if self.items_loading_more {
                                "加载中…"
                            } else {
                                "加载更多"
                            };
                            if primer_button(ui, label, t, false).clicked() && !self.items_loading_more {
                                want_more = true;
                            }
                        });
                    });
            }
            if want_more {
                self.request_more();
            }
            if want_retry {
                self.refresh_all();
            }
        }

        if let Some(f) = want_filter {
            if self.state_filter != f {
                self.state_filter = f;
                if let Some(full) = self
                    .selected_repo
                    .and_then(|i| self.repos.get(i))
                    .map(|r| r.name_with_owner.clone())
                {
                    if let Some(cached) = self.store.load_items(&full, self.filter_code()) {
                        self.items = cached;
                        self.items_repo = full;
                        self.items_filter = self.filter_code();
                        self.items_error = None;
                        self.status = "已显示缓存 · 正在刷新…".to_string();
                    }
                }
                self.request_items();
            }
        }
        if let Some(n) = clicked_item {
            self.open_item(n);
        }
    }

    fn repo_home_view(&mut self, ui: &mut Ui, t: &Theme) {
        let Some(repo) = self.selected_repo.and_then(|i| self.repos.get(i)).cloned() else {
            return;
        };
        let full = repo.name_with_owner.clone();

        if self.repo_home.is_none() && !self.repo_home_loading {
            if let Some(err) = self.repo_home_error.clone() {
                let mut want_retry = false;
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(&err).font(prop(13.0)).color(t.danger));
                    ui.add_space(8.0);
                    if compact_button(ui, "重试", t, false).clicked() {
                        want_retry = true;
                    }
                });
                if want_retry {
                    self.request_repo_home();
                }
                return;
            }
            ui.add_space(24.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("正在加载项目首页…")
                        .font(prop(13.0))
                        .color(t.fg_muted),
                );
            });
            return;
        }

        let Some(home) = self.repo_home.clone() else {
            return;
        };

        let mut want_obj: Option<String> = None;
        let mut want_back_root = false;
        let mut want_back_dir = false;
        let mut want_refresh_home = false;
        let mut want_toggle_branch_menu = false;
        let mut want_open_releases = false;
        let cur_branch = if self.active_branch.is_empty() {
            home.default_branch.clone()
        } else {
            self.active_branch.clone()
        };

        let tr_desc = if self.state.translate.enabled
            && self.state.translate.repo_desc
            && !home.description.trim().is_empty()
        {
            self.lookup_or_queue_tr(&home.description)
        } else {
            None
        };
        let tr_readme = if self.state.translate.enabled && self.state.translate.item_body {
            home.readme
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .and_then(|s| self.lookup_or_queue_tr(s))
        } else {
            None
        };
        let bilingual = self.state.translate.bilingual;

        ScrollArea::vertical()
            .id_salt("repo_home_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        // 1. 仓库概览卡片
                        Frame::new()
                            .fill(t.bg_muted)
                            .stroke(Stroke::new(1.0, t.border_default))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&full)
                                                .font(bold(15.0))
                                                .color(t.fg_default),
                                        )
                                        .selectable(true),
                                    );
                                    let vis = if repo.is_private { "私有" } else { "公开" };
                                    ui.label(
                                        RichText::new(format!("  [{vis}]"))
                                            .font(prop(11.5))
                                            .color(t.fg_muted),
                                    );
                                    ui.add_space(6.0);
                                    let br_resp = chip_button(
                                        ui,
                                        &format!("分支: {cur_branch}"),
                                        self.branch_menu_open,
                                        t,
                                    )
                                    .on_hover_text("点击切换分支");
                                    self.branch_btn_rect = Some(br_resp.rect);
                                    if br_resp.clicked() {
                                        want_toggle_branch_menu = true;
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if compact_button(ui, "复制 Clone 地址", t, false).clicked()
                                        {
                                            ui.ctx()
                                                .copy_text(format!("https://github.com/{full}.git"));
                                            self.status =
                                                "已复制 HTTPS 克隆地址到剪贴板".to_string();
                                        }
                                        if compact_button(ui, "刷新", t, false).clicked() {
                                            want_refresh_home = true;
                                        }
                                    });
                                });

                                if !home.description.trim().is_empty() {
                                    ui.add_space(6.0);
                                    let shown = match &tr_desc {
                                        Some(tr) if bilingual => {
                                            format!("{tr}\n{}", home.description)
                                        }
                                        Some(tr) => tr.clone(),
                                        None => home.description.clone(),
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(shown)
                                                .font(prop(13.0))
                                                .color(t.fg_default),
                                        )
                                        .selectable(true)
                                        .wrap(),
                                    );
                                }

                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("★ {} Stars", home.stars))
                                            .font(prop(12.0))
                                            .color(t.fg_muted),
                                    );
                                    ui.label(
                                        RichText::new(format!("·  Forks {}", home.forks))
                                            .font(prop(12.0))
                                            .color(t.fg_muted),
                                    );
                                    ui.label(
                                        RichText::new(format!("·  Watch {}", home.watchers))
                                            .font(prop(12.0))
                                            .color(t.fg_muted),
                                    );
                                    if !home.license.is_empty() {
                                        ui.label(
                                            RichText::new(format!("·  协议 {}", home.license))
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                        );
                                    }
                                    if let Some(rel) = &home.latest_release {
                                        ui.label(
                                            RichText::new("·")
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                        );
                                        let rel_txt = format!("Release {rel}");
                                        let rel_w = md::text_width(ui.painter(), &rel_txt, &mono(11.5)) + 14.0;
                                        let (rel_r, rel_resp) = ui.allocate_exact_size(
                                            vec2(rel_w, 20.0),
                                            Sense::click(),
                                        );
                                        let rp = ui.painter_at(rel_r);
                                        rp.rect_filled(
                                            rel_r,
                                            CornerRadius::same(10),
                                            if rel_resp.hovered() {
                                                t.btn_bg_hover
                                            } else {
                                                t.success_muted
                                            },
                                        );
                                        rp.rect_stroke(
                                            rel_r,
                                            CornerRadius::same(10),
                                            Stroke::new(
                                                1.0,
                                                if rel_resp.hovered() { t.open } else { t.border_muted },
                                            ),
                                            StrokeKind::Inside,
                                        );
                                        rp.text(
                                            rel_r.center(),
                                            Align2::CENTER_CENTER,
                                            rel_txt,
                                            mono(11.5),
                                            t.open,
                                        );
                                        if rel_resp.on_hover_text("点击在详情面板查看 Releases").clicked() {
                                            want_open_releases = true;
                                        }
                                    }
                                    if !home.homepage_url.is_empty() {
                                        ui.label(
                                            RichText::new("·")
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                        );
                                        let hp_resp = ui.add(
                                            egui::Label::new(
                                                RichText::new(&home.homepage_url)
                                                    .font(prop(12.0))
                                                    .color(t.accent_fg),
                                            )
                                            .sense(Sense::click()),
                                        );
                                        if hp_resp.hovered() {
                                            ui.painter().rect_filled(
                                                hp_resp.rect.expand2(vec2(4.0, 1.5)),
                                                CornerRadius::same(4),
                                                t.accent_muted.linear_multiply(2.0),
                                            );
                                        }
                                        if hp_resp.clone().on_hover_text(&home.homepage_url).clicked() {
                                            ui.ctx().open_url(egui::OpenUrl::new_tab(
                                                home.homepage_url.clone(),
                                            ));
                                        }
                                    }
                                });

                                if !home.topics.is_empty() {
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        for tp in &home.topics {
                                            let pill = Label {
                                                name: tp.clone(),
                                                color: "1f6feb".to_string(),
                                            };
                                            let w = md::text_width(
                                                ui.painter(),
                                                &pill.name,
                                                &prop(11.5),
                                            ) + 14.0;
                                            let (r, _) = ui.allocate_exact_size(
                                                vec2(w, 20.0),
                                                Sense::hover(),
                                            );
                                            draw_pill(&ui.painter_at(r), r.min, &pill, t);
                                        }
                                    });
                                }
                            });

                        ui.add_space(12.0);

                        // 2. 文件树浏览器 / 代码预览卡片
                        Frame::new()
                            .fill(t.bg_default)
                            .stroke(Stroke::new(1.0, t.border_default))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let crumb = if self.code_path.is_empty() {
                                        format!("{cur_branch} /")
                                    } else {
                                        format!("{cur_branch} / {}", self.code_path)
                                    };
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(crumb).font(mono(12.5)).color(t.fg_default),
                                        )
                                        .selectable(true),
                                    );
                                    if self.code_loading {
                                        ui.add_space(6.0);
                                        let (r, _) =
                                            ui.allocate_exact_size(vec2(20.0, 16.0), Sense::hover());
                                        icons::dots(&ui.painter_at(r), r.center(), 4.5, t.fg_muted);
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !self.code_path.is_empty() {
                                            if compact_button(ui, "根目录", t, false).clicked() {
                                                want_back_root = true;
                                            }
                                            if compact_button(ui, "上级目录", t, false).clicked() {
                                                want_back_dir = true;
                                            }
                                        }
                                    });
                                });

                                ui.add_space(6.0);
                                let y = ui.cursor().top();
                                ui.painter().hline(
                                    ui.available_rect_before_wrap().x_range(),
                                    y,
                                    Stroke::new(1.0, t.border_muted),
                                );
                                ui.add_space(6.0);

                                if self.code_entries.is_empty() {
                                    ui.label(
                                        RichText::new("（空目录）")
                                            .font(prop(12.5))
                                            .color(t.fg_muted),
                                    );
                                } else {
                                    for ent in &self.code_entries {
                                        let next_path = if self.code_path.is_empty() {
                                            ent.name.clone()
                                        } else {
                                            format!("{}/{}", self.code_path, ent.name)
                                        };
                                        let is_file_sel = !ent.is_dir
                                            && self.detail_view == DetailView::File
                                            && self.selected_file_path.as_deref() == Some(next_path.as_str());
                                        let (rect, resp) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 28.0),
                                            Sense::click(),
                                        );
                                        if is_file_sel {
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(4),
                                                t.accent_muted,
                                            );
                                            ui.painter().rect_filled(
                                                Rect::from_min_size(rect.min, vec2(2.5, rect.height())),
                                                CornerRadius::same(1),
                                                t.accent_emphasis,
                                            );
                                        } else if resp.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                CornerRadius::same(4),
                                                t.btn_bg_hover,
                                            );
                                        }
                                        let p = ui.painter_at(rect);
                                        let icon_center = pos2(rect.left() + 16.0, rect.center().y);
                                        if ent.is_dir {
                                            let dir_col = if t.mode == Mode::Dark {
                                                Color32::from_rgb(0x79, 0xc0, 0xff)
                                            } else {
                                                Color32::from_rgb(0x54, 0xae, 0xff)
                                            };
                                            icons::folder(&p, icon_center, 7.0, dir_col);
                                        } else {
                                            icons::file(
                                                &p,
                                                icon_center,
                                                7.0,
                                                if is_file_sel { t.accent_fg } else { t.fg_muted },
                                            );
                                        }
                                        let col = if is_file_sel || (resp.hovered() && ent.is_dir) {
                                            t.accent_fg
                                        } else {
                                            t.fg_default
                                        };
                                        p.text(
                                            pos2(rect.left() + 34.0, rect.center().y),
                                            Align2::LEFT_CENTER,
                                            &ent.name,
                                            prop(13.0),
                                            col,
                                        );
                                        if !ent.is_dir {
                                            let sz_s = if ent.size >= 1024 {
                                                format!("{:.1} KB", ent.size as f32 / 1024.0)
                                            } else {
                                                format!("{} B", ent.size)
                                            };
                                            p.text(
                                                pos2(rect.right() - 10.0, rect.center().y),
                                                Align2::RIGHT_CENTER,
                                                sz_s,
                                                mono(11.0),
                                                t.fg_subtle,
                                            );
                                        }
                                        if resp.clicked() {
                                            want_obj = Some(next_path);
                                        }
                                    }
                                }
                            });

                        // 3. README 卡片
                        if let Some(readme) = &home.readme {
                            ui.add_space(12.0);
                            Frame::new()
                                .fill(t.bg_default)
                                .stroke(Stroke::new(1.0, t.border_default))
                                .corner_radius(8)
                                .inner_margin(Margin::symmetric(14, 12))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&home.readme_name)
                                            .font(bold(13.5))
                                            .color(t.fg_default),
                                    );
                                    ui.add_space(6.0);
                                    let y = ui.cursor().top();
                                    ui.painter().hline(
                                        ui.available_rect_before_wrap().x_range(),
                                        y,
                                        Stroke::new(1.0, t.border_muted),
                                    );
                                    ui.add_space(10.0);
                                    let mut md_ctx = md::MdContext {
                                        repo_base: Some((
                                            &repo.owner,
                                            &repo.name,
                                            &cur_branch,
                                        )),
                                        images: Some(&mut self.images),
                                        dark: t.mode == Mode::Dark,
                                        hard_breaks: false,
                                    };
                                    if let Some(tr) = &tr_readme {
                                        md::render_with(ui, tr, t, &mut md_ctx);
                                        if bilingual {
                                            ui.add_space(8.0);
                                            ui.collapsing("查看 README 原文", |ui| {
                                                md::render_with(ui, readme, t, &mut md_ctx);
                                            });
                                        }
                                    } else {
                                        md::render_with(ui, readme, t, &mut md_ctx);
                                    }
                                });
                        }
                    });
            });

        if want_refresh_home {
            self.request_repo_home();
        }
        if want_toggle_branch_menu {
            self.branch_menu_open = !self.branch_menu_open;
            if self.branch_menu_open && self.branches.is_empty() && !self.branches_loading {
                self.request_branches();
            }
        }
        if want_open_releases {
            self.detail_view = DetailView::Releases;
            self.state
                .layout
                .current_root_mut()
                .ensure_panel_focused(crate::dock::PanelKind::Detail);
            if self.releases.is_empty() && !self.releases_loading {
                self.request_releases();
            }
        }
        if want_back_root {
            self.code_path.clear();
            self.code_entries = home.entries;
        } else if want_back_dir {
            if let Some(pos) = self.code_path.rfind('/') {
                let parent = self.code_path[..pos].to_string();
                self.request_repo_object(parent);
            } else {
                self.code_path.clear();
                self.code_entries = home.entries;
            }
        } else if let Some(p) = want_obj {
            self.request_repo_object(p);
        }
    }

    fn profile_panel(&mut self, ui: &mut Ui, t: &Theme) {
        if self.active_org.is_some() {
            self.draw_org_home_view(ui, t);
            return;
        }
        let mut want_tab: Option<ProfileTab> = None;
        let mut want_refresh = false;
        let mut open_repo: Option<String> = None;
        let mut want_open_org: Option<String> = None;
        let mut open_edit_settings = false;

        let repo_count = self
            .profile
            .as_ref()
            .map(|p| p.repo_count as usize)
            .unwrap_or_else(|| {
                self.repos
                    .iter()
                    .filter(|r| r.owner.eq_ignore_ascii_case(&self.viewer.login))
                    .count()
            });
        let lang = self.ui_lang;
        let stars_label = if self.stars.is_empty() {
            "Stars".to_string()
        } else {
            format!("Stars ({})", self.stars.len())
        };
        let orgs_label = if self.orgs.is_empty() {
            crate::i18n::tr(lang, "组织").to_string()
        } else {
            format!("{} ({})", crate::i18n::tr(lang, "组织"), self.orgs.len())
        };
        let repos_label = if repo_count == 0 {
            crate::i18n::tr(lang, "存储库").to_string()
        } else {
            format!("{} ({repo_count})", crate::i18n::tr(lang, "存储库"))
        };

        Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (label, tb) in [
                        (crate::i18n::tr(lang, "概述"), ProfileTab::Overview),
                        (repos_label.as_str(), ProfileTab::Repos),
                        (stars_label.as_str(), ProfileTab::Stars),
                        ("Gists", ProfileTab::Gists),
                        (orgs_label.as_str(), ProfileTab::Orgs),
                    ] {
                        if chip_button(ui, label, self.profile_tab == tb, t).clicked() {
                            want_tab = Some(tb);
                        }
                    }
                    if compact_button(ui, crate::i18n::tr(lang, "刷新"), t, false).clicked() {
                        want_refresh = true;
                    }
                    if self.profile_loading
                        || self.stars_loading
                        || self.gists_loading
                        || self.orgs_loading
                    {
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::hover());
                        icons::dots(&ui.painter_at(r), r.center(), 4.5, t.fg_muted);
                    }
                });
            });

        let y = ui.cursor().top();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            y,
            Stroke::new(1.0, t.border_default),
        );

        if let Some(err) = &self.profile_error {
            Frame::new()
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(RichText::new(err).font(prop(12.5)).color(t.danger));
                });
        }

        ScrollArea::vertical()
            .id_salt("profile_panel_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| match self.profile_tab {
                        ProfileTab::Overview => {
                            let Some(p) = self.profile.clone() else {
                                ui.label(
                                    RichText::new("正在加载个人主页…")
                                        .font(prop(13.0))
                                        .color(t.fg_muted),
                                );
                                return;
                            };
                            let orgs = self.orgs.clone();
                            let avail_w = ui.available_width();
                            if avail_w >= 660.0 {
                                let side_w = 228.0;
                                let main_w = (avail_w - side_w - 20.0).max(300.0);
                                ui.horizontal_top(|ui| {
                                    ui.allocate_ui_with_layout(
                                        vec2(side_w, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(side_w);
                                            draw_profile_sidebar(
                                                ui,
                                                &p,
                                                &orgs,
                                                self.avatar_tex.as_ref(),
                                                &mut self.images,
                                                164.0,
                                                t,
                                                &mut open_edit_settings,
                                                &mut want_open_org,
                                            );
                                        },
                                    );
                                    ui.add_space(20.0);
                                    ui.allocate_ui_with_layout(
                                        vec2(main_w, 0.0),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(main_w);
                                            draw_profile_main(ui, &p, t, &mut open_repo);
                                        },
                                    );
                                });
                            } else {
                                draw_profile_sidebar(
                                    ui,
                                    &p,
                                    &orgs,
                                    self.avatar_tex.as_ref(),
                                    &mut self.images,
                                    72.0,
                                    t,
                                    &mut open_edit_settings,
                                    &mut want_open_org,
                                );
                                ui.add_space(16.0);
                                draw_profile_main(ui, &p, t, &mut open_repo);
                            }
                        }
                        ProfileTab::Repos => {
                            ui.add(
                                TextEdit::singleline(&mut self.repo_filter)
                                    .hint_text("筛选自己的存储库…")
                                    .desired_width(240.0),
                            );
                            ui.add_space(8.0);
                            let q = self.repo_filter.trim().to_lowercase();
                            let own_repos: Vec<Repo> = self
                                .repos
                                .iter()
                                .filter(|r| {
                                    r.owner.eq_ignore_ascii_case(&self.viewer.login)
                                        && (q.is_empty()
                                            || r.name_with_owner.to_lowercase().contains(&q)
                                            || r.description.to_lowercase().contains(&q))
                                })
                                .cloned()
                                .collect();
                            if own_repos.is_empty() {
                                ui.label(
                                    RichText::new("暂无匹配的个人存储库")
                                        .font(prop(13.0))
                                        .color(t.fg_muted),
                                );
                            }
                            for r in &own_repos {
                                let pr = PinnedRepo {
                                    name_with_owner: r.name_with_owner.clone(),
                                    description: r.description.clone(),
                                    is_private: r.is_private,
                                    stars: r.stars,
                                    lang: r.lang.clone(),
                                };
                                draw_pinned_card(
                                    ui,
                                    &pr,
                                    Some(&r.updated_at),
                                    ui.available_width(),
                                    t,
                                    &mut open_repo,
                                );
                                ui.add_space(6.0);
                            }
                        }
                        ProfileTab::Stars => {
                            ui.add(
                                TextEdit::singleline(&mut self.stars_filter)
                                    .hint_text("筛选 Star 仓库…")
                                    .desired_width(240.0),
                            );
                            ui.add_space(8.0);
                            if self.stars.is_empty() && !self.stars_loading {
                                ui.label(
                                    RichText::new("暂无 Star 仓库")
                                        .font(prop(13.0))
                                        .color(t.fg_muted),
                                );
                            }
                            let q = self.stars_filter.trim().to_lowercase();
                            for st in &self.stars {
                                if !q.is_empty()
                                    && !st.name_with_owner.to_lowercase().contains(&q)
                                    && !st.description.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                let pr = PinnedRepo {
                                    name_with_owner: st.name_with_owner.clone(),
                                    description: st.description.clone(),
                                    is_private: false,
                                    stars: st.stars,
                                    lang: st.lang.clone(),
                                };
                                draw_pinned_card(
                                    ui,
                                    &pr,
                                    Some(&st.updated_at),
                                    ui.available_width(),
                                    t,
                                    &mut open_repo,
                                );
                                ui.add_space(6.0);
                            }
                        }
                        ProfileTab::Gists => {
                            if self.gists.is_empty() && !self.gists_loading {
                                ui.label(
                                    RichText::new("暂无 Gist")
                                        .font(prop(13.0))
                                        .color(t.fg_muted),
                                );
                            }
                            for g in &self.gists {
                                Frame::new()
                                    .fill(t.bg_muted)
                                    .stroke(Stroke::new(1.0, t.border_default))
                                    .corner_radius(6)
                                    .inner_margin(Margin::symmetric(12, 8))
                                    .show(ui, |ui| {
                                        let vis = if g.is_public { "公开" } else { "私密" };
                                        let title = if g.description.trim().is_empty() {
                                            format!(
                                                "{} ({vis})",
                                                g.files
                                                    .first()
                                                    .map(|f| f.name.as_str())
                                                    .unwrap_or(&g.id)
                                            )
                                        } else {
                                            format!("{} ({vis})", g.description)
                                        };
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(title)
                                                        .font(bold(13.0))
                                                        .color(t.fg_default),
                                                )
                                                .selectable(true)
                                                .wrap(),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(rel_time(&g.updated_at))
                                                            .font(prop(11.5))
                                                            .color(t.fg_subtle),
                                                    );
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        for gf in &g.files {
                                            let is_sel = self
                                                .selected_gist_file
                                                .as_ref()
                                                .map(|(id, fnm)| id == &g.id && fnm == &gf.name)
                                                .unwrap_or(false);
                                            let lbl = format!("{} ({} B)", gf.name, gf.size);
                                            if chip_button(ui, &lbl, is_sel, t).clicked() {
                                                if is_sel {
                                                    self.selected_gist_file = None;
                                                } else {
                                                    self.selected_gist_file =
                                                        Some((g.id.clone(), gf.name.clone()));
                                                }
                                            }
                                            if is_sel {
                                                ui.add_space(4.0);
                                                let ext =
                                                    gf.name.rsplit('.').next().unwrap_or("");
                                                md::code_block(ui, &gf.text, ext, t);
                                            }
                                        }
                                    });
                                ui.add_space(8.0);
                            }
                        }
                        ProfileTab::Orgs => {
                            if self.orgs.is_empty() && !self.orgs_loading {
                                ui.label(
                                    RichText::new("暂无公开所属组织（私有组织需 token 具备 read:org 权限）")
                                        .font(prop(13.0))
                                        .color(t.fg_muted),
                                );
                            }
                            for o in &self.orgs {
                                Frame::new()
                                    .fill(t.bg_muted)
                                    .stroke(Stroke::new(1.0, t.border_default))
                                    .corner_radius(6)
                                    .inner_margin(Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let (r, _) = ui.allocate_exact_size(
                                                vec2(36.0, 36.0),
                                                Sense::hover(),
                                            );
                                            if !o.avatar_url.is_empty() {
                                                if let crate::img::ImgRef::Ready { tex, .. } =
                                                    self.images.get_or_load(ui.ctx(), &o.avatar_url)
                                                {
                                                    egui::Image::new((tex.id(), vec2(36.0, 36.0)))
                                                        .corner_radius(CornerRadius::same(6))
                                                        .paint_at(ui, r);
                                                } else {
                                                    avatar(
                                                        &ui.painter_at(r),
                                                        r.center(),
                                                        18.0,
                                                        &o.login,
                                                        t,
                                                    );
                                                }
                                            } else {
                                                avatar(
                                                    &ui.painter_at(r),
                                                    r.center(),
                                                    18.0,
                                                    &o.login,
                                                    t,
                                                );
                                            }
                                            ui.add_space(8.0);
                                            ui.vertical(|ui| {
                                                let title = if o.name.is_empty() || o.name == o.login
                                                {
                                                    o.login.clone()
                                                } else {
                                                    format!("{} (@{})", o.name, o.login)
                                                };
                                                ui.horizontal_wrapped(|ui| {
                                                    if link_button(ui, &title, 13.5, t).clicked() {
                                                        want_open_org = Some(o.login.clone());
                                                    }
                                                    if let Some(role) = &o.role {
                                                        let role_cn = match role.as_str() {
                                                            "admin" => "所有者",
                                                            "member" => "成员",
                                                            other => other,
                                                        };
                                                        tag_badge(ui, role_cn, t.accent_fg, t.accent_muted);
                                                    }
                                                    if o.public_repos > 0 {
                                                        tag_badge(
                                                            ui,
                                                            &format!("{} 个公开仓库", o.public_repos),
                                                            t.fg_muted,
                                                            t.bg_neutral_muted,
                                                        );
                                                    }
                                                    if o.followers > 0 {
                                                        tag_badge(
                                                            ui,
                                                            &format!("{} 关注者", o.followers),
                                                            t.fg_muted,
                                                            t.bg_neutral_muted,
                                                        );
                                                    }
                                                });
                                                if !o.description.is_empty() {
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&o.description)
                                                                .font(prop(12.0))
                                                                .color(t.fg_muted),
                                                        )
                                                        .selectable(true)
                                                        .wrap(),
                                                    );
                                                }
                                                ui.add_space(4.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    if compact_button(ui, "进入组织主页", t, true).clicked() {
                                                        want_open_org = Some(o.login.clone());
                                                    }
                                                    if compact_button(ui, "组织设置 ↗", t, false).clicked() {
                                                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
                                                            "https://github.com/organizations/{}/settings/profile",
                                                            o.login
                                                        )));
                                                    }
                                                });
                                            });
                                        });
                                        if !o.repos.is_empty() {
                                            ui.add_space(8.0);
                                            for r in &o.repos {
                                                draw_pinned_card(
                                                    ui,
                                                    r,
                                                    None,
                                                    ui.available_width(),
                                                    t,
                                                    &mut open_repo,
                                                );
                                                ui.add_space(4.0);
                                            }
                                        }
                                    });
                                ui.add_space(8.0);
                            }
                        }
                    });
            });

        if let Some(tb) = want_tab {
            self.profile_tab = tb;
            if self.profile.is_none() && !self.profile_loading {
                self.request_profile();
            }
            if self.orgs.is_empty() && !self.orgs_loading {
                self.request_orgs();
            }
            if self.stars.is_empty() && !self.stars_loading {
                self.request_stars();
            }
            if tb == ProfileTab::Gists && self.gists.is_empty() && !self.gists_loading {
                self.request_gists();
            }
        }
        if want_refresh {
            match self.profile_tab {
                ProfileTab::Overview => {
                    self.request_profile();
                    self.request_orgs();
                }
                ProfileTab::Repos => self.refresh_all(),
                ProfileTab::Stars => self.request_stars(),
                ProfileTab::Gists => self.request_gists(),
                ProfileTab::Orgs => self.request_orgs(),
            }
        }
        if let Some(full) = open_repo {
            self.open_external_repo(&full);
        }
        if let Some(org_login) = want_open_org {
            self.open_org(&org_login);
        }
        if open_edit_settings {
            self.translate_modal_open = true;
            self.settings_tab = SettingsTab::Profile;
            if self.profile.is_none() && !self.profile_loading {
                self.request_profile();
            }
        }
    }

    fn draw_org_home_view(&mut self, ui: &mut Ui, t: &Theme) {
        let Some(org_login) = self.active_org.clone() else {
            return;
        };

        let mut want_back = false;
        let mut want_refresh = false;
        let mut open_repo: Option<String> = None;

        let lang = self.ui_lang;
        Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if compact_button(ui, crate::i18n::tr(lang, "← 返回个人中心"), t, false)
                        .clicked()
                    {
                        want_back = true;
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("{} · @{org_login}", crate::i18n::tr(lang, "组织")))
                            .font(bold(13.5))
                            .color(t.fg_default),
                    );
                    if self.org_detail_loading {
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::hover());
                        icons::dots(&ui.painter_at(r), r.center(), 4.5, t.fg_muted);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if compact_button(ui, crate::i18n::tr(lang, "组织设置 ↗"), t, false)
                            .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
                                "https://github.com/organizations/{org_login}/settings/profile"
                            )));
                        }
                        if compact_button(ui, crate::i18n::tr(lang, "网页打开 ↗"), t, false)
                            .clicked()
                        {
                            let url = self
                                .org_detail
                                .as_ref()
                                .map(|o| o.html_url.clone())
                                .filter(|u| !u.is_empty())
                                .unwrap_or_else(|| format!("https://github.com/{org_login}"));
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                        }
                        if compact_button(ui, crate::i18n::tr(lang, "刷新"), t, false).clicked() {
                            want_refresh = true;
                        }
                    });
                });
            });

        let y = ui.cursor().top();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            y,
            Stroke::new(1.0, t.border_default),
        );

        if let Some(err) = &self.org_detail_err {
            Frame::new()
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.label(RichText::new(err).font(prop(12.5)).color(t.danger));
                });
        }

        let Some(org) = self.org_detail.clone() else {
            Frame::new()
                .inner_margin(Margin::symmetric(16, 16))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(if self.org_detail_loading {
                            "正在加载组织主页…"
                        } else {
                            "暂无组织详情，请点击右上角「刷新」重试。"
                        })
                        .font(prop(13.0))
                        .color(t.fg_muted),
                    );
                });
            if want_back {
                self.active_org = None;
            }
            if want_refresh {
                self.request_org_detail(&org_login);
            }
            return;
        };

        // 预先翻译组织简介、README 与各仓库描述，避免在 ScrollArea 内与 &mut self.images 产生借用冲突
        let tr_org_desc = if org.description.trim().is_empty() {
            None
        } else {
            self.lookup_or_queue_tr(&org.description)
        };
        let tr_org_readme = org
            .readme
            .as_deref()
            .and_then(|r| self.lookup_or_queue_tr(r));
        let bilingual = self.state.translate.bilingual;
        let tr_repo_descs: Vec<Option<String>> = org
            .repos
            .iter()
            .map(|r| {
                if r.description.trim().is_empty() {
                    None
                } else {
                    self.lookup_or_queue_tr(&r.description)
                }
            })
            .collect();

        // 统计仓库语言分布（按出现次数降序）
        let mut lang_counts: Vec<(String, String, usize)> = Vec::new();
        for r in &org.repos {
            if let Some((lname, lcol)) = &r.lang {
                if let Some(entry) = lang_counts.iter_mut().find(|x| x.0 == *lname) {
                    entry.2 += 1;
                } else {
                    lang_counts.push((lname.clone(), lcol.clone(), 1));
                }
            }
        }
        lang_counts.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

        ScrollArea::vertical()
            .id_salt("org_home_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        // 1. 组织头部卡片
                        Frame::new()
                            .fill(t.bg_muted)
                            .stroke(Stroke::new(1.0, t.border_default))
                            .corner_radius(8)
                            .inner_margin(Margin::symmetric(16, 14))
                            .show(ui, |ui| {
                                ui.horizontal_top(|ui| {
                                    let (r, _) = ui.allocate_exact_size(
                                        vec2(64.0, 64.0),
                                        Sense::hover(),
                                    );
                                    if !org.avatar_url.is_empty() {
                                        if let crate::img::ImgRef::Ready { tex, .. } =
                                            self.images.get_or_load(ui.ctx(), &org.avatar_url)
                                        {
                                            egui::Image::new((tex.id(), vec2(64.0, 64.0)))
                                                .corner_radius(CornerRadius::same(10))
                                                .paint_at(ui, r);
                                        } else {
                                            avatar(
                                                &ui.painter_at(r),
                                                r.center(),
                                                32.0,
                                                &org.login,
                                                t,
                                            );
                                        }
                                    } else {
                                        avatar(
                                            &ui.painter_at(r),
                                            r.center(),
                                            32.0,
                                            &org.login,
                                            t,
                                        );
                                    }
                                    ui.add_space(14.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&org.name)
                                                        .font(bold(18.0))
                                                        .color(t.fg_default),
                                                )
                                                .selectable(true),
                                            );
                                            if !org.name.eq_ignore_ascii_case(&org.login) {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(format!("@{}", org.login))
                                                            .font(prop(13.0))
                                                            .color(t.fg_muted),
                                                    )
                                                    .selectable(true),
                                                );
                                            }
                                            if org.is_verified {
                                                tag_badge(
                                                    ui,
                                                    crate::i18n::tr(lang, "已验证"),
                                                    t.success,
                                                    t.success_muted,
                                                );
                                            }
                                        });
                                        let show_desc = tr_org_desc
                                            .as_deref()
                                            .unwrap_or(org.description.as_str());
                                        if !show_desc.trim().is_empty() {
                                            ui.add_space(4.0);
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(show_desc)
                                                        .font(prop(13.0))
                                                        .color(t.fg_muted),
                                                )
                                                .selectable(true)
                                                .wrap(),
                                            );
                                        }
                                        ui.add_space(8.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing = vec2(12.0, 4.0);
                                            ui.label(
                                                RichText::new(crate::i18n::fmt_followers(
                                                    lang,
                                                    org.followers,
                                                ))
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                            );
                                            ui.label(
                                                RichText::new(crate::i18n::fmt_public_repos(
                                                    lang,
                                                    org.public_repos,
                                                ))
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                            );
                                            if !org.location.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("位置：{}", org.location))
                                                        .font(prop(12.0))
                                                        .color(t.fg_muted),
                                                );
                                            }
                                            if !org.blog.is_empty() {
                                                let url = if org.blog.starts_with("http") {
                                                    org.blog.clone()
                                                } else {
                                                    format!("https://{}", org.blog)
                                                };
                                                if link_button(ui, &org.blog, 12.0, t).clicked() {
                                                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                                                }
                                            }
                                            if !org.email.is_empty() {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&org.email)
                                                            .font(prop(12.0))
                                                            .color(t.fg_muted),
                                                    )
                                                    .selectable(true),
                                                );
                                            }
                                            if !org.twitter.is_empty() {
                                                ui.label(
                                                    RichText::new(format!("@{}", org.twitter))
                                                        .font(prop(12.0))
                                                        .color(t.fg_muted),
                                                );
                                            }
                                            if org.created_at.len() >= 10 {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "创建于 {}",
                                                        &org.created_at[..10]
                                                    ))
                                                    .font(prop(12.0))
                                                    .color(t.fg_subtle),
                                                );
                                            }
                                        });
                                    });
                                });
                            });

                        ui.add_space(12.0);
                        // 2. 子标签页：概述 / 仓库 / 成员
                        let repos_tab_lbl = format!(
                            "{} ({})",
                            crate::i18n::tr(lang, "仓库"),
                            org.repos.len()
                        );
                        let people_tab_lbl = format!(
                            "{} ({})",
                            crate::i18n::tr(lang, "成员"),
                            org.members.len()
                        );
                        ui.horizontal_wrapped(|ui| {
                            if chip_button(
                                ui,
                                crate::i18n::tr(lang, "概述"),
                                self.org_sub_tab == OrgSubTab::Overview,
                                t,
                            )
                            .clicked()
                            {
                                self.org_sub_tab = OrgSubTab::Overview;
                            }
                            if chip_button(
                                ui,
                                &repos_tab_lbl,
                                self.org_sub_tab == OrgSubTab::Repos,
                                t,
                            )
                            .clicked()
                            {
                                self.org_sub_tab = OrgSubTab::Repos;
                            }
                            if chip_button(
                                ui,
                                &people_tab_lbl,
                                self.org_sub_tab == OrgSubTab::People,
                                t,
                            )
                            .clicked()
                            {
                                self.org_sub_tab = OrgSubTab::People;
                            }
                        });
                        ui.add_space(12.0);

                        match self.org_sub_tab {
                            OrgSubTab::Overview => {
                                // 组织 profile README
                                if let Some(readme) = &org.readme {
                                    Frame::new()
                                        .fill(t.bg_muted)
                                        .stroke(Stroke::new(1.0, t.border_default))
                                        .corner_radius(6)
                                        .inner_margin(Margin::symmetric(14, 12))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(".github / profile / README.md")
                                                    .font(mono(11.5))
                                                    .color(t.fg_muted),
                                            );
                                            ui.add_space(8.0);
                                            let dot_gh = ".github";
                                            let main_br = "main";
                                            let mut md_ctx = md::MdContext {
                                                repo_base: Some((&org.login, dot_gh, main_br)),
                                                images: Some(&mut self.images),
                                                dark: t.mode == Mode::Dark,
                                                hard_breaks: false,
                                            };
                                            if let Some(tr) = &tr_org_readme {
                                                md::render_with(ui, tr, t, &mut md_ctx);
                                                if bilingual {
                                                    ui.add_space(8.0);
                                                    ui.collapsing("查看 README 原文", |ui| {
                                                        md::render_with(ui, readme, t, &mut md_ctx);
                                                    });
                                                }
                                            } else {
                                                md::render_with(ui, readme, t, &mut md_ctx);
                                            }
                                        });
                                    ui.add_space(14.0);
                                }

                                // 热门 / 最近活跃仓库（双列卡片，最多 6 个）
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("近期活跃仓库")
                                            .font(bold(14.0))
                                            .color(t.fg_default),
                                    );
                                    if org.repos.len() > 6 {
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if link_button(
                                                    ui,
                                                    &format!("查看全部 {} 个仓库 →", org.repos.len()),
                                                    12.5,
                                                    t,
                                                )
                                                .clicked()
                                                {
                                                    self.org_sub_tab = OrgSubTab::Repos;
                                                }
                                            },
                                        );
                                    }
                                });
                                ui.add_space(8.0);

                                if org.repos.is_empty() {
                                    ui.label(
                                        RichText::new("暂无公开仓库")
                                            .font(prop(12.5))
                                            .color(t.fg_muted),
                                    );
                                } else {
                                    let top_n = org.repos.len().min(6);
                                    let avail_w = ui.available_width();
                                    let cols = if avail_w >= 620.0 { 2 } else { 1 };
                                    let card_w = if cols == 2 {
                                        (avail_w - 10.0) * 0.5
                                    } else {
                                        avail_w
                                    };
                                    for chunk_start in (0..top_n).step_by(cols) {
                                        ui.horizontal_top(|ui| {
                                            for idx in chunk_start..(chunk_start + cols).min(top_n) {
                                                let r = &org.repos[idx];
                                                let desc = tr_repo_descs[idx]
                                                    .as_deref()
                                                    .unwrap_or(r.description.as_str());
                                                let pinned = PinnedRepo {
                                                    name_with_owner: r.name_with_owner.clone(),
                                                    description: desc.to_string(),
                                                    is_private: r.is_private,
                                                    stars: r.stars,
                                                    lang: r.lang.clone(),
                                                };
                                                ui.allocate_ui_with_layout(
                                                    vec2(card_w, 0.0),
                                                    Layout::top_down(Align::Min),
                                                    |ui| {
                                                        ui.set_width(card_w);
                                                        draw_pinned_card(
                                                            ui,
                                                            &pinned,
                                                            None,
                                                            card_w,
                                                            t,
                                                            &mut open_repo,
                                                        );
                                                    },
                                                );
                                                if cols == 2 && idx == chunk_start {
                                                    ui.add_space(10.0);
                                                }
                                            }
                                        });
                                        ui.add_space(8.0);
                                    }
                                }

                                // 常用语言统计
                                if !lang_counts.is_empty() {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("常用语言")
                                            .font(bold(14.0))
                                            .color(t.fg_default),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                                        for (lname, lcol, cnt) in lang_counts.iter().take(8) {
                                            let lbl = format!("{lname} ({cnt})");
                                            if chip_button(ui, &lbl, false, t).clicked() {
                                                self.org_repo_lang = lname.clone();
                                                self.org_sub_tab = OrgSubTab::Repos;
                                            }
                                            let _ = lcol;
                                        }
                                    });
                                }

                                // 成员预览
                                if !org.members.is_empty() {
                                    ui.add_space(14.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("公开成员")
                                                .font(bold(14.0))
                                                .color(t.fg_default),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if link_button(
                                                    ui,
                                                    &format!(
                                                        "查看全部 {} 位成员 →",
                                                        org.members.len()
                                                    ),
                                                    12.0,
                                                    t,
                                                )
                                                .clicked()
                                                {
                                                    self.org_sub_tab = OrgSubTab::People;
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(6.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                                        for m in org.members.iter().take(16) {
                                            let (rect, resp) = ui.allocate_exact_size(
                                                vec2(32.0, 32.0),
                                                Sense::click(),
                                            );
                                            if !m.avatar_url.is_empty() {
                                                if let crate::img::ImgRef::Ready { tex, .. } =
                                                    self.images.get_or_load(ui.ctx(), &m.avatar_url)
                                                {
                                                    egui::Image::new((tex.id(), vec2(32.0, 32.0)))
                                                        .corner_radius(CornerRadius::same(16))
                                                        .paint_at(ui, rect);
                                                } else {
                                                    avatar(
                                                        &ui.painter_at(rect),
                                                        rect.center(),
                                                        16.0,
                                                        &m.login,
                                                        t,
                                                    );
                                                }
                                            } else {
                                                avatar(
                                                    &ui.painter_at(rect),
                                                    rect.center(),
                                                    16.0,
                                                    &m.login,
                                                    t,
                                                );
                                            }
                                            if resp.hovered() {
                                                ui.painter().circle_stroke(
                                                    rect.center(),
                                                    16.0,
                                                    Stroke::new(1.5, t.accent_emphasis),
                                                );
                                            }
                                            resp.clone().on_hover_text(&m.login);
                                            if resp.clicked() {
                                                ui.ctx().open_url(egui::OpenUrl::new_tab(
                                                    &m.html_url,
                                                ));
                                            }
                                        }
                                    });
                                }
                            }
                            OrgSubTab::Repos => {
                                // 搜索 + 排序工具条
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut self.org_repo_filter)
                                            .hint_text(crate::i18n::tr(
                                                lang,
                                                "筛选仓库名 / 描述 / 主题…",
                                            ))
                                            .desired_width(240.0),
                                    );
                                    ui.add_space(8.0);
                                    for (lbl, s) in [
                                        (crate::i18n::tr(lang, "最近更新"), OrgRepoSort::Pushed),
                                        (crate::i18n::tr(lang, "星标最多"), OrgRepoSort::Stars),
                                        (crate::i18n::tr(lang, "名称"), OrgRepoSort::Name),
                                    ] {
                                        if chip_button(ui, lbl, self.org_repo_sort == s, t)
                                            .clicked()
                                        {
                                            self.org_repo_sort = s;
                                        }
                                    }
                                });
                                // 语言筛选胶囊
                                if !lang_counts.is_empty() {
                                    ui.add_space(8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        if chip_button(
                                            ui,
                                            crate::i18n::tr(lang, "全部语言"),
                                            self.org_repo_lang.is_empty(),
                                            t,
                                        )
                                        .clicked()
                                        {
                                            self.org_repo_lang.clear();
                                        }
                                        for (lname, _, cnt) in &lang_counts {
                                            let lbl = format!("{lname} ({cnt})");
                                            if chip_button(
                                                ui,
                                                &lbl,
                                                self.org_repo_lang == *lname,
                                                t,
                                            )
                                            .clicked()
                                            {
                                                self.org_repo_lang = lname.clone();
                                            }
                                        }
                                    });
                                }
                                ui.add_space(10.0);

                                let kw = self.org_repo_filter.trim().to_lowercase();
                                let mut indices: Vec<usize> = (0..org.repos.len())
                                    .filter(|&i| {
                                        let r = &org.repos[i];
                                        if !self.org_repo_lang.is_empty() {
                                            let matches_lang = r
                                                .lang
                                                .as_ref()
                                                .is_some_and(|(l, _)| *l == self.org_repo_lang);
                                            if !matches_lang {
                                                return false;
                                            }
                                        }
                                        if kw.is_empty() {
                                            return true;
                                        }
                                        let desc = tr_repo_descs[i]
                                            .as_deref()
                                            .unwrap_or(r.description.as_str());
                                        r.name.to_lowercase().contains(&kw)
                                            || r.description.to_lowercase().contains(&kw)
                                            || desc.to_lowercase().contains(&kw)
                                            || r.topics.iter().any(|tp| tp.to_lowercase().contains(&kw))
                                    })
                                    .collect();

                                match self.org_repo_sort {
                                    OrgRepoSort::Pushed => {}
                                    OrgRepoSort::Stars => {
                                        indices.sort_by(|&a, &b| {
                                            org.repos[b].stars.cmp(&org.repos[a].stars)
                                        });
                                    }
                                    OrgRepoSort::Name => {
                                        indices.sort_by(|&a, &b| {
                                            org.repos[a]
                                                .name
                                                .to_lowercase()
                                                .cmp(&org.repos[b].name.to_lowercase())
                                        });
                                    }
                                }

                                if indices.is_empty() {
                                    ui.label(
                                        RichText::new("没有匹配的仓库")
                                            .font(prop(12.5))
                                            .color(t.fg_muted),
                                    );
                                } else {
                                    for i in indices {
                                        let r = &org.repos[i];
                                        let desc = tr_repo_descs[i]
                                            .as_deref()
                                            .unwrap_or(r.description.as_str());
                                        Frame::new()
                                            .fill(t.bg_muted)
                                            .stroke(Stroke::new(1.0, t.border_default))
                                            .corner_radius(6)
                                            .inner_margin(Margin::symmetric(12, 10))
                                            .show(ui, |ui| {
                                                ui.horizontal_wrapped(|ui| {
                                                    if link_button(ui, &r.name, 14.0, t).clicked() {
                                                        open_repo = Some(r.name_with_owner.clone());
                                                    }
                                                    tag_badge(
                                                        ui,
                                                        if r.is_private { "私有" } else { "公开" },
                                                        t.fg_muted,
                                                        t.bg_neutral_muted,
                                                    );
                                                    if r.is_archived {
                                                        tag_badge(
                                                            ui,
                                                            "已归档",
                                                            t.attention,
                                                            t.attention_muted,
                                                        );
                                                    }
                                                    if r.is_fork {
                                                        tag_badge(
                                                            ui,
                                                            "Fork",
                                                            t.fg_muted,
                                                            t.bg_neutral_muted,
                                                        );
                                                    }
                                                });
                                                if !desc.trim().is_empty() {
                                                    ui.add_space(3.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(desc)
                                                                .font(prop(12.5))
                                                                .color(t.fg_muted),
                                                        )
                                                        .selectable(true)
                                                        .wrap(),
                                                    );
                                                }
                                                if !r.topics.is_empty() {
                                                    ui.add_space(5.0);
                                                    ui.horizontal_wrapped(|ui| {
                                                        for tp in r.topics.iter().take(6) {
                                                            tag_badge(
                                                                ui,
                                                                tp,
                                                                t.accent_fg,
                                                                t.accent_muted,
                                                            );
                                                        }
                                                    });
                                                }
                                                ui.add_space(6.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing =
                                                        vec2(12.0, 4.0);
                                                    if let Some((lname, lcol)) = &r.lang {
                                                        let (dr, _) = ui.allocate_exact_size(
                                                            vec2(10.0, 14.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().circle_filled(
                                                            dr.center(),
                                                            4.5,
                                                            crate::theme::hex(lcol),
                                                        );
                                                        ui.label(
                                                            RichText::new(lname)
                                                                .font(prop(11.5))
                                                                .color(t.fg_muted),
                                                        );
                                                    }
                                                    ui.label(
                                                        RichText::new(format!("★ {}", r.stars))
                                                            .font(prop(11.5))
                                                            .color(t.fg_muted),
                                                    );
                                                    if r.forks > 0 {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Fork {}",
                                                                r.forks
                                                            ))
                                                            .font(prop(11.5))
                                                            .color(t.fg_muted),
                                                        );
                                                    }
                                                    if r.open_issues > 0 {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "Issue {}",
                                                                r.open_issues
                                                            ))
                                                            .font(prop(11.5))
                                                            .color(t.fg_muted),
                                                        );
                                                    }
                                                    if !r.license.is_empty() {
                                                        ui.label(
                                                            RichText::new(&r.license)
                                                                .font(prop(11.5))
                                                                .color(t.fg_muted),
                                                        );
                                                    }
                                                    if !r.updated_at.is_empty() {
                                                        ui.label(
                                                            RichText::new(crate::model::rel_time_l(
                                                                &r.updated_at,
                                                                lang,
                                                            ))
                                                            .font(prop(11.5))
                                                            .color(t.fg_subtle),
                                                        );
                                                    }
                                                });
                                            });
                                        ui.add_space(8.0);
                                    }
                                }
                            }
                            OrgSubTab::People => {
                                if org.members.is_empty() {
                                    ui.label(
                                        RichText::new("暂无公开成员（私密成员需 token 具备 read:org 权限）")
                                            .font(prop(12.5))
                                            .color(t.fg_muted),
                                    );
                                } else {
                                    for m in &org.members {
                                        Frame::new()
                                            .fill(t.bg_muted)
                                            .stroke(Stroke::new(1.0, t.border_default))
                                            .corner_radius(6)
                                            .inner_margin(Margin::symmetric(12, 8))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let (r, _) = ui.allocate_exact_size(
                                                        vec2(32.0, 32.0),
                                                        Sense::hover(),
                                                    );
                                                    if !m.avatar_url.is_empty() {
                                                        if let crate::img::ImgRef::Ready {
                                                            tex,
                                                            ..
                                                        } = self
                                                            .images
                                                            .get_or_load(ui.ctx(), &m.avatar_url)
                                                        {
                                                            egui::Image::new((
                                                                tex.id(),
                                                                vec2(32.0, 32.0),
                                                            ))
                                                            .corner_radius(CornerRadius::same(16))
                                                            .paint_at(ui, r);
                                                        } else {
                                                            avatar(
                                                                &ui.painter_at(r),
                                                                r.center(),
                                                                16.0,
                                                                &m.login,
                                                                t,
                                                            );
                                                        }
                                                    } else {
                                                        avatar(
                                                            &ui.painter_at(r),
                                                            r.center(),
                                                            16.0,
                                                            &m.login,
                                                            t,
                                                        );
                                                    }
                                                    ui.add_space(10.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!("@{}", m.login))
                                                                .font(bold(13.0))
                                                                .color(t.fg_default),
                                                        )
                                                        .selectable(true),
                                                    );
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            if compact_button(
                                                                ui,
                                                                "网页查看 ↗",
                                                                t,
                                                                false,
                                                            )
                                                            .clicked()
                                                            {
                                                                ui.ctx().open_url(
                                                                    egui::OpenUrl::new_tab(
                                                                        &m.html_url,
                                                                    ),
                                                                );
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(6.0);
                                    }
                                }
                            }
                        }
                    });
            });

        if want_back {
            self.active_org = None;
        }
        if want_refresh {
            self.request_org_detail(&org_login);
        }
        if let Some(full) = open_repo {
            self.open_external_repo(&full);
        }
    }

    fn notifications_panel(&mut self, ui: &mut Ui, t: &Theme) {
        let mut want_toggle_all = false;
        let mut want_refresh = false;
        let mut open_target: Option<(String, Option<u64>)> = None;
        let mut mark_id: Option<String> = None;

        {
            Frame::new()
                .inner_margin(Margin::symmetric(18, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("通知收件箱")
                                .font(bold(16.0))
                                .color(t.fg_default),
                        );
                        ui.add_space(10.0);
                        if chip_button(ui, "仅未读", !self.notif_show_all, t).clicked()
                            && self.notif_show_all
                        {
                            want_toggle_all = true;
                        }
                        if chip_button(ui, "全部", self.notif_show_all, t).clicked()
                            && !self.notif_show_all
                        {
                            want_toggle_all = true;
                        }
                        if primer_button(ui, "刷新", t, false).clicked() {
                            want_refresh = true;
                        }
                        if self.notif_loading {
                            ui.add_space(6.0);
                            let (r, _) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::hover());
                            icons::dots(&ui.painter_at(r), r.center(), 5.0, t.fg_muted);
                        }
                    });
                });

            let y = ui.cursor().top();
            let xr = ui.available_rect_before_wrap().x_range();
            ui.painter()
                .hline(xr, y, Stroke::new(1.0, t.border_default));

            if let Some(err) = &self.notif_error {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(err).font(prop(13.0)).color(t.danger));
                });
                return;
            }

            if self.notifications.is_empty() && !self.notif_loading {
                empty_state(ui, t, "没有通知", "切换「全部」或按右上角刷新看看");
                return;
            }

            ScrollArea::vertical()
                .id_salt("notif_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for n in &self.notifications {
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 58.0),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, 0.0, t.btn_bg_hover);
                        }
                        let p = ui.painter_at(rect);
                        p.hline(
                            rect.x_range(),
                            rect.bottom(),
                            Stroke::new(1.0, t.border_muted),
                        );

                        if n.unread {
                            p.circle_filled(pos2(rect.left() + 18.0, rect.top() + 20.0), 4.0, t.accent_fg);
                        }
                        p.text(
                            pos2(rect.left() + 32.0, rect.top() + 18.0),
                            Align2::LEFT_CENTER,
                            &n.title,
                            bold(13.5),
                            t.fg_default,
                        );
                        let num_s = n.number.map(|x| format!("#{x}")).unwrap_or_default();
                        let sub = format!(
                            "{} {} · {} · {} · {}",
                            n.repo,
                            num_s,
                            n.subject_type,
                            n.reason,
                            rel_time(&n.updated_at)
                        );
                        p.text(
                            pos2(rect.left() + 32.0, rect.top() + 39.0),
                            Align2::LEFT_CENTER,
                            &sub,
                            prop(12.0),
                            t.fg_muted,
                        );

                        if n.unread {
                            let btn_rect = egui::Rect::from_center_size(
                                pos2(rect.right() - 46.0, rect.center().y),
                                vec2(64.0, 24.0),
                            );
                            let btn_resp = ui.interact(
                                btn_rect,
                                ui.scope_id().with(&n.id),
                                Sense::click(),
                            );
                            let bg = if btn_resp.hovered() {
                                t.btn_bg_hover
                            } else {
                                t.btn_bg
                            };
                            p.rect_filled(btn_rect, CornerRadius::same(6), bg);
                            p.rect_stroke(
                                btn_rect,
                                CornerRadius::same(6),
                                Stroke::new(1.0, t.btn_border),
                                StrokeKind::Inside,
                            );
                            p.text(
                                btn_rect.center(),
                                Align2::CENTER_CENTER,
                                "标已读",
                                prop(11.5),
                                t.btn_fg,
                            );
                            if btn_resp.clicked() {
                                mark_id = Some(n.id.clone());
                            } else if resp.clicked() {
                                open_target = Some((n.repo.clone(), n.number));
                            }
                        } else if resp.clicked() {
                            open_target = Some((n.repo.clone(), n.number));
                        }
                    }
                });
        }

        if want_toggle_all {
            self.notif_show_all = !self.notif_show_all;
            self.request_notifications();
        } else if want_refresh {
            self.request_notifications();
        }
        if let Some(id) = mark_id {
            self.request_mark_read(id);
        }
        if let Some((repo, num)) = open_target {
            if let Some(n) = num {
                self.open_repo_and_item(&repo, n);
            } else {
                self.open_external_repo(&repo);
            }
        }
    }

    fn search_panel(&mut self, ui: &mut Ui, t: &Theme) {
        let mut want_search = false;
        let mut open_target: Option<(String, u64)> = None;

        {
            Frame::new()
                .inner_margin(Margin::symmetric(18, 12))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            TextEdit::singleline(&mut self.search_query)
                                .hint_text("跨仓搜索：如 is:open author:@me 或 repo:rust-lang/rust ice")
                                .desired_width((ui.available_width() - 120.0).max(200.0)),
                        );
                        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            want_search = true;
                        }
                        if primer_button(ui, "搜索", t, true).clicked() {
                            want_search = true;
                        }
                        if self.search_loading {
                            ui.add_space(4.0);
                            let (r, _) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::hover());
                            icons::dots(&ui.painter_at(r), r.center(), 5.0, t.fg_muted);
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        for (label, q) in [
                            ("我参与的", "is:open involves:@me"),
                            ("待我 Review", "is:pr is:open review-requested:@me"),
                            ("我创建的", "is:open author:@me"),
                        ] {
                            if chip_button(ui, label, false, t).clicked() {
                                self.search_query = q.to_string();
                                want_search = true;
                            }
                        }
                        if self.search_total > 0 {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(format!("共 {} 条匹配", self.search_total))
                                    .font(prop(12.0))
                                    .color(t.fg_muted),
                            );
                        }
                    });
                });

            let y = ui.cursor().top();
            let xr = ui.available_rect_before_wrap().x_range();
            ui.painter()
                .hline(xr, y, Stroke::new(1.0, t.border_default));

            if let Some(err) = &self.search_error {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(err).font(prop(13.0)).color(t.danger));
                });
                return;
            }

            if self.search_hits.is_empty() && !self.search_loading {
                empty_state(ui, t, "输入 GitHub 搜索语法回车", "支持跨仓库查找 issue 与 PR，点击结果直接跳转");
                return;
            }

            ScrollArea::vertical()
                .id_salt("search_scroll")
                .auto_shrink([false, false])
                .show_rows(ui, ITEM_ROW_H, self.search_hits.len(), |ui, range| {
                    for i in range {
                        let hit = &self.search_hits[i];
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), ITEM_ROW_H),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, 0.0, t.btn_bg_hover);
                        }
                        let p = ui.painter_at(rect);
                        p.hline(
                            rect.x_range(),
                            rect.bottom(),
                            Stroke::new(1.0, t.border_muted),
                        );
                        draw_state_icon(
                            &p,
                            pos2(rect.left() + 22.0, rect.top() + 20.0),
                            7.0,
                            hit.kind,
                            hit.state,
                            t,
                        );
                        p.text(
                            pos2(rect.left() + 38.0, rect.top() + 18.0),
                            Align2::LEFT_CENTER,
                            &hit.title,
                            bold(13.5),
                            t.fg_default,
                        );
                        let sub = format!(
                            "{}#{} · {} · {} 更新 · {} 评论",
                            hit.repo,
                            hit.number,
                            hit.author,
                            rel_time(&hit.updated_at),
                            hit.comment_count
                        );
                        p.text(
                            pos2(rect.left() + 38.0, rect.top() + 39.0),
                            Align2::LEFT_CENTER,
                            &sub,
                            prop(12.0),
                            t.fg_muted,
                        );
                        if resp.clicked() {
                            open_target = Some((hit.repo.clone(), hit.number));
                        }
                    }
                });
        }

        if want_search {
            self.request_search();
        }
        if let Some((repo, num)) = open_target {
            self.open_repo_and_item(&repo, num);
        }
    }

    fn detail_panel(&mut self, ui: &mut Ui, t: &Theme) {
        match self.detail_view {
            DetailView::File => {
                self.detail_file_view(ui, t);
            }
            DetailView::Releases => {
                self.detail_releases_view(ui, t);
            }
            DetailView::Item => {
                if self.selected_item.is_none() {
                    empty_state(
                        ui,
                        t,
                        "未选中条目",
                        "在列表中点击文件、Release、Issue 或 PR 查看详情",
                    );
                    return;
                }
                self.detail_panel_body(ui, t);
            }
        }
    }

    fn detail_file_view(&mut self, ui: &mut Ui, t: &Theme) {
        let Some((fpath, text_opt, is_bin, sz)) = self.code_file.clone() else {
            empty_state(ui, t, "未选中文件", "在列表里点击一个文件查看源码");
            return;
        };
        let repo_info = self
            .selected_repo
            .and_then(|i| self.repos.get(i))
            .map(|r| (r.owner.clone(), r.name.clone(), r.name_with_owner.clone()));
        let branch = if self.active_branch.is_empty() {
            self.repo_home
                .as_ref()
                .map(|h| h.default_branch.clone())
                .unwrap_or_else(|| "main".to_string())
        } else {
            self.active_branch.clone()
        };

        let mut want_close_file = false;
        let is_md = fpath.to_ascii_lowercase().ends_with(".md");

        Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if icon_button(ui, icons::close, false, false, "关闭文件预览", t).clicked() {
                        want_close_file = true;
                    }
                    ui.add_space(4.0);
                    let header = match &repo_info {
                        Some((_, _, full)) => format!("{full} · {branch} / {fpath}"),
                        None => format!("{branch} / {fpath}"),
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(header).font(mono(12.5)).color(t.fg_default),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let sz_s = if sz >= 1024 {
                            format!("{:.1} KB", sz as f32 / 1024.0)
                        } else {
                            format!("{sz} B")
                        };
                        ui.label(RichText::new(sz_s).font(mono(11.5)).color(t.fg_subtle));
                        if let (Some(txt), false) = (&text_opt, is_bin) {
                            if compact_button(ui, "复制源码", t, false).clicked() {
                                ui.ctx().copy_text(txt.clone());
                                self.status = "已复制源码到剪贴板".to_string();
                            }
                            if is_md {
                                if chip_button(ui, "渲染预览", self.file_preview_md, t).clicked() {
                                    self.file_preview_md = !self.file_preview_md;
                                }
                            }
                        }
                    });
                });
            });

        let y = ui.cursor().top();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            y,
            Stroke::new(1.0, t.border_default),
        );

        ScrollArea::vertical()
            .id_salt("detail_file_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        if is_bin {
                            ui.label(
                                RichText::new(format!(
                                    "二进制文件（{sz} 字节），暂不支持文本预览"
                                ))
                                .font(prop(13.0))
                                .color(t.fg_muted),
                            );
                        } else if let Some(txt) = &text_opt {
                            if is_md && self.file_preview_md {
                                let mut md_ctx = md::MdContext {
                                    repo_base: repo_info
                                        .as_ref()
                                        .map(|(o, n, _)| (o.as_str(), n.as_str(), branch.as_str())),
                                    images: Some(&mut self.images),
                                    dark: t.mode == Mode::Dark,
                                    hard_breaks: false,
                                };
                                md::render_with(ui, txt, t, &mut md_ctx);
                            } else {
                                let ext = fpath.rsplit('.').next().unwrap_or("");
                                md::code_block(ui, txt, ext, t);
                            }
                        } else {
                            ui.label(
                                RichText::new("文件过大或无文本内容")
                                    .font(prop(13.0))
                                    .color(t.fg_muted),
                            );
                        }
                    });
            });

        if want_close_file {
            self.selected_file_path = None;
            self.code_file = None;
            self.detail_view = DetailView::Item;
        }
    }

    fn detail_releases_view(&mut self, ui: &mut Ui, t: &Theme) {
        let repo_info = self
            .selected_repo
            .and_then(|i| self.repos.get(i))
            .map(|r| (r.owner.clone(), r.name.clone(), r.name_with_owner.clone()));
        let branch = if self.active_branch.is_empty() {
            self.repo_home
                .as_ref()
                .map(|h| h.default_branch.clone())
                .unwrap_or_else(|| "main".to_string())
        } else {
            self.active_branch.clone()
        };

        let mut want_close = false;
        let mut want_refresh = false;
        let mut want_clear_dl = false;
        let mut cancel_dl_id: Option<u64> = None;
        let mut toggle_expand_tag: Option<String> = None;
        let mut toggle_card_tag: Option<String> = None;
        let mut toggle_asset_group: Option<(String, crate::download::Platform)> = None;
        let mut pick_asset: Option<(String, String, u64, crate::download::Platform)> = None;

        Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if icon_button(ui, icons::close, false, false, "关闭 Releases", t).clicked() {
                        want_close = true;
                    }
                    ui.add_space(4.0);
                    let title = match &repo_info {
                        Some((_, _, full)) => format!("{full} · Releases"),
                        None => "Releases".to_string(),
                    };
                    ui.label(RichText::new(title).font(bold(14.0)).color(t.fg_default));
                    if self.releases_loading {
                        ui.add_space(6.0);
                        let (r, _) = ui.allocate_exact_size(vec2(20.0, 16.0), Sense::hover());
                        icons::dots(&ui.painter_at(r), r.center(), 4.5, t.fg_muted);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if compact_button(ui, "刷新", t, false).clicked() {
                            want_refresh = true;
                        }
                    });
                });
            });

        let y = ui.cursor().top();
        ui.painter().hline(
            ui.available_rect_before_wrap().x_range(),
            y,
            Stroke::new(1.0, t.border_default),
        );

        let releases = self.releases.clone();
        let err = self.releases_error.clone();
        let loading = self.releases_loading;
        let has_dl_tasks = !self.downloads.tasks.is_empty();

        ScrollArea::vertical()
            .id_salt("detail_releases_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                Frame::new()
                    .inner_margin(Margin::symmetric(16, 12))
                    .show(ui, |ui| {
                        if has_dl_tasks {
                            Frame::new()
                                .fill(t.bg_default)
                                .stroke(Stroke::new(1.0, t.border_default))
                                .corner_radius(8)
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("下载队列")
                                                .font(bold(13.0))
                                                .color(t.fg_default),
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if compact_button(ui, "清除已完成", t, false).clicked()
                                            {
                                                want_clear_dl = true;
                                            }
                                        });
                                    });
                                    ui.add_space(6.0);
                                    for task in &self.downloads.tasks {
                                        let (dl, tot, thr, st, speed_mb) = task.snapshot();
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(&task.name)
                                                    .font(bold(12.0))
                                                    .color(t.fg_default),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    match &st {
                                                        crate::download::DownloadStatus::Starting
                                                        | crate::download::DownloadStatus::Running => {
                                                            if compact_button(ui, "取消", t, false)
                                                                .clicked()
                                                            {
                                                                cancel_dl_id = Some(task.id);
                                                            }
                                                            ui.label(
                                                                RichText::new(format!(
                                                                    "{speed_mb:.1} MB/s · {thr} 线程"
                                                                ))
                                                                .font(mono(11.0))
                                                                .color(t.fg_muted),
                                                            );
                                                        }
                                                        crate::download::DownloadStatus::Done(msg) => {
                                                            if compact_button(
                                                                ui,
                                                                "打开文件夹",
                                                                t,
                                                                false,
                                                            )
                                                            .clicked()
                                                            {
                                                                crate::download::open_folder_select(
                                                                    &task.dest_path,
                                                                );
                                                            }
                                                            ui.label(
                                                                RichText::new(msg)
                                                                    .font(prop(11.5))
                                                                    .color(t.open),
                                                            );
                                                        }
                                                        crate::download::DownloadStatus::Cancelled => {
                                                            ui.label(
                                                                RichText::new("已取消")
                                                                    .font(prop(11.5))
                                                                    .color(t.fg_subtle),
                                                            );
                                                        }
                                                        crate::download::DownloadStatus::Error(e) => {
                                                            ui.label(
                                                                RichText::new(e)
                                                                    .font(prop(11.5))
                                                                    .color(t.danger),
                                                            );
                                                        }
                                                    }
                                                },
                                            );
                                        });
                                        if tot > 0 {
                                            let frac = (dl as f32 / tot as f32).clamp(0.0, 1.0);
                                            let (bar_r, _) = ui.allocate_exact_size(
                                                vec2(ui.available_width(), 6.0),
                                                Sense::hover(),
                                            );
                                            let bp = ui.painter_at(bar_r);
                                            bp.rect_filled(
                                                bar_r,
                                                CornerRadius::same(3),
                                                t.bg_inset,
                                            );
                                            let fill_r = Rect::from_min_size(
                                                bar_r.min,
                                                vec2(bar_r.width() * frac, 6.0),
                                            );
                                            bp.rect_filled(
                                                fill_r,
                                                CornerRadius::same(3),
                                                t.accent_emphasis,
                                            );
                                        }
                                        ui.add_space(4.0);
                                    }
                                });
                            ui.add_space(10.0);
                        }

                        if let Some(e) = &err {
                            ui.label(RichText::new(e).font(prop(13.0)).color(t.danger));
                            return;
                        }
                        if releases.is_empty() {
                            let msg = if loading {
                                "正在拉取 Releases…"
                            } else {
                                "（暂无发布版本）"
                            };
                            ui.label(RichText::new(msg).font(prop(13.0)).color(t.fg_muted));
                            return;
                        }
                        for (rel_idx, rel) in releases.iter().enumerate() {
                            let card_open =
                                (rel_idx == 0) ^ self.toggled_releases.contains(&rel.tag);
                            Frame::new()
                                .fill(t.bg_muted)
                                .stroke(Stroke::new(1.0, t.border_default))
                                .corner_radius(8)
                                .inner_margin(Margin::symmetric(14, 12))
                                .show(ui, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&rel.name)
                                                    .font(bold(15.0))
                                                    .color(t.fg_default),
                                            )
                                            .selectable(true),
                                        );
                                        ui.label(
                                            RichText::new(format!("  {}", rel.tag))
                                                .font(mono(12.0))
                                                .color(t.open),
                                        );
                                        if rel.is_prerelease {
                                            ui.label(
                                                RichText::new("  [预发布]")
                                                    .font(prop(11.5))
                                                    .color(t.attention),
                                            );
                                        }
                                        if !rel.assets.is_empty() {
                                            ui.label(
                                                RichText::new(format!(
                                                    "  ·  {} 个附件",
                                                    rel.assets.len()
                                                ))
                                                .font(prop(11.5))
                                                .color(t.fg_muted),
                                            );
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let card_btn = if card_open { "收起" } else { "展开" };
                                            if compact_button(ui, card_btn, t, false).clicked() {
                                                toggle_card_tag = Some(rel.tag.clone());
                                            }
                                            if !rel.html_url.is_empty()
                                                && compact_button(ui, "网页查看", t, false).clicked()
                                            {
                                                ui.ctx().open_url(egui::OpenUrl::new_tab(
                                                    rel.html_url.clone(),
                                                ));
                                            }
                                            if !rel.published_at.is_empty() {
                                                ui.label(
                                                    RichText::new(rel_time(&rel.published_at))
                                                        .font(prop(11.5))
                                                        .color(t.fg_subtle),
                                                );
                                            }
                                        });
                                    });
                                    if !card_open {
                                        return;
                                    }
                                    if !rel.body.trim().is_empty() {
                                        ui.add_space(8.0);
                                        let mut md_ctx = md::MdContext {
                                            repo_base: repo_info
                                                .as_ref()
                                                .map(|(o, n, _)| (o.as_str(), n.as_str(), branch.as_str())),
                                            images: Some(&mut self.images),
                                            dark: t.mode == Mode::Dark,
                                            hard_breaks: false,
                                        };
                                        let line_cnt = rel.body.lines().count();
                                        let is_long = line_cnt > 12;
                                        let expanded = self.expanded_releases.contains(&rel.tag);
                                        if is_long && !expanded {
                                            let preview: String =
                                                rel.body.lines().take(8).collect::<Vec<_>>().join("\n");
                                            md::render_with(ui, &preview, t, &mut md_ctx);
                                            ui.add_space(4.0);
                                            if compact_button(
                                                ui,
                                                &format!("展开全部发布说明（共 {line_cnt} 行）"),
                                                t,
                                                false,
                                            )
                                            .clicked()
                                            {
                                                toggle_expand_tag = Some(rel.tag.clone());
                                            }
                                        } else {
                                            md::render_with(ui, &rel.body, t, &mut md_ctx);
                                            if is_long {
                                                ui.add_space(4.0);
                                                if compact_button(ui, "收起发布说明", t, false)
                                                    .clicked()
                                                {
                                                    toggle_expand_tag = Some(rel.tag.clone());
                                                }
                                            }
                                        }
                                    }
                                    if !rel.assets.is_empty() {
                                        ui.add_space(10.0);
                                        ui.label(
                                            RichText::new(format!("附件 ({})", rel.assets.len()))
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(6.0);
                                        let small_release = rel.assets.len() <= 4;
                                        for plat in crate::download::Platform::ALL_ORDERED {
                                            let group: Vec<&ReleaseAsset> = rel
                                                .assets
                                                .iter()
                                                .filter(|a| {
                                                    crate::download::classify_asset(&a.name) == plat
                                                })
                                                .collect();
                                            if group.is_empty() {
                                                continue;
                                            }
                                            let default_open = small_release
                                                || plat == crate::download::Platform::current();
                                            let group_open = default_open
                                                ^ self
                                                    .toggled_asset_groups
                                                    .contains(&(rel.tag.clone(), plat));
                                            let hdr_lbl = format!(
                                                "{} ({}) · {}",
                                                plat.label_l(self.ui_lang),
                                                group.len(),
                                                if group_open { "收起" } else { "展开" }
                                            );
                                            if chip_button(ui, &hdr_lbl, group_open, t).clicked() {
                                                toggle_asset_group = Some((rel.tag.clone(), plat));
                                            }
                                            if group_open {
                                                ui.add_space(4.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    for a in group {
                                                        let sz_s = format_bytes(a.size);
                                                        let lbl = format!("{} ({sz_s})", a.name);
                                                        if compact_button(ui, &lbl, t, false)
                                                            .on_hover_text(format!(
                                                                "点击选择下载目录\n{}",
                                                                a.download_url
                                                            ))
                                                            .clicked()
                                                        {
                                                            pick_asset = Some((
                                                                a.name.clone(),
                                                                a.download_url.clone(),
                                                                a.size,
                                                                plat,
                                                            ));
                                                        }
                                                    }
                                                });
                                            }
                                            ui.add_space(6.0);
                                        }
                                    }
                                });
                            ui.add_space(10.0);
                        }
                    });
            });

        if want_close {
            self.detail_view = DetailView::Item;
        }
        if want_refresh {
            self.request_releases();
        }
        if want_clear_dl {
            self.downloads.clear_finished();
        }
        if let Some(id) = cancel_dl_id {
            if let Some(task) = self.downloads.tasks.iter().find(|x| x.id == id) {
                task.cancelled
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        if let Some(tag) = toggle_expand_tag {
            if !self.expanded_releases.remove(&tag) {
                self.expanded_releases.insert(tag);
            }
        }
        if let Some(tag) = toggle_card_tag {
            if !self.toggled_releases.remove(&tag) {
                self.toggled_releases.insert(tag);
            }
        }
        if let Some(key) = toggle_asset_group {
            if !self.toggled_asset_groups.remove(&key) {
                self.toggled_asset_groups.insert(key);
            }
        }
        if let Some((name, url, size, plat)) = pick_asset {
            self.download_pending = Some((name, url, size, plat));
            self.download_dir_draft = self.state.download.default_dir.clone();
            self.download_modal_open = true;
        }
    }

    fn detail_panel_body(&mut self, ui: &mut Ui, t: &Theme) {
        let mut want_close = false;
        let mut want_tab: Option<DetailTab> = None;
        let mut want_wide: Option<bool> = None;
        let mut want_set_state: Option<(u64, bool)> = None;
        let mut want_send_comment: Option<u64> = None;
        let mut want_open_labels: Option<Vec<String>> = None;
        let mut want_save_labels: Option<u64> = None;
        let mut want_retry_detail: Option<u64> = None;

        // 预先提取或入队详情译文，避免下面借用 self.detail 时发生冲突
        let tr_title = if self.state.translate.enabled && self.state.translate.item_title {
            self.detail
                .as_ref()
                .map(|d| d.title.clone())
                .and_then(|txt| self.lookup_or_queue_tr(&txt))
        } else {
            None
        };
        let (tr_body, tr_comments): (Option<String>, Vec<Option<String>>) =
            if self.state.translate.enabled && self.state.translate.item_body {
                if let Some(d) = self.detail.clone() {
                    let b = self.lookup_or_queue_tr(&d.body);
                    let cs = d
                        .comments
                        .iter()
                        .map(|c| self.lookup_or_queue_tr(&c.body))
                        .collect();
                    (b, cs)
                } else {
                    (None, Vec::new())
                }
            } else {
                (None, Vec::new())
            };
        let bilingual = self.state.translate.bilingual;

        Frame::new()
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if icon_button(ui, icons::close, false, false, "关闭详情 (Esc)", t).clicked() {
                        want_close = true;
                    }
                    if let Some(d) = &self.detail {
                        if d.kind == ItemKind::PullRequest {
                            if compact_button(
                                ui,
                                "对话",
                                t,
                                self.detail_tab == DetailTab::Conversation,
                            )
                            .clicked()
                            {
                                want_tab = Some(DetailTab::Conversation);
                            }
                            let files_label = if d.changed_files > 0 {
                                format!("文件 ({})", d.changed_files)
                            } else {
                                "文件".to_string()
                            };
                            if compact_button(
                                ui,
                                &files_label,
                                t,
                                self.detail_tab == DetailTab::Files,
                            )
                            .clicked()
                            {
                                want_tab = Some(DetailTab::Files);
                            }
                        }
                        let wide_tip = if self.detail_wide {
                            "还原详情栏宽度"
                        } else {
                            "宽屏模式"
                        };
                        if icon_button(ui, icons::expand, self.detail_wide, false, wide_tip, t)
                            .clicked()
                        {
                            want_wide = Some(!self.detail_wide);
                        }

                        if d.state != State::Merged {
                            let target_open = d.state == State::Closed;
                            if self.state_submitting {
                                let _ = compact_button(ui, "处理中…", t, false);
                            } else if self.state_confirm {
                                let confirm_txt = if target_open {
                                    "确认重开"
                                } else {
                                    "确认关闭"
                                };
                                if compact_button(ui, confirm_txt, t, true).clicked() {
                                    want_set_state = Some((d.number, target_open));
                                }
                                if compact_button(ui, "取消", t, false).clicked() {
                                    self.state_confirm = false;
                                }
                            } else {
                                let action_txt = match (d.kind, target_open) {
                                    (_, true) => "重新打开",
                                    (ItemKind::Issue, false) => "关闭 Issue",
                                    (ItemKind::PullRequest, false) => "关闭 PR",
                                };
                                if compact_button(ui, action_txt, t, false).clicked() {
                                    self.state_confirm = true;
                                }
                            }
                        }
                    }
                    if let Some(url) = self.current_item_url() {
                        if icon_button(
                            ui,
                            icons::external_link,
                            false,
                            false,
                            "在浏览器中打开 (o)",
                            t,
                        )
                        .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                        }
                        if icon_button(ui, icons::copy, false, false, "复制链接 (c)", t).clicked() {
                            ui.ctx().copy_text(url);
                            self.status = "已复制链接到剪贴板".to_string();
                        }
                    }
                    if self.detail_loading || self.pr_files_loading {
                        let (r, _) = ui.allocate_exact_size(vec2(24.0, 20.0), Sense::hover());
                        icons::dots(&ui.painter_at(r), r.center(), 5.0, t.fg_muted);
                    }
                });
            });

        let y = ui.cursor().top();
        let xr = ui.available_rect_before_wrap().x_range();
        ui.painter()
            .hline(xr, y, Stroke::new(1.0, t.border_muted));

        if self.detail_tab == DetailTab::Files {
            if let Some(err) = &self.pr_files_error {
                Frame::new()
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        ui.label(RichText::new(err).font(prop(13.0)).color(t.danger));
                    });
            } else if self.diff.files.is_empty() && self.pr_files_loading {
                Frame::new()
                    .inner_margin(Margin::symmetric(18, 14))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("正在拉取 PR 文件变更…")
                                .font(prop(13.0))
                                .color(t.fg_muted),
                        );
                    });
            } else {
                crate::diff::draw(ui, &mut self.diff, t);
            }
        } else {
            let composer_h = if self.comment_collapsed { 44.0 } else { 166.0 };
            let scroll_max_h = (ui.available_height() - composer_h).max(120.0);
            ScrollArea::vertical()
                .id_salt("detail_scroll")
                .max_height(scroll_max_h)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin::symmetric(18, 14))
                        .show(ui, |ui| {
                            if let Some(err) = &self.detail_error {
                                if self.detail.is_none() {
                                    ui.label(RichText::new(err).font(prop(13.0)).color(t.danger));
                                    ui.add_space(8.0);
                                    if let Some(n) = self.selected_item {
                                        if primer_button(ui, "重试", t, false).clicked() {
                                            want_retry_detail = Some(n);
                                        }
                                    }
                                    return;
                                }
                                let n_opt = self.detail.as_ref().map(|d| d.number);
                                Frame::new()
                                    .fill(t.bg_muted)
                                    .stroke(Stroke::new(1.0, t.danger))
                                    .corner_radius(6)
                                    .inner_margin(Margin::symmetric(10, 6))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "当前显示本地缓存 · 刷新失败：{err}"
                                                ))
                                                .font(prop(12.0))
                                                .color(t.danger),
                                            );
                                            if let Some(n) = n_opt {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if primer_button(ui, "重试", t, false)
                                                            .clicked()
                                                        {
                                                            want_retry_detail = Some(n);
                                                        }
                                                    },
                                                );
                                            }
                                        });
                                    });
                                ui.add_space(8.0);
                            }

                            let Some(d) = &self.detail else {
                                ui.label(
                                    RichText::new("加载中…")
                                        .font(prop(13.0))
                                        .color(t.fg_muted),
                                );
                                return;
                            };

                            // 标题
                            let shown_title = tr_title.as_deref().unwrap_or(&d.title);
                            ui.horizontal(|ui| {
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(18.0, 22.0), Sense::hover());
                                draw_state_icon(
                                    &ui.painter_at(r),
                                    r.center(),
                                    8.0,
                                    d.kind,
                                    d.state,
                                    t,
                                );
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(shown_title)
                                            .font(bold(16.0))
                                            .color(t.fg_default),
                                    )
                                    .selectable(true)
                                    .wrap(),
                                );
                            });
                            if tr_title.is_some() && bilingual {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&d.title)
                                            .font(prop(12.0))
                                            .color(t.fg_subtle),
                                    )
                                    .selectable(true)
                                    .wrap(),
                                );
                            }
                            ui.add_space(4.0);

                            let meta = format!(
                                "#{} · {} · {} 在 {} 打开",
                                d.number,
                                state_text(d.state, d.kind),
                                d.author,
                                abs_time(&d.created_at)
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(meta).font(prop(12.5)).color(t.fg_muted),
                                )
                                .selectable(true),
                            );

                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                for l in &d.labels {
                                    let w = md::text_width(
                                        ui.painter(),
                                        &l.name,
                                        &prop(11.5),
                                    ) + 14.0;
                                    let (r, _) =
                                        ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
                                    draw_pill(&ui.painter_at(r), r.min, l, t);
                                }
                                let lbl_btn = if self.label_editor_open {
                                    "收起标签"
                                } else {
                                    "编辑标签"
                                };
                                if chip_button(ui, lbl_btn, self.label_editor_open, t).clicked() {
                                    if self.label_editor_open {
                                        self.label_editor_open = false;
                                        self.label_error = None;
                                    } else {
                                        want_open_labels =
                                            Some(d.labels.iter().map(|l| l.name.clone()).collect());
                                    }
                                }
                            });

                            if self.label_editor_open {
                                ui.add_space(8.0);
                                Frame::new()
                                    .fill(t.bg_muted)
                                    .stroke(Stroke::new(1.0, t.border_default))
                                    .corner_radius(6)
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                TextEdit::singleline(&mut self.label_filter)
                                                    .hint_text("筛选标签…")
                                                    .desired_width(180.0),
                                            );
                                            if self.repo_labels_loading {
                                                ui.label(
                                                    RichText::new("正在加载仓库标签…")
                                                        .font(prop(12.0))
                                                        .color(t.fg_muted),
                                                );
                                            }
                                        });
                                        ui.add_space(6.0);
                                        let q = self.label_filter.trim().to_lowercase();
                                        ScrollArea::vertical()
                                            .id_salt("label_picker_scroll")
                                            .max_height(160.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                for l in &self.repo_labels {
                                                    if !q.is_empty()
                                                        && !l.name.to_lowercase().contains(&q)
                                                    {
                                                        continue;
                                                    }
                                                    let checked = self
                                                        .label_draft
                                                        .iter()
                                                        .any(|n| n == &l.name);
                                                    let (rect, resp) = ui.allocate_exact_size(
                                                        vec2(ui.available_width(), 24.0),
                                                        Sense::click(),
                                                    );
                                                    let p = ui.painter_at(rect);
                                                    if checked {
                                                        p.rect_filled(
                                                            rect,
                                                            CornerRadius::same(4),
                                                            t.accent_muted,
                                                        );
                                                    } else if resp.hovered() {
                                                        p.rect_filled(
                                                            rect,
                                                            CornerRadius::same(4),
                                                            t.bg_inset,
                                                        );
                                                    }
                                                    let (_, border, _) = t.label_colors(&l.color);
                                                    p.circle_filled(
                                                        pos2(rect.left() + 12.0, rect.center().y),
                                                        4.5,
                                                        border,
                                                    );
                                                    let prefix = if checked { "✓ " } else { "   " };
                                                    p.text(
                                                        pos2(rect.left() + 24.0, rect.center().y),
                                                        Align2::LEFT_CENTER,
                                                        format!("{prefix}{}", l.name),
                                                        prop(12.0),
                                                        t.fg_default,
                                                    );
                                                    if resp.clicked() {
                                                        if checked {
                                                            self.label_draft
                                                                .retain(|n| n != &l.name);
                                                        } else {
                                                            self.label_draft.push(l.name.clone());
                                                        }
                                                    }
                                                }
                                            });
                                        if let Some(err) = &self.label_error {
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new(err)
                                                    .font(prop(12.0))
                                                    .color(t.danger),
                                            );
                                        }
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            let save_lbl = if self.label_submitting {
                                                "保存中…"
                                            } else {
                                                "保存标签"
                                            };
                                            if primer_button(ui, save_lbl, t, true).clicked()
                                                && !self.label_submitting
                                            {
                                                want_save_labels = Some(d.number);
                                            }
                                            if primer_button(ui, "取消", t, false).clicked() {
                                                self.label_editor_open = false;
                                                self.label_error = None;
                                            }
                                        });
                                    });
                            }

                            if d.kind == ItemKind::PullRequest {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("+{}", d.additions))
                                            .font(mono(12.5))
                                            .color(t.diff_add_fg),
                                    );
                                    ui.label(
                                        RichText::new(format!("−{}", d.deletions))
                                            .font(mono(12.5))
                                            .color(t.diff_del_fg),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "{} 个文件改动",
                                            d.changed_files
                                        ))
                                        .font(prop(12.5))
                                        .color(t.fg_muted),
                                    );
                                });
                            }

                            let cur_repo = self.selected_repo.and_then(|i| self.repos.get(i)).cloned();
                            let branch_ref = self
                                .repo_home
                                .as_ref()
                                .map(|h| h.default_branch.clone())
                                .unwrap_or_else(|| "main".to_string());
                            let mut md_ctx = md::MdContext {
                                repo_base: cur_repo
                                    .as_ref()
                                    .map(|r| (r.owner.as_str(), r.name.as_str(), branch_ref.as_str())),
                                images: Some(&mut self.images),
                                dark: t.mode == Mode::Dark,
                                hard_breaks: true,
                            };

                            ui.add_space(12.0);
                            if d.body.trim().is_empty() {
                                ui.label(
                                    RichText::new("（没有正文）")
                                        .font(prop(13.0))
                                        .color(t.fg_subtle),
                                );
                            } else if let Some(tr) = &tr_body {
                                md::render_with(ui, tr, t, &mut md_ctx);
                                if bilingual {
                                    ui.add_space(8.0);
                                    ui.collapsing("查看原文", |ui| {
                                        md::render_with(ui, &d.body, t, &mut md_ctx);
                                    });
                                }
                            } else {
                                md::render_with(ui, &d.body, t, &mut md_ctx);
                            }

                            ui.add_space(16.0);
                            let y = ui.cursor().top();
                            let xr = ui.available_rect_before_wrap().x_range();
                            ui.painter()
                                .hline(xr, y, Stroke::new(1.0, t.border_muted));
                            ui.add_space(12.0);

                            ui.label(
                                RichText::new(format!("{} 条评论", d.comment_total))
                                    .font(bold(13.0))
                                    .color(t.fg_default),
                            );
                            ui.add_space(8.0);

                            for (ci, c) in d.comments.iter().enumerate() {
                                let c_tr = tr_comments.get(ci).and_then(|x| x.as_deref());
                                Frame::new()
                                    .fill(t.bg_default)
                                    .stroke(Stroke::new(1.0, t.border_default))
                                    .corner_radius(6)
                                    .inner_margin(Margin::same(12))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let (r, _) = ui.allocate_exact_size(
                                                vec2(20.0, 20.0),
                                                Sense::hover(),
                                            );
                                            avatar(
                                                &ui.painter_at(r),
                                                r.center(),
                                                10.0,
                                                &c.author,
                                                t,
                                            );
                                            ui.label(
                                                RichText::new(&c.author)
                                                    .font(bold(12.5))
                                                    .color(t.fg_default),
                                            );
                                            ui.label(
                                                RichText::new(rel_time(&c.created_at))
                                                    .font(prop(12.0))
                                                    .color(t.fg_muted),
                                            );
                                        });
                                        ui.add_space(6.0);
                                        if let Some(tr) = c_tr {
                                            md::render_with(ui, tr, t, &mut md_ctx);
                                            if bilingual {
                                                ui.add_space(4.0);
                                                ui.collapsing("原文", |ui| {
                                                    md::render_with(ui, &c.body, t, &mut md_ctx);
                                                });
                                            }
                                        } else {
                                            md::render_with(ui, &c.body, t, &mut md_ctx);
                                        }
                                    });
                                ui.add_space(8.0);
                            }
                        });
                });

            // 固定在详情底部的评论区（不随正文滚走）
            if let Some(item_num) = self.detail.as_ref().map(|d| d.number) {
                let y = ui.cursor().top();
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    y,
                    Stroke::new(1.0, t.border_default),
                );
                Frame::new()
                    .fill(t.bg_muted)
                    .inner_margin(Margin::symmetric(16, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("发表评论")
                                    .font(bold(13.0))
                                    .color(t.fg_default),
                            );
                            ui.add_space(6.0);
                            if !self.comment_collapsed {
                                if chip_button(ui, "编辑", !self.comment_preview, t).clicked() {
                                    self.comment_preview = false;
                                }
                                if chip_button(ui, "预览", self.comment_preview, t).clicked() {
                                    self.comment_preview = true;
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let tog_lbl = if self.comment_collapsed {
                                    "展开评论框"
                                } else {
                                    "收起"
                                };
                                if compact_button(ui, tog_lbl, t, false).clicked() {
                                    self.comment_collapsed = !self.comment_collapsed;
                                }
                                if !self.comment_collapsed {
                                    let can_send = !self.comment_draft.trim().is_empty()
                                        && !self.comment_submitting;
                                    let btn_txt = if self.comment_submitting {
                                        "发送中…"
                                    } else {
                                        "发送评论"
                                    };
                                    if primer_button(ui, btn_txt, t, can_send).clicked() && can_send
                                    {
                                        want_send_comment = Some(item_num);
                                    }
                                }
                            });
                        });
                        if !self.comment_collapsed {
                            ui.add_space(6.0);
                            if self.comment_preview {
                                ScrollArea::vertical()
                                    .id_salt("comment_preview_scroll")
                                    .max_height(82.0)
                                    .show(ui, |ui| {
                                        if self.comment_draft.trim().is_empty() {
                                            ui.label(
                                                RichText::new("（暂无内容）")
                                                    .font(prop(12.5))
                                                    .color(t.fg_subtle),
                                            );
                                        } else {
                                            md::render(ui, &self.comment_draft, t);
                                        }
                                    });
                            } else {
                                let resp = ui.add(
                                    TextEdit::multiline(&mut self.comment_draft)
                                        .desired_rows(3)
                                        .desired_width(f32::INFINITY)
                                        .hint_text("写下评论（支持 Markdown，Ctrl+Enter 发送）"),
                                );
                                if resp.has_focus()
                                    && ui.input(|i| {
                                        i.modifiers.command && i.key_pressed(egui::Key::Enter)
                                    })
                                {
                                    want_send_comment = Some(item_num);
                                }
                            }
                            if let Some(err) = &self.comment_error {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(err).font(prop(12.0)).color(t.danger),
                                );
                            }
                        }
                    });
            }
        }

        if want_close {
            self.close_detail();
        }
        if let Some((num, open)) = want_set_state {
            self.request_set_state(num, open);
        }
        if let Some(num) = want_send_comment {
            self.request_add_comment(num);
        }
        if let Some(names) = want_open_labels {
            self.label_editor_open = true;
            self.label_draft = names;
            self.label_filter.clear();
            self.label_error = None;
            self.request_repo_labels();
        }
        if let Some(num) = want_save_labels {
            self.request_set_labels(num);
        }
        if let Some(num) = want_retry_detail {
            self.request_detail(num);
        }
        if let Some(tab) = want_tab {
            self.detail_tab = tab;
            if tab == DetailTab::Files && self.diff.files.is_empty() {
                if let Some(n) = self.selected_item {
                    self.request_pr_files(n);
                }
            }
        }
        if let Some(wide) = want_wide {
            self.detail_wide = wide;
            if wide {
                self.state.layout.switch("阅读宽屏");
            } else {
                self.state.layout.switch("默认三栏");
            }
            crate::state::save(&self.state);
        }
    }

    fn workspace_menu(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.workspace_menu_open {
            return;
        }
        let anchor = self
            .workspace_btn_rect
            .map(|r| pos2(r.left().max(10.0), r.bottom() + 6.0))
            .unwrap_or_else(|| pos2(120.0, 56.0));
        let mut close_menu = false;
        let mut switch_to: Option<String> = None;
        let mut want_save_cur = false;
        let mut want_save_as = false;
        let mut want_delete = false;
        let mut want_reset = false;
        let mut toggle_panel: Option<crate::dock::PanelKind> = None;

        let names: Vec<(String, bool)> = self
            .state
            .layout
            .workspaces
            .iter()
            .map(|w| (w.name.clone(), w.builtin))
            .collect();
        let active_name = self.state.layout.active.clone();
        let is_builtin = self.state.layout.is_current_builtin();
        let panel_states: Vec<(crate::dock::PanelKind, bool)> = crate::dock::PanelKind::ALL
            .iter()
            .map(|&k| (k, self.state.layout.current_root().contains(k)))
            .collect();

        let area_resp = egui::Area::new(egui::Id::unique("workspace_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(t.bg_overlay)
                    .stroke(Stroke::new(1.0, t.border_default))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(10, 10))
                    .show(ui, |ui| {
                        ui.set_width(220.0);
                        ui.label(
                            RichText::new("工作区预设")
                                .font(bold(11.5))
                                .color(t.fg_muted),
                        );
                        ui.add_space(4.0);
                        let row_btn = |ui: &mut Ui, prefix: &str, label: &str| -> bool {
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 28.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(rect, CornerRadius::same(6), t.btn_bg_hover);
                            }
                            ui.painter().text(
                                pos2(rect.left() + 8.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                format!("{prefix}{label}"),
                                prop(12.5),
                                t.fg_default,
                            );
                            resp.clicked()
                        };

                        for (name, builtin) in &names {
                            let mark = if name == &active_name { "✓ " } else { "   " };
                            let disp_name = crate::i18n::tr(self.ui_lang, name);
                            let suffix = if *builtin { "" } else { " *" };
                            if row_btn(ui, mark, &format!("{disp_name}{suffix}")) {
                                switch_to = Some(name.clone());
                                close_menu = true;
                            }
                        }

                        ui.add_space(4.0);
                        let y = ui.cursor().top();
                        ui.painter().hline(
                            ui.available_rect_before_wrap().x_range(),
                            y,
                            Stroke::new(1.0, t.border_muted),
                        );
                        ui.add_space(4.0);

                        if row_btn(ui, "", "保存当前工作区") {
                            want_save_cur = true;
                            close_menu = true;
                        }
                        if row_btn(ui, "", "另存为新工作区…") {
                            want_save_as = true;
                            close_menu = true;
                        }
                        if !is_builtin && row_btn(ui, "", "删除当前工作区") {
                            want_delete = true;
                            close_menu = true;
                        }
                        if row_btn(ui, "", "重置内置工作区") {
                            want_reset = true;
                            close_menu = true;
                        }

                        ui.add_space(4.0);
                        let y = ui.cursor().top();
                        ui.painter().hline(
                            ui.available_rect_before_wrap().x_range(),
                            y,
                            Stroke::new(1.0, t.border_muted),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("显示 / 隐藏模块面板")
                                .font(bold(11.5))
                                .color(t.fg_muted),
                        );
                        ui.add_space(4.0);
                        for (kind, shown) in panel_states {
                            let mark = if shown { "☑ " } else { "☐ " };
                            if row_btn(ui, mark, kind.title_l(self.ui_lang)) {
                                toggle_panel = Some(kind);
                            }
                        }
                    });
            });

        if area_resp.response.clicked_elsewhere()
            && !self
                .workspace_btn_rect
                .map(|r| {
                    ctx.pointer_latest_pos()
                        .map(|p| r.contains(p))
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        {
            close_menu = true;
        }
        if close_menu {
            self.workspace_menu_open = false;
        }
        if let Some(name) = switch_to {
            self.state.layout.switch(&name);
            crate::state::save(&self.state);
            self.status = format!("已切换工作区：{name}");
        }
        if want_save_cur {
            crate::state::save(&self.state);
            self.status = format!("已保存工作区「{}」", self.state.layout.active);
        }
        if want_save_as {
            self.workspace_save_open = true;
            self.workspace_save_name.clear();
        }
        if want_delete && self.state.layout.delete_active() {
            crate::state::save(&self.state);
            self.status = format!("已删除工作区，切回「{}」", self.state.layout.active);
        }
        if want_reset {
            self.state.layout.reset_builtins();
            crate::state::save(&self.state);
            self.status = "已重置内置工作区".to_string();
        }
        if let Some(kind) = toggle_panel {
            let root = self.state.layout.current_root_mut();
            if root.contains(kind) {
                let _ = root.remove_panel(kind);
            } else {
                root.ensure_panel_focused(kind);
            }
            crate::state::save(&self.state);
        }
    }

    fn workspace_save_modal(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.workspace_save_open {
            return;
        }
        modal_backdrop(ctx);
        let mut want_ok = false;
        let mut want_cancel = false;
        let win_frame = Frame::new()
            .fill(t.bg_overlay)
            .stroke(Stroke::new(1.0, t.border_default))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(20, 16));

        egui::Window::new("另存为新工作区")
            .collapsible(false)
            .resizable(false)
            .frame(win_frame)
            .fixed_size(vec2(360.0, 0.0))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(320.0);
                ui.label(
                    RichText::new("为当前分栏与停靠布局命名：")
                        .font(prop(12.5))
                        .color(t.fg_muted),
                );
                ui.add_space(8.0);
                let resp = ui.add(
                    TextEdit::singleline(&mut self.workspace_save_name)
                        .hint_text("例如：我的 PR 审查区")
                        .desired_width(f32::INFINITY),
                );
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    want_ok = true;
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let can = !self.workspace_save_name.trim().is_empty();
                    if primer_button(ui, "保存", t, can).clicked() && can {
                        want_ok = true;
                    }
                    if primer_button(ui, "取消", t, false).clicked() {
                        want_cancel = true;
                    }
                });
            });

        if want_ok && !self.workspace_save_name.trim().is_empty() {
            let name = self.workspace_save_name.trim().to_string();
            let root = self.state.layout.current_root().clone();
            self.state.layout.save_as(name.clone(), root);
            crate::state::save(&self.state);
            self.workspace_save_open = false;
            self.status = format!("已新增工作区「{name}」");
        } else if want_cancel {
            self.workspace_save_open = false;
        }
    }

    fn branch_menu(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.branch_menu_open {
            return;
        }
        let anchor = self
            .branch_btn_rect
            .map(|r| pos2(r.left(), r.bottom() + 4.0))
            .unwrap_or_else(|| pos2(300.0, 120.0));
        let cur = if self.active_branch.is_empty() {
            self.repo_home
                .as_ref()
                .map(|h| h.default_branch.clone())
                .unwrap_or_else(|| "main".to_string())
        } else {
            self.active_branch.clone()
        };
        let list = if self.branches.is_empty() {
            vec![cur.clone()]
        } else {
            self.branches.clone()
        };

        let mut close_menu = false;
        let mut pick_branch: Option<String> = None;

        let area_resp = egui::Area::new(egui::Id::unique("branch_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(t.bg_overlay)
                    .stroke(Stroke::new(1.0, t.border_default))
                    .corner_radius(8)
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(210.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("切换分支")
                                    .font(bold(12.0))
                                    .color(t.fg_default),
                            );
                            if self.branches_loading {
                                ui.add_space(6.0);
                                let (r, _) =
                                    ui.allocate_exact_size(vec2(18.0, 14.0), Sense::hover());
                                icons::dots(&ui.painter_at(r), r.center(), 4.0, t.fg_muted);
                            }
                        });
                        ui.add_space(4.0);
                        ScrollArea::vertical()
                            .id_salt("branch_menu_scroll")
                            .max_height(240.0)
                            .show(ui, |ui| {
                                for b in &list {
                                    let is_cur = b == &cur;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 26.0),
                                        Sense::click(),
                                    );
                                    if is_cur {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(5),
                                            t.accent_muted,
                                        );
                                    } else if resp.hovered() {
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(5),
                                            t.btn_bg_hover,
                                        );
                                    }
                                    ui.painter().text(
                                        pos2(rect.left() + 8.0, rect.center().y),
                                        Align2::LEFT_CENTER,
                                        b,
                                        mono(12.0),
                                        if is_cur { t.accent_fg } else { t.fg_default },
                                    );
                                    if resp.clicked() {
                                        pick_branch = Some(b.clone());
                                        close_menu = true;
                                    }
                                }
                            });
                    });
            });

        if area_resp.response.clicked_elsewhere()
            && !self
                .branch_btn_rect
                .map(|r| {
                    ctx.pointer_latest_pos()
                        .map(|p| r.contains(p))
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        {
            close_menu = true;
        }
        if close_menu {
            self.branch_menu_open = false;
        }
        if let Some(b) = pick_branch {
            if b != cur {
                self.request_branch_root(b);
            }
        }
    }

    fn profile_menu(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.profile_menu_open {
            return;
        }
        let anchor = self
            .profile_btn_rect
            .map(|r| pos2((r.right() - 236.0).max(12.0), r.bottom() + 6.0))
            .unwrap_or_else(|| pos2(ctx.content_rect().right() - 248.0, 56.0));
        let login = if self.login.is_empty() {
            "GitHub 用户".to_string()
        } else {
            self.login.clone()
        };
        let display_name = if self.viewer.name.trim().is_empty() {
            "个人账户".to_string()
        } else {
            self.viewer.name.clone()
        };

        let mut close_menu = false;
        let mut want_profile_tab: Option<ProfileTab> = None;
        let mut want_settings_tab: Option<SettingsTab> = None;
        let mut want_toggle_theme = false;
        let mut want_refresh = false;

        let area_resp = egui::Area::new(egui::Id::unique("profile_menu"))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                Frame::new()
                    .fill(t.bg_overlay)
                    .stroke(Stroke::new(1.0, t.border_default))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(8, 10))
                    .show(ui, |ui| {
                        ui.set_width(220.0);
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                            if let Some(tex) = &self.avatar_tex {
                                egui::Image::new((tex.id(), vec2(32.0, 32.0)))
                                    .corner_radius(CornerRadius::same(16))
                                    .paint_at(ui, r);
                            } else {
                                avatar(&ui.painter_at(r), r.center(), 16.0, &login, t);
                            }
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&login).font(bold(13.0)).color(t.fg_default));
                                ui.label(
                                    RichText::new(&display_name)
                                        .font(prop(11.5))
                                        .color(t.fg_muted),
                                );
                            });
                        });
                        ui.add_space(6.0);
                        let sep = |ui: &mut Ui| {
                            ui.add_space(4.0);
                            let y = ui.cursor().top();
                            let xr = ui.available_rect_before_wrap().x_range();
                            ui.painter().hline(xr, y, Stroke::new(1.0, t.border_muted));
                            ui.add_space(4.0);
                        };
                        let menu_item = |ui: &mut Ui, icon: IconFn, label: &str| -> bool {
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 30.0),
                                Sense::click(),
                            );
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(rect, CornerRadius::same(6), t.btn_bg_hover);
                            }
                            icon(
                                &ui.painter_at(rect),
                                pos2(rect.left() + 14.0, rect.center().y),
                                6.5,
                                t.fg_muted,
                            );
                            ui.painter().text(
                                pos2(rect.left() + 30.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                label,
                                prop(12.5),
                                t.fg_default,
                            );
                            resp.clicked()
                        };

                        sep(ui);
                        let lang = self.ui_lang;
                        if !self.login.is_empty() {
                            if menu_item(ui, icons::person, crate::i18n::tr(lang, "个人资料")) {
                                want_profile_tab = Some(ProfileTab::Overview);
                                close_menu = true;
                            }
                            if menu_item(ui, icons::repo, crate::i18n::tr(lang, "存储库")) {
                                want_profile_tab = Some(ProfileTab::Repos);
                                close_menu = true;
                            }
                            if menu_item(ui, icons::star, "Stars") {
                                want_profile_tab = Some(ProfileTab::Stars);
                                close_menu = true;
                            }
                            if menu_item(ui, icons::code, "Gists") {
                                want_profile_tab = Some(ProfileTab::Gists);
                                close_menu = true;
                            }
                            if menu_item(ui, icons::org, crate::i18n::tr(lang, "组织")) {
                                want_profile_tab = Some(ProfileTab::Orgs);
                                close_menu = true;
                            }
                            sep(ui);
                        }
                        if menu_item(ui, icons::globe, crate::i18n::tr(lang, "全局翻译设置…")) {
                            want_settings_tab = Some(SettingsTab::Translate);
                            close_menu = true;
                        }
                        let (theme_icon, theme_txt) = match t.mode {
                            Mode::Dark => (icons::sun as IconFn, crate::i18n::tr(lang, "外观：切换为浅色")),
                            Mode::Light => (icons::moon as IconFn, crate::i18n::tr(lang, "外观：切换为深色")),
                        };
                        if menu_item(ui, theme_icon, theme_txt) {
                            want_toggle_theme = true;
                            close_menu = true;
                        }
                        if menu_item(ui, icons::refresh, crate::i18n::tr(lang, "刷新全部数据")) {
                            want_refresh = true;
                            close_menu = true;
                        }
                        sep(ui);
                        if menu_item(ui, icons::gear, crate::i18n::tr(lang, "设置")) {
                            want_settings_tab = Some(SettingsTab::Profile);
                            close_menu = true;
                        }
                    });
            });

        if area_resp.response.clicked_elsewhere()
            && !self
                .profile_btn_rect
                .map(|r| {
                    ctx.pointer_latest_pos()
                        .map(|p| r.contains(p))
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        {
            close_menu = true;
        }
        if close_menu {
            self.profile_menu_open = false;
        }
        if let Some(tb) = want_profile_tab {
            self.active_org = None;
            self.profile_tab = tb;
            self.state
                .layout
                .current_root_mut()
                .ensure_panel_focused(crate::dock::PanelKind::Profile);
            crate::state::save(&self.state);
            if self.profile.is_none() && !self.profile_loading {
                self.request_profile();
            }
            if self.orgs.is_empty() && !self.orgs_loading {
                self.request_orgs();
            }
            if self.stars.is_empty() && !self.stars_loading {
                self.request_stars();
            }
            match tb {
                ProfileTab::Gists if self.gists.is_empty() && !self.gists_loading => {
                    self.request_gists()
                }
                _ => {}
            }
        }
        if let Some(st) = want_settings_tab {
            self.settings_tab = st;
            self.translate_modal_open = true;
            if st == SettingsTab::Profile && self.profile.is_none() && !self.profile_loading {
                self.request_profile();
            }
        }
        if want_toggle_theme {
            self.toggle_theme();
        }
        if want_refresh {
            self.refresh_all();
        }
    }

    fn translate_modal(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.translate_modal_open {
            return;
        }
        modal_backdrop(ctx);
        let mut changed = false;
        let mut want_test = false;
        let mut want_clear = false;
        let mut want_close = false;
        let mut want_save_profile = false;
        let mut want_toggle_theme = false;
        let mut want_reset_ws = false;
        let mut want_refresh_orgs = false;
        let mut want_open_org: Option<String> = None;
        let mut want_pick_dir: Option<(FolderPickTarget, String)> = None;
        let mut next_scale: Option<f32> = None;

        let win_frame = Frame::new()
            .fill(t.bg_overlay)
            .stroke(Stroke::new(1.0, t.border_default))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(20, 16));

        egui::Window::new("设置")
            .collapsible(false)
            .resizable(false)
            .frame(win_frame)
            .fixed_size(vec2(680.0, 490.0))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_width(640.0);
                ui.set_height(450.0);
                ui.horizontal_top(|ui| {
                    // 左侧导航栏（复刻 GitHub Settings 排版）
                    ui.allocate_ui_with_layout(
                        vec2(150.0, 405.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            let nav_item = |ui: &mut Ui,
                                            icon: IconFn,
                                            label: &str,
                                            active: bool|
                             -> bool {
                                let (rect, resp) = ui.allocate_exact_size(
                                    vec2(146.0, 32.0),
                                    Sense::click(),
                                );
                                let p = ui.painter_at(rect);
                                if active {
                                    p.rect_filled(rect, CornerRadius::same(6), t.accent_muted);
                                    p.rect_filled(
                                        Rect::from_min_size(
                                            pos2(rect.left(), rect.top() + 6.0),
                                            vec2(3.0, rect.height() - 12.0),
                                        ),
                                        1.5,
                                        t.accent_emphasis,
                                    );
                                } else if resp.hovered() {
                                    p.rect_filled(rect, CornerRadius::same(6), t.bg_muted);
                                }
                                icon(
                                    &p,
                                    pos2(rect.left() + 16.0, rect.center().y),
                                    6.5,
                                    if active { t.fg_default } else { t.fg_muted },
                                );
                                p.text(
                                    pos2(rect.left() + 32.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    if active { bold(12.5) } else { prop(12.5) },
                                    if active { t.fg_default } else { t.fg_muted },
                                );
                                resp.clicked()
                            };

                            if nav_item(
                                ui,
                                icons::person,
                                crate::i18n::tr(self.ui_lang, "个人资料"),
                                self.settings_tab == SettingsTab::Profile,
                            ) {
                                self.settings_tab = SettingsTab::Profile;
                                if self.profile.is_none() && !self.profile_loading {
                                    self.request_profile();
                                }
                            }
                            if nav_item(
                                ui,
                                icons::org,
                                crate::i18n::tr(self.ui_lang, "组织管理"),
                                self.settings_tab == SettingsTab::Orgs,
                            ) {
                                self.settings_tab = SettingsTab::Orgs;
                                if self.orgs.is_empty() && !self.orgs_loading {
                                    want_refresh_orgs = true;
                                }
                            }
                            if nav_item(
                                ui,
                                icons::sun,
                                crate::i18n::tr(self.ui_lang, "外观与排版"),
                                self.settings_tab == SettingsTab::Appearance,
                            ) {
                                self.settings_tab = SettingsTab::Appearance;
                            }
                            if nav_item(
                                ui,
                                icons::globe,
                                crate::i18n::tr(self.ui_lang, "全局翻译"),
                                self.settings_tab == SettingsTab::Translate,
                            ) {
                                self.settings_tab = SettingsTab::Translate;
                            }
                            if nav_item(
                                ui,
                                icons::folder,
                                crate::i18n::tr(self.ui_lang, "下载设置"),
                                self.settings_tab == SettingsTab::Download,
                            ) {
                                self.settings_tab = SettingsTab::Download;
                            }
                            if nav_item(
                                ui,
                                icons::gear,
                                crate::i18n::tr(self.ui_lang, "缓存与工作区"),
                                self.settings_tab == SettingsTab::Storage,
                            ) {
                                self.settings_tab = SettingsTab::Storage;
                            }
                        },
                    );

                    ui.add_space(6.0);
                    let sep_x = ui.cursor().left();
                    let sep_top = ui.cursor().top();
                    ui.painter().vline(
                        sep_x,
                        egui::Rangef::new(sep_top, sep_top + 405.0),
                        Stroke::new(1.0, t.border_muted),
                    );
                    ui.add_space(14.0);

                    // 右侧内容区
                    ui.allocate_ui_with_layout(
                        vec2(466.0, 405.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ScrollArea::vertical()
                                .id_salt("settings_body_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| match self.settings_tab {
                                    SettingsTab::Profile => {
                                        ui.label(
                                            RichText::new("公开个人资料")
                                                .font(bold(15.0))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("修改后点击「保存资料」同步到 GitHub 账号。")
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                        );
                                        ui.add_space(10.0);

                                        let field = |ui: &mut Ui, label: &str, val: &mut String, multi: bool| {
                                            ui.label(
                                                RichText::new(label)
                                                    .font(bold(12.0))
                                                    .color(t.fg_default),
                                            );
                                            ui.add_space(3.0);
                                            if multi {
                                                ui.add(
                                                    TextEdit::multiline(val)
                                                        .desired_rows(3)
                                                        .desired_width(440.0),
                                                );
                                            } else {
                                                ui.add(
                                                    TextEdit::singleline(val)
                                                        .desired_width(440.0),
                                                );
                                            }
                                            ui.add_space(8.0);
                                        };
                                        field(ui, "显示名称 (Name)", &mut self.edit_name, false);
                                        field(ui, "个人简介 (Bio)", &mut self.edit_bio, true);
                                        field(ui, "公司 / 组织 (Company)", &mut self.edit_company, false);
                                        field(ui, "所在地 (Location)", &mut self.edit_location, false);
                                        field(ui, "个人网站 (URL)", &mut self.edit_blog, false);

                                        if let Some(msg) = &self.profile_save_msg {
                                            ui.label(
                                                RichText::new(msg).font(prop(12.0)).color(t.success),
                                            );
                                            ui.add_space(4.0);
                                        }
                                        if let Some(err) = &self.profile_save_err {
                                            ui.label(
                                                RichText::new(err).font(prop(12.0)).color(t.danger),
                                            );
                                            ui.add_space(4.0);
                                        }
                                        let btn_lbl = if self.profile_saving {
                                            "保存中…"
                                        } else {
                                            "保存资料"
                                        };
                                        if primer_button(ui, btn_lbl, t, !self.profile_saving)
                                            .clicked()
                                            && !self.profile_saving
                                        {
                                            want_save_profile = true;
                                        }
                                    }
                                    SettingsTab::Orgs => {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("组织 (Organizations)")
                                                    .font(bold(15.0))
                                                    .color(t.fg_default),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if compact_button(ui, "网页管理 ↗", t, false)
                                                        .clicked()
                                                    {
                                                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                                                            "https://github.com/settings/organizations",
                                                        ));
                                                    }
                                                    if compact_button(ui, "新建组织 ↗", t, false)
                                                        .clicked()
                                                    {
                                                        ui.ctx().open_url(egui::OpenUrl::new_tab(
                                                            "https://github.com/organizations/plan",
                                                        ));
                                                    }
                                                    if compact_button(
                                                        ui,
                                                        if self.orgs_loading {
                                                            "刷新中…"
                                                        } else {
                                                            "刷新"
                                                        },
                                                        t,
                                                        false,
                                                    )
                                                    .clicked()
                                                        && !self.orgs_loading
                                                    {
                                                        want_refresh_orgs = true;
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("管理你所属的 GitHub 组织；点击「打开主页」可在客户端内直接浏览组织主页与仓库。私有组织及退出/权限变更需 token 具备 read:org / admin:org 权限或前往网页端操作。")
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                        );
                                        ui.add_space(10.0);
                                        if self.orgs.is_empty() {
                                            if self.orgs_loading {
                                                ui.label(
                                                    RichText::new("正在加载所属组织…")
                                                        .font(prop(12.5))
                                                        .color(t.fg_muted),
                                                );
                                            } else {
                                                ui.label(
                                                    RichText::new("暂未获取到公开所属组织")
                                                        .font(prop(12.5))
                                                        .color(t.fg_muted),
                                                );
                                            }
                                        } else {
                                            let org_list = self.orgs.clone();
                                            for o in &org_list {
                                                Frame::new()
                                                    .fill(t.bg_muted)
                                                    .stroke(Stroke::new(1.0, t.border_default))
                                                    .corner_radius(6)
                                                    .inner_margin(Margin::symmetric(10, 8))
                                                    .show(ui, |ui| {
                                                        ui.horizontal(|ui| {
                                                            let (r, _) = ui.allocate_exact_size(
                                                                vec2(36.0, 36.0),
                                                                Sense::hover(),
                                                            );
                                                            if !o.avatar_url.is_empty() {
                                                                if let crate::img::ImgRef::Ready {
                                                                    tex,
                                                                    ..
                                                                } = self
                                                                    .images
                                                                    .get_or_load(ui.ctx(), &o.avatar_url)
                                                                {
                                                                    egui::Image::new((
                                                                        tex.id(),
                                                                        vec2(36.0, 36.0),
                                                                    ))
                                                                    .corner_radius(
                                                                        CornerRadius::same(6),
                                                                    )
                                                                    .paint_at(ui, r);
                                                                } else {
                                                                    avatar(
                                                                        &ui.painter_at(r),
                                                                        r.center(),
                                                                        18.0,
                                                                        &o.login,
                                                                        t,
                                                                    );
                                                                }
                                                            } else {
                                                                avatar(
                                                                    &ui.painter_at(r),
                                                                    r.center(),
                                                                    18.0,
                                                                    &o.login,
                                                                    t,
                                                                );
                                                            }
                                                            ui.add_space(8.0);
                                                            ui.vertical(|ui| {
                                                                ui.horizontal_wrapped(|ui| {
                                                                    let title = if o.name.is_empty()
                                                                        || o.name == o.login
                                                                    {
                                                                        o.login.clone()
                                                                    } else {
                                                                        format!(
                                                                            "{} (@{})",
                                                                            o.name, o.login
                                                                        )
                                                                    };
                                                                    ui.label(
                                                                        RichText::new(title)
                                                                            .font(bold(13.0))
                                                                            .color(t.fg_default),
                                                                    );
                                                                    let role_badge = match o
                                                                        .role
                                                                        .as_deref()
                                                                    {
                                                                        Some("admin") => "所有者",
                                                                        Some("member") => "成员",
                                                                        _ => "公开成员",
                                                                    };
                                                                    tag_badge(
                                                                        ui,
                                                                        role_badge,
                                                                        t.accent_fg,
                                                                        t.accent_muted,
                                                                    );
                                                                    tag_badge(
                                                                        ui,
                                                                        &format!(
                                                                            "{} 个仓库",
                                                                            o.public_repos
                                                                        ),
                                                                        t.fg_muted,
                                                                        t.bg_neutral_muted,
                                                                    );
                                                                });
                                                                if !o.description.is_empty() {
                                                                    ui.label(
                                                                        RichText::new(
                                                                            &o.description,
                                                                        )
                                                                        .font(prop(11.5))
                                                                        .color(t.fg_muted),
                                                                    );
                                                                }
                                                            });
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    if compact_button(
                                                                        ui,
                                                                        "网页设置 ↗",
                                                                        t,
                                                                        false,
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        ui.ctx().open_url(
                                                                            egui::OpenUrl::new_tab(
                                                                                format!(
                                                                                    "https://github.com/organizations/{}/settings/profile",
                                                                                    o.login
                                                                                ),
                                                                            ),
                                                                        );
                                                                    }
                                                                    if compact_button(
                                                                        ui,
                                                                        "打开主页",
                                                                        t,
                                                                        true,
                                                                    )
                                                                    .clicked()
                                                                    {
                                                                        want_open_org =
                                                                            Some(o.login.clone());
                                                                    }
                                                                },
                                                            );
                                                        });
                                                    });
                                                ui.add_space(6.0);
                                            }
                                        }
                                    }
                                    SettingsTab::Appearance => {
                                        let lang = self.ui_lang;
                                        ui.label(
                                            RichText::new(crate::i18n::tr(lang, "外观与排版"))
                                                .font(bold(15.0))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(12.0);
                                        ui.label(
                                            RichText::new(crate::i18n::tr(lang, "界面语言"))
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal_wrapped(|ui| {
                                            for l in crate::i18n::UiLang::ALL {
                                                if chip_button(
                                                    ui,
                                                    l.native_name(),
                                                    self.ui_lang == l,
                                                    t,
                                                )
                                                .clicked()
                                                {
                                                    self.ui_lang = l;
                                                    self.state.ui_lang = Some(l);
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(14.0);

                                        ui.label(
                                            RichText::new(crate::i18n::tr(lang, "主题配色"))
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            if chip_button(
                                                ui,
                                                crate::i18n::tr(lang, "深色 (GitHub Dark)"),
                                                t.mode == Mode::Dark,
                                                t,
                                            )
                                            .clicked()
                                                && t.mode != Mode::Dark
                                            {
                                                want_toggle_theme = true;
                                            }
                                            if chip_button(
                                                ui,
                                                crate::i18n::tr(lang, "浅色 (GitHub Light)"),
                                                t.mode == Mode::Light,
                                                t,
                                            )
                                            .clicked()
                                                && t.mode != Mode::Light
                                            {
                                                want_toggle_theme = true;
                                            }
                                        });
                                        ui.add_space(14.0);

                                        ui.label(
                                            RichText::new(crate::i18n::tr(lang, "界面缩放比例"))
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(6.0);
                                        let cur_scale = self.state.ui_scale.unwrap_or(1.0);
                                        ui.horizontal(|ui| {
                                            for (lbl, val) in [
                                                ("90%", 0.9_f32),
                                                ("100%", 1.0_f32),
                                                ("110%", 1.1_f32),
                                                ("120%", 1.2_f32),
                                            ] {
                                                if chip_button(
                                                    ui,
                                                    lbl,
                                                    (cur_scale - val).abs() < 0.02,
                                                    t,
                                                )
                                                .clicked()
                                                {
                                                    next_scale = Some(val);
                                                }
                                            }
                                        });
                                        ui.add_space(14.0);

                                        ui.label(
                                            RichText::new("打开仓库时默认标签页")
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(6.0);
                                        let cur_def = self
                                            .state
                                            .default_tab
                                            .clone()
                                            .unwrap_or_else(|| "code".to_string());
                                        ui.horizontal(|ui| {
                                            for (lbl, code) in [
                                                ("项目首页 (Code)", "code"),
                                                ("Issues", "issues"),
                                                ("Pull requests", "prs"),
                                            ] {
                                                if chip_button(ui, lbl, cur_def == code, t).clicked()
                                                {
                                                    self.state.default_tab = Some(code.to_string());
                                                    changed = true;
                                                }
                                            }
                                        });
                                    }
                                    SettingsTab::Translate => {
                                        ui.label(
                                            RichText::new("全局内容翻译")
                                                .font(bold(15.0))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(
                                                    "仅翻译 GitHub 仓库、Issue、PR、README 与评论内容；本软件 UI 文本保持原样。",
                                                )
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                            )
                                            .wrap(),
                                        );
                                        ui.add_space(10.0);

                                        if ui
                                            .checkbox(
                                                &mut self.state.translate.enabled,
                                                "启用全局内容翻译",
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        ui.add_space(8.0);

                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("引擎：")
                                                    .font(prop(12.5))
                                                    .color(t.fg_muted),
                                            );
                                            if chip_button(
                                                ui,
                                                "Google 翻译",
                                                self.state.translate.provider
                                                    == crate::translate::Provider::Google,
                                                t,
                                            )
                                            .clicked()
                                            {
                                                self.state.translate.provider =
                                                    crate::translate::Provider::Google;
                                                changed = true;
                                            }
                                            if chip_button(
                                                ui,
                                                "微软翻译",
                                                self.state.translate.provider
                                                    == crate::translate::Provider::Microsoft,
                                                t,
                                            )
                                            .clicked()
                                            {
                                                self.state.translate.provider =
                                                    crate::translate::Provider::Microsoft;
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(6.0);

                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("语言：")
                                                    .font(prop(12.5))
                                                    .color(t.fg_muted),
                                            );
                                            for (label, code) in [
                                                ("简体中文", "zh-CN"),
                                                ("English", "en"),
                                                ("Français", "fr"),
                                                ("Español", "es"),
                                                ("Русский", "ru"),
                                                ("日本語", "ja"),
                                            ] {
                                                if chip_button(
                                                    ui,
                                                    label,
                                                    self.state.translate.target_lang == code,
                                                    t,
                                                )
                                                .clicked()
                                                {
                                                    self.state.translate.target_lang =
                                                        code.to_string();
                                                    self.trans_gen = self.trans_gen.wrapping_add(1);
                                                    self.trans_mem.clear();
                                                    self.trans_pending.clear();
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(10.0);

                                        ui.label(
                                            RichText::new("翻译范围过滤")
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(4.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.spacing_mut().item_spacing.x = 12.0;
                                            if ui
                                                .checkbox(
                                                    &mut self.state.translate.repo_name,
                                                    "项目名称",
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut self.state.translate.repo_desc,
                                                    "项目说明",
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut self.state.translate.item_title,
                                                    "Issue / PR 标题",
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if ui
                                                .checkbox(
                                                    &mut self.state.translate.item_body,
                                                    "正文 / README / 评论",
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        });
                                        if ui
                                            .checkbox(
                                                &mut self.state.translate.bilingual,
                                                "双语对照显示（保留原文）",
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }

                                        if self.state.translate.provider
                                            == crate::translate::Provider::Microsoft
                                        {
                                            ui.add_space(8.0);
                                            ui.label(
                                                RichText::new(
                                                    "微软 API Key（可选，留空自动用免 Key Edge 通道）",
                                                )
                                                .font(prop(11.5))
                                                .color(t.fg_muted),
                                            );
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(
                                                        TextEdit::singleline(
                                                            &mut self.state.translate.azure_key,
                                                        )
                                                        .password(true)
                                                        .hint_text("Azure Key（可留空）")
                                                        .desired_width(240.0),
                                                    )
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                                if ui
                                                    .add(
                                                        TextEdit::singleline(
                                                            &mut self.state.translate.azure_region,
                                                        )
                                                        .hint_text("Region")
                                                        .desired_width(120.0),
                                                    )
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            });
                                        }

                                        ui.add_space(10.0);
                                        Frame::new()
                                            .fill(t.bg_muted)
                                            .stroke(Stroke::new(1.0, t.border_default))
                                            .corner_radius(8)
                                            .inner_margin(Margin::symmetric(10, 8))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    let input_w =
                                                        (ui.available_width() - 90.0).max(160.0);
                                                    ui.add(
                                                        TextEdit::singleline(
                                                            &mut self.trans_test_input,
                                                        )
                                                        .desired_width(input_w),
                                                    );
                                                    let test_lbl = if self.trans_test_loading {
                                                        "测试中…"
                                                    } else {
                                                        "测试翻译"
                                                    };
                                                    if compact_button(ui, test_lbl, t, true)
                                                        .clicked()
                                                        && !self.trans_test_loading
                                                    {
                                                        want_test = true;
                                                    }
                                                });
                                                if let Some(out) = &self.trans_test_output {
                                                    ui.add_space(4.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(out)
                                                                .font(prop(12.0))
                                                                .color(t.success),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                                if let Some(err) = &self.trans_test_err {
                                                    ui.add_space(4.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(err)
                                                                .font(prop(12.0))
                                                                .color(t.danger),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                            });
                                    }
                                    SettingsTab::Download => {
                                        ui.label(
                                            RichText::new("下载设置")
                                                .font(bold(15.0))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Release 附件默认保存路径、常用预设目录与多线程分片并发设置。")
                                                .font(prop(12.0))
                                                .color(t.fg_muted),
                                        );
                                        ui.add_space(12.0);

                                        ui.label(
                                            RichText::new("默认下载目录")
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add(
                                                    TextEdit::singleline(
                                                        &mut self.state.download.default_dir,
                                                    )
                                                    .desired_width(275.0),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                            if compact_button(ui, "浏览…", t, false).clicked() {
                                                want_pick_dir = Some((
                                                    FolderPickTarget::SettingsDefault,
                                                    self.state.download.default_dir.clone(),
                                                ));
                                            }
                                            if compact_button(ui, "重置默认", t, false).clicked()
                                            {
                                                self.state.download.default_dir =
                                                    crate::download::default_download_dir();
                                                changed = true;
                                            }
                                            if compact_button(ui, "打开", t, false).clicked() {
                                                crate::download::open_folder_select(
                                                    std::path::Path::new(
                                                        &self.state.download.default_dir,
                                                    ),
                                                );
                                            }
                                        });
                                        ui.add_space(12.0);

                                        ui.label(
                                            RichText::new("多线程分片并发数（HTTP Range）")
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            for n in [1_u8, 4, 8, 12, 16] {
                                                if chip_button(
                                                    ui,
                                                    &format!("{n} 线程"),
                                                    self.state.download.threads == n,
                                                    t,
                                                )
                                                .clicked()
                                                {
                                                    self.state.download.threads = n;
                                                    changed = true;
                                                }
                                            }
                                        });
                                        ui.add_space(12.0);

                                        ui.label(
                                            RichText::new("常用目录预设（下载弹窗可直接点选）")
                                                .font(bold(12.5))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(6.0);
                                        let mut rm_idx: Option<usize> = None;
                                        for (pi, p) in
                                            self.state.download.presets.iter().enumerate()
                                        {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("{}：", p.label))
                                                        .font(bold(12.0))
                                                        .color(t.fg_default),
                                                );
                                                ui.label(
                                                    RichText::new(&p.path)
                                                        .font(mono(11.5))
                                                        .color(t.fg_muted),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if compact_button(ui, "删除", t, false)
                                                            .clicked()
                                                        {
                                                            rm_idx = Some(pi);
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                        if let Some(i) = rm_idx {
                                            self.state.download.presets.remove(i);
                                            changed = true;
                                        }
                                        ui.add_space(6.0);
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                TextEdit::singleline(&mut self.preset_label_draft)
                                                    .hint_text("预设名，如 D盘")
                                                    .desired_width(96.0),
                                            );
                                            ui.add(
                                                TextEdit::singleline(&mut self.preset_path_draft)
                                                    .hint_text("目录路径")
                                                    .desired_width(210.0),
                                            );
                                            if compact_button(ui, "浏览…", t, false).clicked() {
                                                want_pick_dir = Some((
                                                    FolderPickTarget::SettingsPreset,
                                                    self.preset_path_draft.clone(),
                                                ));
                                            }
                                            let can_add = !self.preset_label_draft.trim().is_empty()
                                                && !self.preset_path_draft.trim().is_empty();
                                            if primer_button(ui, "添加", t, can_add).clicked()
                                                && can_add
                                            {
                                                self.state.download.presets.push(
                                                    crate::download::DownloadPreset {
                                                        label: self
                                                            .preset_label_draft
                                                            .trim()
                                                            .to_string(),
                                                        path: self
                                                            .preset_path_draft
                                                            .trim()
                                                            .to_string(),
                                                    },
                                                );
                                                self.preset_label_draft.clear();
                                                self.preset_path_draft.clear();
                                                changed = true;
                                            }
                                        });
                                        ui.add_space(12.0);

                                        if ui
                                            .checkbox(
                                                &mut self.state.download.aria2_enabled,
                                                "改为推送到本机外部 aria2 RPC（需自行启动 aria2c）",
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                        if self.state.download.aria2_enabled {
                                            ui.add_space(6.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("RPC 地址:")
                                                        .font(prop(12.0))
                                                        .color(t.fg_muted),
                                                );
                                                if ui
                                                    .add(
                                                        TextEdit::singleline(
                                                            &mut self.state.download.aria2_rpc_url,
                                                        )
                                                        .desired_width(220.0),
                                                    )
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                                ui.label(
                                                    RichText::new("Secret:")
                                                        .font(prop(12.0))
                                                        .color(t.fg_muted),
                                                );
                                                if ui
                                                    .add(
                                                        TextEdit::singleline(
                                                            &mut self.state.download.aria2_secret,
                                                        )
                                                        .password(true)
                                                        .desired_width(100.0),
                                                    )
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            });
                                        }
                                    }
                                    SettingsTab::Storage => {
                                        ui.label(
                                            RichText::new("缓存与工作区")
                                                .font(bold(15.0))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(10.0);
                                        let db_mb = crate::cache::Store::db_size_bytes() as f32
                                            / (1024.0 * 1024.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "当前账号：{}\n本地 SQLite 缓存体积：{db_mb:.2} MB",
                                                if self.login.is_empty() {
                                                    "未登录"
                                                } else {
                                                    &self.login
                                                }
                                            ))
                                            .font(prop(12.5))
                                            .color(t.fg_muted),
                                        );
                                        ui.add_space(12.0);
                                        ui.horizontal(|ui| {
                                            if primer_button(ui, "清空翻译缓存", t, false)
                                                .clicked()
                                            {
                                                want_clear = true;
                                            }
                                            if primer_button(ui, "重置内置工作区", t, false)
                                                .clicked()
                                            {
                                                want_reset_ws = true;
                                            }
                                        });
                                    }
                                });
                        },
                    );
                });

                ui.add_space(10.0);
                let y = ui.cursor().top();
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    y,
                    Stroke::new(1.0, t.border_muted),
                );
                ui.add_space(8.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primer_button(ui, crate::i18n::tr(self.ui_lang, "关闭"), t, false)
                        .clicked()
                    {
                        want_close = true;
                    }
                });
            });

        if let Some(sc) = next_scale {
            self.state.ui_scale = Some(sc);
            ctx.set_zoom_factor(sc);
            changed = true;
        }
        if changed {
            crate::state::save(&self.state);
        }
        if want_toggle_theme {
            self.toggle_theme();
        }
        if want_save_profile {
            self.request_save_profile();
        }
        if want_test {
            self.request_translate_test();
        }
        if want_clear {
            self.clear_translations();
        }
        if want_reset_ws {
            self.state.layout.reset_builtins();
            crate::state::save(&self.state);
            self.status = "已重置内置工作区".to_string();
        }
        if let Some((target, initial)) = want_pick_dir {
            self.spawn_folder_pick(target, initial);
        }
        if want_refresh_orgs {
            self.request_orgs();
        }
        if let Some(org_login) = want_open_org {
            self.translate_modal_open = false;
            self.open_org(&org_login);
        }
        if want_close {
            self.translate_modal_open = false;
        }
    }

    fn download_modal(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.download_modal_open {
            return;
        }
        let Some((fname, url, size, plat)) = self.download_pending.clone() else {
            self.download_modal_open = false;
            return;
        };

        modal_backdrop(ctx);

        let mut want_close = false;
        let mut want_start = false;
        let mut want_open_settings = false;
        let mut want_browse = false;

        egui::Window::new("下载发布文件")
            .id(egui::Id::unique("download_modal"))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .fixed_size(vec2(520.0, 0.0))
            .frame(
                Frame::new()
                    .fill(t.bg_overlay)
                    .stroke(Stroke::new(1.0, t.border_default))
                    .corner_radius(10)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .title_bar(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("下载发布文件")
                            .font(bold(16.0))
                            .color(t.fg_default),
                    );
                    ui.add_space(6.0);
                    let p_lbl = plat.short_label();
                    let pw = md::text_width(ui.painter(), p_lbl, &prop(11.0)) + 14.0;
                    let (pr, _) = ui.allocate_exact_size(vec2(pw, 20.0), Sense::hover());
                    let pp = ui.painter_at(pr);
                    pp.rect_filled(pr, CornerRadius::same(10), t.accent_muted);
                    pp.text(pr.center(), Align2::CENTER_CENTER, p_lbl, prop(11.0), t.accent_fg);
                });
                ui.add_space(10.0);

                Frame::new()
                    .fill(t.bg_muted)
                    .stroke(Stroke::new(1.0, t.border_muted))
                    .corner_radius(6)
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&fname).font(bold(13.5)).color(t.fg_default),
                            )
                            .selectable(true)
                            .wrap(),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(format!("文件大小：{}", format_bytes(size)))
                                .font(prop(12.0))
                                .color(t.fg_muted),
                        )
                        .on_hover_text(&url);
                    });

                ui.add_space(12.0);
                ui.label(
                    RichText::new("保存到目录")
                        .font(bold(12.5))
                        .color(t.fg_default),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.download_dir_draft)
                            .desired_width(400.0),
                    );
                    if compact_button(ui, "浏览…", t, false).clicked() {
                        want_browse = true;
                    }
                });

                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("快速预设：")
                            .font(prop(11.5))
                            .color(t.fg_muted),
                    );
                    let def_dir = self.state.download.default_dir.clone();
                    if chip_button(ui, "默认目录", self.download_dir_draft == def_dir, t)
                        .on_hover_text(&def_dir)
                        .clicked()
                    {
                        self.download_dir_draft = def_dir;
                    }
                    for p in &self.state.download.presets {
                        if chip_button(ui, &p.label, self.download_dir_draft == p.path, t)
                            .on_hover_text(&p.path)
                            .clicked()
                        {
                            self.download_dir_draft = p.path.clone();
                        }
                    }
                });

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let mode_txt = if self.state.download.aria2_enabled {
                        format!("下载方式：推送到本机 aria2（{}）", self.state.download.aria2_rpc_url)
                    } else {
                        format!(
                            "下载方式：内置纯 Rust 多线程分片（{} 线程）",
                            self.state.download.threads.clamp(1, 16)
                        )
                    };
                    ui.label(RichText::new(mode_txt).font(prop(11.5)).color(t.fg_subtle));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if compact_button(ui, "下载设置…", t, false).clicked() {
                            want_open_settings = true;
                        }
                    });
                });

                ui.add_space(12.0);
                let y = ui.cursor().top();
                ui.painter().hline(
                    ui.available_rect_before_wrap().x_range(),
                    y,
                    Stroke::new(1.0, t.border_muted),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if compact_button(ui, "浏览器下载", t, false).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                        want_close = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primer_button(ui, "下一步", t, true).clicked() {
                            want_start = true;
                        }
                        if primer_button(ui, "取消", t, false).clicked() {
                            want_close = true;
                        }
                    });
                });
            });

        if want_browse {
            let init = self.download_dir_draft.clone();
            self.spawn_folder_pick(FolderPickTarget::DownloadModal, init);
        }
        if want_open_settings {
            self.download_modal_open = false;
            self.translate_modal_open = true;
            self.settings_tab = SettingsTab::Download;
        }
        if want_start {
            let dir = self.download_dir_draft.clone();
            self.downloads
                .start(ctx, url, fname.clone(), &dir, size, &self.state.download);
            self.status = format!("开始下载：{fname}");
            self.download_modal_open = false;
        } else if want_close {
            self.download_modal_open = false;
        }
    }

    fn new_issue_modal(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.new_issue_open {
            return;
        }
        modal_backdrop(ctx);
        let repo_name = self
            .selected_repo
            .and_then(|i| self.repos.get(i))
            .map(|r| r.name_with_owner.clone())
            .unwrap_or_default();
        let mut want_submit = false;
        let mut want_cancel = false;

        let win_frame = Frame::new()
            .fill(t.bg_overlay)
            .stroke(Stroke::new(1.0, t.border_default))
            .corner_radius(10)
            .inner_margin(Margin::symmetric(20, 16));

        egui::Window::new("新建 Issue")
            .collapsible(false)
            .resizable(true)
            .frame(win_frame)
            .default_width(520.0)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(format!("目标仓库：{repo_name}"))
                        .font(prop(12.0))
                        .color(t.fg_muted),
                );
                ui.add_space(8.0);
                ui.add(
                    TextEdit::singleline(&mut self.new_issue_title)
                        .hint_text("Issue 标题（必填）")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if chip_button(ui, "编辑", !self.new_issue_preview, t).clicked() {
                        self.new_issue_preview = false;
                    }
                    if chip_button(ui, "预览", self.new_issue_preview, t).clicked() {
                        self.new_issue_preview = true;
                    }
                });
                ui.add_space(6.0);
                if self.new_issue_preview {
                    ScrollArea::vertical()
                        .id_salt("new_issue_preview_scroll")
                        .max_height(200.0)
                        .show(ui, |ui| {
                            if self.new_issue_body.trim().is_empty() {
                                ui.label(
                                    RichText::new("（暂无正文）")
                                        .font(prop(12.5))
                                        .color(t.fg_subtle),
                                );
                            } else {
                                md::render(ui, &self.new_issue_body, t);
                            }
                        });
                } else {
                    ui.add(
                        TextEdit::multiline(&mut self.new_issue_body)
                            .desired_rows(6)
                            .desired_width(f32::INFINITY)
                            .hint_text("描述问题或需求（支持 Markdown，可选）"),
                    );
                }
                if let Some(err) = &self.new_issue_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).font(prop(12.0)).color(t.danger));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    let can_submit = !self.new_issue_title.trim().is_empty()
                        && !self.new_issue_submitting
                        && !repo_name.is_empty();
                    let btn_lbl = if self.new_issue_submitting {
                        "提交中…"
                    } else {
                        "提交创建"
                    };
                    if primer_button(ui, btn_lbl, t, can_submit).clicked() && can_submit {
                        want_submit = true;
                    }
                    if primer_button(ui, "取消", t, false).clicked() {
                        want_cancel = true;
                    }
                });
            });

        if want_submit {
            self.request_create_issue();
        } else if want_cancel {
            self.new_issue_open = false;
            self.new_issue_error = None;
        }
    }

    fn sync_window_state(&mut self) {
        if self.shot.is_some() || self.last_win_save.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_win_save = Instant::now();
        let (inner, outer, maximized, minimized) = self.ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.inner_rect,
                vp.outer_rect,
                vp.maximized,
                vp.minimized.unwrap_or(false),
            )
        });
        if minimized {
            return;
        }
        let mut changed = false;
        if let Some(m) = maximized {
            if self.state.maximized != Some(m) {
                self.state.maximized = Some(m);
                changed = true;
            }
        }
        if maximized != Some(true) {
            if let Some(r) = inner {
                let (w, h) = (r.width(), r.height());
                if w >= 640.0 && h >= 420.0 {
                    let prev = self.state.win_size.unwrap_or([0.0, 0.0]);
                    if (prev[0] - w).abs() > 2.0 || (prev[1] - h).abs() > 2.0 {
                        self.state.win_size = Some([w, h]);
                        changed = true;
                    }
                }
            }
            if let Some(r) = outer {
                let (x, y) = (r.min.x, r.min.y);
                if x >= -500.0 && y >= -500.0 {
                    let prev = self.state.win_pos.unwrap_or([f32::NEG_INFINITY, f32::NEG_INFINITY]);
                    if (prev[0] - x).abs() > 2.0 || (prev[1] - y).abs() > 2.0 {
                        self.state.win_pos = Some([x, y]);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            crate::state::save(&self.state);
        }
    }

    fn status_bar(&mut self, ui: &mut Ui, t: &Theme) {
        egui::Panel::bottom("status")
            .exact_size(28.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.bg_muted).inner_margin(Margin::symmetric(14, 4)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let color = if self.repos_error.is_some()
                        || self.items_error.is_some()
                        || self.detail_error.is_some()
                    {
                        t.danger
                    } else {
                        t.fg_muted
                    };
                    ui.label(RichText::new(&self.status).font(prop(12.0)).color(color));

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("GraphQL · 一屏一次请求")
                                .font(prop(12.0))
                                .color(t.fg_subtle),
                        );
                        if !self.login.is_empty() {
                            ui.label(
                                RichText::new(&self.login)
                                    .font(prop(12.0))
                                    .color(t.fg_muted),
                            );
                        }
                        if self.downloads.has_active() {
                            let active_cnt = self
                                .downloads
                                .tasks
                                .iter()
                                .filter(|x| {
                                    matches!(
                                        x.snapshot().3,
                                        crate::download::DownloadStatus::Starting
                                            | crate::download::DownloadStatus::Running
                                    )
                                })
                                .count();
                            let pct = self
                                .downloads
                                .tasks
                                .iter()
                                .find_map(|x| {
                                    let (dl, tot, _, st, _) = x.snapshot();
                                    if matches!(
                                        st,
                                        crate::download::DownloadStatus::Starting
                                            | crate::download::DownloadStatus::Running
                                    ) {
                                        Some(if tot > 0 {
                                            (dl as f32 / tot as f32 * 100.0).min(100.0) as u32
                                        } else {
                                            0
                                        })
                                    } else {
                                        None
                                    }
                                })
                                .unwrap_or(0);
                            if compact_button(
                                ui,
                                &format!("下载中 ({active_cnt}) · {pct}%"),
                                t,
                                false,
                            )
                            .clicked()
                            {
                                self.detail_view = DetailView::Releases;
                                self.state
                                    .layout
                                    .current_root_mut()
                                    .ensure_panel_focused(crate::dock::PanelKind::Detail);
                            }
                        }
                    });
                });
            });
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(self.theme.bg_default).to_array()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame_count = self.frame_count.saturating_add(1);
        if !self.first_frame_done {
            self.first_frame_done = true;
            crate::timing::mark("首帧 ui() 开始");
            if !self.repos.is_empty() {
                crate::timing::mark("首帧已呈现缓存内容（可用）");
            }
        }
        if self.cloaked {
            if self.frame_count == 1 {
                self.ctx.request_repaint();
            } else {
                self.win.set_cloak(false);
                self.cloaked = false;
                crate::timing::mark("窗口已解除防闪白隐身");
            }
        }
        self.drain();
        self.images.poll(&self.ctx);
        self.sync_window_state();
        self.maybe_shoot();

        // 兜底重绘：后台线程已通过 ctx_slot 主动唤醒，这里仅作低频保险
        if self.repos_loading
            || self.items_loading
            || self.items_loading_more
            || self.detail_loading
            || self.pr_files_loading
            || self.notif_loading
            || self.search_loading
            || self.comment_submitting
            || self.state_submitting
            || self.new_issue_submitting
            || self.repo_labels_loading
            || self.label_submitting
            || self.repo_home_loading
            || self.code_loading
            || self.profile_loading
            || self.stars_loading
            || self.gists_loading
            || self.orgs_loading
            || self.org_detail_loading
            || self.profile_saving
            || self.branches_loading
            || self.releases_loading
            || self.downloads.has_active()
        {
            self.ctx
                .request_repaint_after(Duration::from_millis(150));
        }

        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.focus_jump = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.workspace_menu_open {
                self.workspace_menu_open = false;
            } else if self.branch_menu_open {
                self.branch_menu_open = false;
            } else if self.workspace_save_open {
                self.workspace_save_open = false;
            } else if self.profile_menu_open {
                self.profile_menu_open = false;
            } else if self.download_modal_open {
                self.download_modal_open = false;
            } else if self.translate_modal_open {
                self.translate_modal_open = false;
            } else if self.new_issue_open {
                self.new_issue_open = false;
                self.new_issue_error = None;
            } else if self.label_editor_open {
                self.label_editor_open = false;
                self.label_error = None;
            } else {
                self.close_detail();
            }
        }
        if ui.input(|i| {
            i.key_pressed(egui::Key::F5)
                || (i.modifiers.command && i.key_pressed(egui::Key::R))
        }) {
            self.refresh_all();
            self.request_notifications();
        }
        if !ui.ctx().egui_wants_keyboard_input() {
            let (down, up, open_b, copy_l) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::J) || i.key_pressed(egui::Key::ArrowDown),
                    i.key_pressed(egui::Key::K) || i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::O),
                    i.key_pressed(egui::Key::C),
                )
            });
            if down {
                self.step_selection(1);
            } else if up {
                self.step_selection(-1);
            }
            if open_b {
                if let Some(url) = self.current_item_url() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            }
            if copy_l {
                if let Some(url) = self.current_item_url() {
                    ui.ctx().copy_text(url);
                    self.status = "已复制链接到剪贴板".to_string();
                }
            }
        }

        let t = self.theme.clone();
        ui.painter().rect_filled(ui.max_rect(), 0.0, t.bg_default);

        self.header(ui, &t);
        self.status_bar(ui, &t);

        let mut root = self.state.layout.current_root().clone();
        let mut dock_changed = false;
        let prev_selected = self.selected_item;
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let rect = ui.available_rect_before_wrap();
            let mut runtime = std::mem::take(&mut self.dock_runtime);
            dock_changed = crate::dock::render_dock(
                ui,
                &mut root,
                &mut runtime,
                &t,
                self.ui_lang,
                rect,
                &mut |ui, kind| match kind {
                    crate::dock::PanelKind::Repos => self.sidebar(ui, &t),
                    crate::dock::PanelKind::Items => self.main_panel(ui, &t),
                    crate::dock::PanelKind::Detail => self.detail_panel(ui, &t),
                    crate::dock::PanelKind::Notifications => self.notifications_panel(ui, &t),
                    crate::dock::PanelKind::Search => self.search_panel(ui, &t),
                    crate::dock::PanelKind::Profile => self.profile_panel(ui, &t),
                },
            );
            self.dock_runtime = runtime;
        });
        // 如果点击列表条目新选中了详情，自动确保详情面板聚焦
        if self.selected_item != prev_selected && self.selected_item.is_some() {
            root.ensure_panel_focused(crate::dock::PanelKind::Detail);
            dock_changed = true;
        }
        if self.state.layout.current_root().count_panels() == root.count_panels() || dock_changed {
            *self.state.layout.current_root_mut() = root;
        }
        if dock_changed {
            crate::state::save(&self.state);
        }

        self.new_issue_modal(ui.ctx(), &t);
        self.translate_modal(ui.ctx(), &t);
        self.download_modal(ui.ctx(), &t);
        self.workspace_save_modal(ui.ctx(), &t);
        self.workspace_menu(ui.ctx(), &t);
        self.branch_menu(ui.ctx(), &t);
        self.profile_menu(ui.ctx(), &t);
    }
}

// ---------- 绘制部件 ----------

fn empty_state(ui: &mut Ui, t: &Theme, title: &str, sub: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.32);
        ui.label(RichText::new(title).font(bold(16.0)).color(t.fg_muted));
        ui.add_space(4.0);
        ui.label(RichText::new(sub).font(prop(13.0)).color(t.fg_subtle));
    });
}

fn primer_button(ui: &mut Ui, label: &str, t: &Theme, primary: bool) -> egui::Response {
    primer_button_icon(ui, label, None, t, primary)
}

type IconFn = fn(&Painter, Pos2, f32, Color32);

fn primer_button_icon(
    ui: &mut Ui,
    label: &str,
    icon: Option<IconFn>,
    t: &Theme,
    primary: bool,
) -> egui::Response {
    let font = prop(13.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let size = vec2(galley.size().x + 26.0 + icon_w, 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter_at(rect);

    let down = resp.is_pointer_button_down_on();
    let (bg, fg, border) = if primary {
        let bg = if down {
            t.btn_primary_bg_active
        } else if resp.hovered() {
            t.btn_primary_bg_hover
        } else {
            t.btn_primary_bg
        };
        (bg, t.btn_primary_fg, bg)
    } else {
        let bg = if down {
            t.btn_bg_active
        } else if resp.hovered() {
            t.btn_bg_hover
        } else {
            t.btn_bg
        };
        (bg, t.btn_fg, t.border_default)
    };

    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, border), StrokeKind::Inside);

    let content_w = galley.size().x + icon_w;
    let x0 = rect.center().x - content_w / 2.0;
    if let Some(f) = icon {
        f(&p, pos2(x0 + 7.0, rect.center().y), 6.5, fg);
    }
    // 用 text 而不是 galley：galley 在测量时已经烘焙了白色，深色/浅色下会看不见
    p.text(
        pos2(x0 + icon_w, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        fg,
    );
    resp
}

fn chip_button(ui: &mut Ui, label: &str, selected: bool, t: &Theme) -> egui::Response {
    let font = prop(12.5);
    let tw = md::text_width(ui.painter(), label, &font);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 24.0, 28.0), Sense::click());
    let p = ui.painter_at(rect);

    let bg = if selected {
        t.accent_muted
    } else if resp.hovered() {
        t.btn_bg_hover
    } else {
        t.btn_bg
    };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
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
        font,
        if selected { t.fg_default } else { t.fg_muted },
    );
    resp
}

fn compact_button(ui: &mut Ui, label: &str, t: &Theme, primary: bool) -> egui::Response {
    let font = prop(12.0);
    let tw = md::text_width(ui.painter(), label, &font);
    let (rect, resp) = ui.allocate_exact_size(vec2(tw + 16.0, 26.0), Sense::click());
    let p = ui.painter_at(rect);
    let down = resp.is_pointer_button_down_on();
    let (bg, fg, border) = if primary {
        let bg = if down {
            t.btn_primary_bg_active
        } else if resp.hovered() {
            t.btn_primary_bg_hover
        } else {
            t.btn_primary_bg
        };
        (bg, t.btn_primary_fg, bg)
    } else {
        let bg = if down {
            t.btn_bg_active
        } else if resp.hovered() {
            t.btn_bg_hover
        } else {
            t.btn_bg
        };
        (bg, t.btn_fg, t.border_default)
    };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, border), StrokeKind::Inside);
    p.text(rect.center(), Align2::CENTER_CENTER, label, font, fg);
    resp
}

fn load_texture_from_bytes(
    ctx: &egui::Context,
    name: &str,
    bytes: &[u8],
) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img);
    Some(ctx.load_texture(name, color_img, egui::TextureOptions::LINEAR))
}

fn modal_backdrop(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("modal_backdrop"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(120));
        });
}

fn icon_tex_button(
    ui: &mut Ui,
    tex: Option<&egui::TextureHandle>,
    fallback: IconFn,
    tooltip: &str,
    t: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
    let p = ui.painter_at(rect);
    let bg = if resp.hovered() { t.btn_bg_hover } else { t.btn_bg };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(
        rect,
        CornerRadius::same(6),
        Stroke::new(1.0, t.border_default),
        StrokeKind::Inside,
    );
    let fg = if resp.hovered() { t.fg_default } else { t.fg_muted };
    if let Some(tx) = tex {
        let icon_rect = Rect::from_center_size(rect.center(), vec2(15.0, 15.0));
        egui::Image::new((tx.id(), vec2(15.0, 15.0)))
            .tint(fg)
            .paint_at(ui, icon_rect);
    } else {
        fallback(&p, rect.center(), 7.5, fg);
    }
    resp.on_hover_text(tooltip)
}

fn icon_button(
    ui: &mut Ui,
    icon: IconFn,
    selected: bool,
    badge_dot: bool,
    tooltip: &str,
    t: &Theme,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 28.0), Sense::click());
    let p = ui.painter_at(rect);
    let bg = if selected {
        t.accent_muted
    } else if resp.hovered() {
        t.btn_bg_hover
    } else {
        t.btn_bg
    };
    let border = if selected {
        t.accent_emphasis
    } else {
        t.border_default
    };
    p.rect_filled(rect, CornerRadius::same(6), bg);
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, border), StrokeKind::Inside);
    let fg = if selected || resp.hovered() {
        t.fg_default
    } else {
        t.fg_muted
    };
    icon(&p, rect.center(), 7.5, fg);
    if badge_dot {
        p.circle_filled(
            pos2(rect.right() - 5.5, rect.top() + 5.5),
            3.2,
            t.accent_emphasis,
        );
    }
    resp.on_hover_text(tooltip)
}

fn tab_button(
    ui: &mut Ui,
    icon: Option<IconFn>,
    label: &str,
    count: Option<u64>,
    selected: bool,
    t: &Theme,
) -> egui::Response {
    let font = prop(14.0);
    let tw = md::text_width(ui.painter(), label, &font);
    let cf = prop(11.5);
    let (count_txt, cw_total) = match count {
        Some(n) => {
            let s = n.to_string();
            let cw = md::text_width(ui.painter(), &s, &cf);
            (Some(s), 8.0 + cw + 14.0)
        }
        None => (None, 0.0),
    };
    let icon_w = if icon.is_some() { 20.0 } else { 0.0 };
    let w = icon_w + tw + cw_total + 16.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    let p = ui.painter_at(rect);

    if resp.hovered() && !selected {
        p.rect_filled(
            rect.shrink2(vec2(2.0, 5.0)),
            CornerRadius::same(6),
            t.btn_bg_hover,
        );
    }

    let color = if selected || resp.hovered() {
        t.fg_default
    } else {
        t.fg_muted
    };
    if let Some(f) = icon {
        f(&p, pos2(rect.min.x + 15.0, rect.min.y + 18.0), 6.8, color);
    }
    p.text(
        rect.min + vec2(8.0 + icon_w, 9.0),
        Align2::LEFT_TOP,
        label,
        font,
        color,
    );

    if let Some(txt) = count_txt {
        let cw = md::text_width(&p, &txt, &cf);
        let pill = Rect::from_min_size(
            rect.min + vec2(8.0 + icon_w + tw + 8.0, 10.0),
            vec2(cw + 14.0, 18.0),
        );
        p.rect_filled(pill, CornerRadius::same(9), t.bg_neutral_muted);
        p.text(pill.center(), Align2::CENTER_CENTER, txt, cf, t.fg_muted);
    }

    if selected {
        p.rect_filled(
            Rect::from_min_size(pos2(rect.min.x + 8.0, rect.bottom() - 2.0), vec2(w - 16.0, 2.0)),
            0.0,
            t.accent_emphasis,
        );
    }
    resp
}

fn draw_pill(p: &Painter, pos: Pos2, label: &Label, t: &Theme) -> f32 {
    let font = prop(11.5);
    let tw = md::text_width(p, &label.name, &font);
    let w = tw + 14.0;
    let rect = Rect::from_min_size(pos, vec2(w, 18.0));
    let (bg, border, text) = t.label_colors(&label.color);
    p.rect_filled(rect, CornerRadius::same(9), bg);
    p.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, border), StrokeKind::Middle);
    p.text(rect.min + vec2(7.0, 2.0), Align2::LEFT_TOP, &label.name, font, text);
    w
}

fn avatar(p: &Painter, c: Pos2, r: f32, login: &str, t: &Theme) {
    p.circle_filled(c, r, t.bg_emphasis);
    let ch = login
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    p.text(c, Align2::CENTER_CENTER, ch, bold(r * 0.95), t.fg_on_emphasis);
}

fn draw_state_icon(p: &Painter, c: Pos2, r: f32, kind: ItemKind, state: State, t: &Theme) {
    match (kind, state) {
        (ItemKind::Issue, State::Open) => icons::issue_open(p, c, r, t.open),
        (ItemKind::Issue, _) => icons::issue_closed(p, c, r, t.closed),
        (ItemKind::PullRequest, State::Open) => icons::pr_open(p, c, r, t.open),
        (ItemKind::PullRequest, State::Merged) => icons::pr_merged(p, c, r, t.done),
        (ItemKind::PullRequest, State::Draft) => icons::pr_draft(p, c, r, t.draft),
        (ItemKind::PullRequest, State::Closed) => icons::pr_open(p, c, r, t.closed),
    }
}

fn draw_repo_row(
    ui: &mut Ui,
    repo: &Repo,
    selected: bool,
    tr_name: Option<&str>,
    bilingual: bool,
    t: &Theme,
    lang: crate::i18n::UiLang,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), REPO_ROW_H), Sense::click());
    let p = ui.painter_at(rect);

    if selected {
        p.rect_filled(rect, 0.0, t.accent_muted);
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(2.0, rect.height())),
            0.0,
            t.accent_emphasis,
        );
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, t.btn_bg_hover);
    }

    let ic = rect.min + vec2(20.0, 17.0);
    if repo.is_private {
        icons::lock(&p, ic, 6.5, t.fg_muted);
    } else {
        icons::repo(&p, ic, 6.5, t.fg_muted);
    }

    let name_font: FontId = if selected { bold(13.5) } else { prop(13.5) };
    let display_name = match tr_name {
        Some(tr) if bilingual => format!("{} ({tr})", repo.name_with_owner),
        Some(tr) => format!("{}/{tr}", repo.owner),
        None => repo.name_with_owner.clone(),
    };
    md::draw_text(
        &p,
        pos2(rect.min.x + 36.0, rect.min.y + 8.0),
        &display_name,
        &name_font,
        t.fg_default,
        rect.width() - 36.0 - 56.0,
    );

    let rel = crate::model::rel_time_l(&repo.updated_at, lang);
    let meta = format!(
        "{}{} issue · {} PR{}",
        repo.lang
            .as_ref()
            .map(|(n, _)| format!("{n} · "))
            .unwrap_or_default(),
        repo.open_issues,
        repo.open_prs,
        if rel.is_empty() {
            String::new()
        } else {
            format!(" · {rel}")
        }
    );
    md::draw_text(
        &p,
        pos2(rect.min.x + 36.0, rect.min.y + 28.0),
        &meta,
        &prop(11.5),
        t.fg_muted,
        rect.width() - 36.0 - 16.0,
    );

    // star
    let st = repo.stars.to_string();
    let f = prop(11.5);
    let tw = md::text_width(&p, &st, &f);
    p.text(
        pos2(rect.right() - 14.0 - tw, rect.min.y + 9.0),
        Align2::LEFT_TOP,
        st,
        f,
        t.fg_muted,
    );
    icons::star(
        &p,
        pos2(rect.right() - 14.0 - tw - 10.0, rect.min.y + 15.5),
        5.5,
        t.fg_muted,
    );

    if !repo.description.is_empty() {
        return resp.on_hover_text(repo.description.clone());
    }
    resp
}

fn draw_item_row(
    ui: &mut Ui,
    item: &Item,
    selected: bool,
    tr_title: Option<&str>,
    t: &Theme,
    lang: crate::i18n::UiLang,
) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), ITEM_ROW_H), Sense::click());
    let p = ui.painter_at(rect);

    if selected {
        p.rect_filled(rect, 0.0, t.accent_muted);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, t.btn_bg_hover);
    }
    p.hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(1.0, t.border_muted),
    );

    draw_state_icon(
        &p,
        rect.min + vec2(22.0, 21.0),
        8.0,
        item.kind,
        item.state,
        t,
    );

    let x0 = rect.min.x + 44.0;
    let right_reserve: f32 = if item.comment_count > 0 { 70.0 } else { 18.0 };
    let limit = rect.right() - right_reserve;

    // 标题 + 标签
    let title_font = bold(14.0);
    let shown_title = tr_title.unwrap_or(&item.title);
    let tw = md::draw_text(
        &p,
        pos2(x0, rect.min.y + 9.0),
        shown_title,
        &title_font,
        t.fg_default,
        (limit - x0).max(40.0),
    );
    let mut x = x0 + tw + 8.0;
    for l in &item.labels {
        let w = md::text_width(&p, &l.name, &prop(11.5)) + 14.0;
        if x + w > limit {
            break;
        }
        draw_pill(&p, pos2(x, rect.min.y + 10.0), l, t);
        x += w + 6.0;
    }

    // 元信息
    let meta = format!(
        "#{} · {} · {}",
        item.number,
        crate::model::rel_time_l(&item.updated_at, lang),
        item.author
    );
    md::draw_text(
        &p,
        pos2(x0, rect.min.y + 33.0),
        &meta,
        &prop(12.0),
        t.fg_muted,
        (limit - x0).max(40.0),
    );

    if item.comment_count > 0 {
        let txt = item.comment_count.to_string();
        let f = prop(12.0);
        let tw = md::text_width(&p, &txt, &f);
        let x = rect.right() - 16.0 - tw;
        p.text(pos2(x, rect.min.y + 12.0), Align2::LEFT_TOP, txt, f, t.fg_muted);
        icons::comment(&p, pos2(x - 12.0, rect.min.y + 19.0), 6.5, t.fg_muted);
    }

    resp
}

#[allow(clippy::too_many_arguments)]
fn draw_profile_sidebar(
    ui: &mut Ui,
    p: &UserProfile,
    orgs: &[OrgItem],
    avatar_tex: Option<&egui::TextureHandle>,
    images: &mut crate::img::ImageStore,
    avatar_sz: f32,
    t: &Theme,
    open_edit_settings: &mut bool,
    want_open_org: &mut Option<String>,
) {
    let (r, _) = ui.allocate_exact_size(vec2(avatar_sz, avatar_sz), Sense::hover());
    if let Some(tex) = avatar_tex {
        egui::Image::new((tex.id(), vec2(avatar_sz, avatar_sz)))
            .corner_radius(CornerRadius::same((avatar_sz * 0.5) as u8))
            .paint_at(ui, r);
        ui.painter().circle_stroke(
            r.center(),
            avatar_sz * 0.5,
            Stroke::new(1.5, t.border_default),
        );
    } else {
        avatar(&ui.painter_at(r), r.center(), avatar_sz * 0.5, &p.login, t);
    }

    ui.add_space(10.0);
    if !p.name.trim().is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(&p.name).font(bold(18.0)).color(t.fg_default),
            )
            .selectable(true)
            .wrap(),
        );
    }
    ui.add(
        egui::Label::new(
            RichText::new(&p.login).font(prop(14.0)).color(t.fg_muted),
        )
        .selectable(true),
    );
    ui.add_space(10.0);
    if ui
        .add_sized(
            [ui.available_width().min(228.0), 30.0],
            egui::Button::new(RichText::new("编辑个人资料").font(prop(12.5)).color(t.fg_default))
                .fill(t.btn_bg)
                .stroke(Stroke::new(1.0, t.border_default))
                .corner_radius(6),
        )
        .clicked()
    {
        *open_edit_settings = true;
    }

    if !p.bio.trim().is_empty() {
        ui.add_space(10.0);
        ui.add(
            egui::Label::new(RichText::new(&p.bio).font(prop(13.0)).color(t.fg_default))
                .selectable(true)
                .wrap(),
        );
    }

    ui.add_space(8.0);
    ui.label(
        RichText::new(format!("{} 粉丝 · {} 关注", p.followers, p.following))
            .font(prop(12.0))
            .color(t.fg_muted),
    );

    if !p.company.is_empty() {
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(format!("公司：{}", p.company))
                    .font(prop(12.0))
                    .color(t.fg_muted),
            )
            .selectable(true)
            .wrap(),
        );
    }
    if !p.location.is_empty() {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(format!("地点：{}", p.location))
                    .font(prop(12.0))
                    .color(t.fg_muted),
            )
            .selectable(true)
            .wrap(),
        );
    }
    if !p.website_url.is_empty() {
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(
                RichText::new(format!("网站：{}", p.website_url))
                    .font(prop(12.0))
                    .color(t.accent_fg),
            )
            .selectable(true)
            .wrap(),
        );
    }

    ui.add_space(14.0);
    let y = ui.cursor().top();
    ui.painter().hline(
        ui.available_rect_before_wrap().x_range(),
        y,
        Stroke::new(1.0, t.border_muted),
    );
    ui.add_space(10.0);

    ui.label(RichText::new("组织").font(bold(13.5)).color(t.fg_default));
    ui.add_space(6.0);
    if orgs.is_empty() {
        ui.label(
            RichText::new("暂无公开组织")
                .font(prop(12.0))
                .color(t.fg_subtle),
        );
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for o in orgs {
                let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
                if !o.avatar_url.is_empty() {
                    if let crate::img::ImgRef::Ready { tex, .. } =
                        images.get_or_load(ui.ctx(), &o.avatar_url)
                    {
                        egui::Image::new((tex.id(), vec2(32.0, 32.0)))
                            .corner_radius(CornerRadius::same(6))
                            .paint_at(ui, rect);
                    } else {
                        avatar(&ui.painter_at(rect), rect.center(), 16.0, &o.login, t);
                    }
                } else {
                    avatar(&ui.painter_at(rect), rect.center(), 16.0, &o.login, t);
                }
                if resp.hovered() {
                    ui.painter().rect_stroke(
                        rect,
                        CornerRadius::same(6),
                        Stroke::new(1.5, t.accent_emphasis),
                        StrokeKind::Inside,
                    );
                }
                let tip = if o.description.is_empty() {
                    o.login.clone()
                } else {
                    format!("{}\n{}", o.login, o.description)
                };
                resp.clone().on_hover_text(tip);
                if resp.clicked() {
                    *want_open_org = Some(o.login.clone());
                }
            }
        });
    }
}

fn draw_profile_main(
    ui: &mut Ui,
    p: &UserProfile,
    t: &Theme,
    open_repo: &mut Option<String>,
) {
    // 1. 置顶 / 热门存储库
    let (section_title, list) = if !p.pinned.is_empty() {
        ("置顶存储库", &p.pinned)
    } else {
        ("热门存储库", &p.top_repos)
    };
    ui.label(
        RichText::new(section_title)
            .font(bold(14.0))
            .color(t.fg_default),
    );
    ui.add_space(8.0);
    if list.is_empty() {
        ui.label(
            RichText::new("（暂无公开存储库）")
                .font(prop(12.5))
                .color(t.fg_muted),
        );
    } else {
        let avail = ui.available_width();
        let two_cols = avail >= 520.0;
        if two_cols {
            let gap = 10.0;
            let col_w = ((avail - gap) * 0.5).floor();
            for pair in list.chunks(2) {
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        vec2(col_w, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(col_w);
                            draw_pinned_card(ui, &pair[0], None, col_w, t, open_repo);
                        },
                    );
                    ui.add_space(gap);
                    if pair.len() > 1 {
                        ui.allocate_ui_with_layout(
                            vec2(col_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(col_w);
                                draw_pinned_card(ui, &pair[1], None, col_w, t, open_repo);
                            },
                        );
                    }
                });
                ui.add_space(8.0);
            }
        } else {
            for r in list {
                draw_pinned_card(ui, r, None, avail, t, open_repo);
                ui.add_space(8.0);
            }
        }
    }

    ui.add_space(12.0);
    // 2. 去年共贡献了 N 项热力图
    draw_contrib_heatmap(ui, &p.contributions, t);

    ui.add_space(16.0);
    // 3. 贡献活动时间线
    draw_contrib_activity(ui, &p.contributions, t, open_repo);
}

fn draw_pinned_card(
    ui: &mut Ui,
    r: &PinnedRepo,
    updated_at: Option<&str>,
    width: f32,
    t: &Theme,
    open_repo: &mut Option<String>,
) {
    Frame::new()
        .fill(t.bg_default)
        .stroke(Stroke::new(1.0, t.border_default))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width((width - 26.0).max(120.0));
            ui.horizontal(|ui| {
                let short_name = r
                    .name_with_owner
                    .split('/')
                    .nth(1)
                    .unwrap_or(&r.name_with_owner);
                let resp = ui.add(
                    egui::Label::new(
                        RichText::new(short_name)
                            .font(bold(13.0))
                            .color(t.accent_fg),
                    )
                    .sense(Sense::click()),
                );
                if resp.hovered() {
                    ui.painter().rect_filled(
                        resp.rect.expand2(vec2(4.0, 1.5)),
                        CornerRadius::same(4),
                        t.accent_muted.linear_multiply(2.0),
                    );
                }
                if resp.clicked() {
                    *open_repo = Some(r.name_with_owner.clone());
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let vis = if r.is_private { "私有" } else { "公共" };
                    let (vr, _) = ui.allocate_exact_size(vec2(34.0, 18.0), Sense::hover());
                    let vp = ui.painter_at(vr);
                    vp.rect_stroke(
                        vr,
                        CornerRadius::same(9),
                        Stroke::new(1.0, t.border_default),
                        StrokeKind::Inside,
                    );
                    vp.text(
                        vr.center(),
                        Align2::CENTER_CENTER,
                        vis,
                        prop(10.5),
                        t.fg_muted,
                    );
                });
            });

            if !r.description.trim().is_empty() {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&r.description)
                            .font(prop(12.0))
                            .color(t.fg_muted),
                    )
                    .selectable(true)
                    .wrap(),
                );
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if let Some((lang_name, lang_col)) = &r.lang {
                    draw_lang_dot(ui, lang_name, lang_col, t);
                    ui.add_space(10.0);
                }
                if r.stars > 0 {
                    ui.label(
                        RichText::new(format!("★ {}", r.stars))
                            .font(prop(11.5))
                            .color(t.fg_muted),
                    );
                }
                if let Some(upd) = updated_at {
                    let rt = rel_time(upd);
                    if !rt.is_empty() {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("更新于 {rt}"))
                                    .font(prop(11.0))
                                    .color(t.fg_subtle),
                            );
                        });
                    }
                }
            });
        });
}

fn draw_lang_dot(ui: &mut Ui, name: &str, hex: &str, t: &Theme) {
    let col = if hex.is_empty() {
        t.fg_muted
    } else {
        crate::theme::hex(hex)
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
        ui.painter_at(r).circle_filled(r.center(), 4.5, col);
        ui.label(RichText::new(name).font(prop(11.5)).color(t.fg_muted));
    });
}

fn contrib_level_color(level: u8, mode: Mode) -> Color32 {
    match (mode, level) {
        (Mode::Dark, 0) => Color32::from_rgb(0x16, 0x1b, 0x22),
        (Mode::Dark, 1) => Color32::from_rgb(0x0e, 0x44, 0x29),
        (Mode::Dark, 2) => Color32::from_rgb(0x00, 0x6d, 0x32),
        (Mode::Dark, 3) => Color32::from_rgb(0x26, 0xa6, 0x41),
        (Mode::Dark, _) => Color32::from_rgb(0x39, 0xd3, 0x53),
        (Mode::Light, 0) => Color32::from_rgb(0xeb, 0xed, 0xf0),
        (Mode::Light, 1) => Color32::from_rgb(0x9b, 0xe9, 0xa8),
        (Mode::Light, 2) => Color32::from_rgb(0x40, 0xc4, 0x63),
        (Mode::Light, 3) => Color32::from_rgb(0x30, 0xa1, 0x4e),
        (Mode::Light, _) => Color32::from_rgb(0x21, 0x6e, 0x39),
    }
}

fn draw_contrib_heatmap(ui: &mut Ui, contrib: &ContributionSummary, t: &Theme) {
    ui.label(
        RichText::new(format!("去年共贡献了 {} 项", contrib.total))
            .font(bold(14.0))
            .color(t.fg_default),
    );
    ui.add_space(6.0);

    Frame::new()
        .fill(t.bg_default)
        .stroke(Stroke::new(1.0, t.border_default))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            let weeks = &contrib.weeks;
            if weeks.is_empty() {
                ui.label(
                    RichText::new("（暂无贡献日历数据）")
                        .font(prop(12.0))
                        .color(t.fg_muted),
                );
                return;
            }
            let num_weeks = weeks.len().max(1);
            let left_lbl_w = 24.0;
            let top_lbl_h = 16.0;
            let avail = (ui.available_width() - left_lbl_w - 6.0).max(200.0);
            let step = (avail / num_weeks as f32).clamp(6.0, 14.0);
            let cell = (step - 2.5).max(3.5);
            let grid_w = left_lbl_w + num_weeks as f32 * step;
            let grid_h = top_lbl_h + 7.0 * step;

            let (rect, _) = ui.allocate_exact_size(vec2(grid_w, grid_h), Sense::hover());
            let p = ui.painter_at(rect);

            // 星期标签（一 / 三 / 五）
            for (row, lbl) in [(1, "一"), (3, "三"), (5, "五")] {
                let y = rect.min.y + top_lbl_h + row as f32 * step + cell * 0.5;
                p.text(
                    pos2(rect.min.x, y),
                    Align2::LEFT_CENTER,
                    lbl,
                    prop(10.0),
                    t.fg_muted,
                );
            }

            let mut last_month = String::new();
            let mut hovered_tip: Option<(Rect, String)> = None;
            let pointer = ui.ctx().pointer_hover_pos();

            for (wi, week) in weeks.iter().enumerate() {
                let x = rect.min.x + left_lbl_w + wi as f32 * step;
                if let Some(first_day) = week.first() {
                    if first_day.date.len() >= 7 {
                        let ym = &first_day.date[0..7];
                        if ym != last_month {
                            last_month = ym.to_string();
                            let m_num: u32 = first_day.date[5..7].parse().unwrap_or(0);
                            if m_num > 0 {
                                p.text(
                                    pos2(x, rect.min.y + 7.0),
                                    Align2::LEFT_CENTER,
                                    format!("{m_num}月"),
                                    prop(10.0),
                                    t.fg_muted,
                                );
                            }
                        }
                    }
                }
                for (di, day) in week.iter().enumerate().take(7) {
                    let y = rect.min.y + top_lbl_h + di as f32 * step;
                    let cr = Rect::from_min_size(pos2(x, y), vec2(cell, cell));
                    p.rect_filled(
                        cr,
                        CornerRadius::same(2),
                        contrib_level_color(day.level, t.mode),
                    );
                    if let Some(pos) = pointer {
                        if cr.contains(pos) {
                            p.rect_stroke(
                                cr,
                                CornerRadius::same(2),
                                Stroke::new(1.0, t.fg_default),
                                StrokeKind::Inside,
                            );
                            hovered_tip = Some((
                                cr,
                                format!("{}：{} 次贡献", day.date, day.count),
                            ));
                        }
                    }
                }
            }

            if let Some((cr, tip)) = hovered_tip {
                ui.interact(
                    cr,
                    ui.scope_id().with(("contrib_cell", cr.min.x as i32, cr.min.y as i32)),
                    Sense::hover(),
                )
                .on_hover_text(tip);
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("多").font(prop(10.5)).color(t.fg_muted));
                    for lvl in (0..=4).rev() {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter_at(r).rect_filled(
                            r,
                            CornerRadius::same(2),
                            contrib_level_color(lvl, t.mode),
                        );
                    }
                    ui.label(RichText::new("少").font(prop(10.5)).color(t.fg_muted));
                });
            });
        });
}

fn draw_contrib_activity(
    ui: &mut Ui,
    contrib: &ContributionSummary,
    t: &Theme,
    open_repo: &mut Option<String>,
) {
    ui.label(
        RichText::new("贡献活动")
            .font(bold(14.0))
            .color(t.fg_default),
    );
    ui.add_space(8.0);

    if contrib.commits_by_repo.is_empty() && contrib.created_repos.is_empty() {
        ui.label(
            RichText::new("近期暂无公开仓库活动记录")
                .font(prop(12.5))
                .color(t.fg_muted),
        );
        return;
    }

    let max_commits = contrib
        .commits_by_repo
        .iter()
        .map(|c| c.count)
        .max()
        .unwrap_or(1)
        .max(1);

    if !contrib.commits_by_repo.is_empty() {
        let total_commits: u32 = contrib.commits_by_repo.iter().map(|c| c.count).sum();
        Frame::new()
            .fill(t.bg_default)
            .stroke(Stroke::new(1.0, t.border_muted))
            .corner_radius(6)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "在 {} 个仓库中创建了 {} 个提交",
                        contrib.commits_by_repo.len(),
                        total_commits
                    ))
                    .font(bold(13.0))
                    .color(t.fg_default),
                );
                ui.add_space(8.0);
                for item in &contrib.commits_by_repo {
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(&item.name_with_owner)
                                    .font(prop(12.5))
                                    .color(t.accent_fg),
                            )
                            .sense(Sense::click()),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                resp.rect.expand2(vec2(4.0, 1.5)),
                                CornerRadius::same(4),
                                t.accent_muted.linear_multiply(2.0),
                            );
                        }
                        if resp.clicked() {
                            *open_repo = Some(item.name_with_owner.clone());
                        }
                        ui.label(
                            RichText::new(format!("{} 次提交", item.count))
                                .font(prop(11.5))
                                .color(t.fg_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let bar_w = 110.0;
                            let ratio = (item.count as f32 / max_commits as f32).clamp(0.08, 1.0);
                            let (r, _) = ui.allocate_exact_size(vec2(bar_w, 8.0), Sense::hover());
                            let fill_r =
                                Rect::from_min_size(r.min, vec2(bar_w * ratio, 8.0));
                            ui.painter_at(r).rect_filled(
                                fill_r,
                                CornerRadius::same(4),
                                contrib_level_color(3, t.mode),
                            );
                        });
                    });
                    ui.add_space(4.0);
                }
            });
        ui.add_space(8.0);
    }

    if !contrib.created_repos.is_empty() {
        Frame::new()
            .fill(t.bg_default)
            .stroke(Stroke::new(1.0, t.border_muted))
            .corner_radius(6)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "创建了 {} 个存储库",
                        contrib.created_repos.len()
                    ))
                    .font(bold(13.0))
                    .color(t.fg_default),
                );
                ui.add_space(8.0);
                for cr in &contrib.created_repos {
                    ui.horizontal(|ui| {
                        let resp = ui.add(
                            egui::Label::new(
                                RichText::new(&cr.name_with_owner)
                                    .font(prop(12.5))
                                    .color(t.accent_fg),
                            )
                            .sense(Sense::click()),
                        );
                        if resp.hovered() {
                            ui.painter().rect_filled(
                                resp.rect.expand2(vec2(4.0, 1.5)),
                                CornerRadius::same(4),
                                t.accent_muted.linear_multiply(2.0),
                            );
                        }
                        if resp.clicked() {
                            *open_repo = Some(cr.name_with_owner.clone());
                        }
                        if let Some((ln, lc)) = &cr.lang {
                            ui.add_space(8.0);
                            draw_lang_dot(ui, ln, lc, t);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let date_s = cr.occurred_at.get(0..10).unwrap_or(&cr.occurred_at);
                            ui.label(
                                RichText::new(date_s)
                                    .font(prop(11.5))
                                    .color(t.fg_subtle),
                            );
                        });
                    });
                    ui.add_space(4.0);
                }
            });
    }
}

fn tag_badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(10)
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(prop(11.0)).color(fg));
        });
}

fn link_button(ui: &mut Ui, text: &str, size: f32, t: &Theme) -> egui::Response {
    let font = bold(size);
    let w = md::text_width(ui.painter(), text, &font) + 8.0;
    let h = size + 8.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.hovered() {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(4), t.accent_muted);
    }
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        t.accent_fg,
    );
    resp
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}
