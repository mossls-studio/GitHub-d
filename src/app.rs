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
use std::sync::mpsc::{Receiver, Sender};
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
        res: Result<(String, Vec<Repo>), String>,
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
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainView {
    Repo,
    Notifications,
    Search,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Conversation,
    Files,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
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
    detail_loading: bool,
    detail_error: Option<String>,
    detail_seq: u64,
    detail_tab: DetailTab,
    detail_wide: bool,
    pr_files_loading: bool,
    pr_files_error: Option<String>,
    pr_files_seq: u64,
    diff: crate::diff::DiffState,

    view: MainView,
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
        cached_repos: Option<(String, Vec<Repo>)>,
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

        let mut app = Self {
            ctx,
            tx,
            rx,
            client: None,
            theme,
            login: String::new(),
            repos: Vec::new(),
            repos_loading: true,
            repos_error: None,
            repo_filter: String::new(),
            selected_repo: None,
            tab: Tab::Issues,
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
            detail_loading: false,
            detail_error: None,
            detail_seq: 0,
            detail_tab: DetailTab::Conversation,
            detail_wide: false,
            pr_files_loading: false,
            pr_files_error: None,
            pr_files_seq: 0,
            diff: crate::diff::DiffState::default(),
            view: MainView::Repo,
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

        if let Some((login, repos)) = cached_repos {
            if !repos.is_empty() {
                app.login = login;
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
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Token(Ok(client)) => {
                self.client = Some(client);
                self.status = "已取得凭据，正在拉仓库列表…".to_string();
                crate::timing::mark("token 已取得（界面收到）");
                self.request_notifications();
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
                    Ok((login, repos)) => {
                        self.login = login;
                        self.repos_error = None;
                        self.status = format!(
                            "{} 个仓库 · {} ms · 1 次 GraphQL 请求",
                            repos.len(),
                            ms
                        );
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
                            .save_repos(self.login.clone(), self.repos.clone());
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
                if self.view == MainView::Notifications {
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
        self.view = MainView::Repo;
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
        self.detail_error = None;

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
        let mut want_theme = false;
        let mut want_view: Option<MainView> = None;
        let mut want_jump: Option<String> = None;

        let unread_count = self.notifications.iter().filter(|n| n.unread).count();

        egui::Panel::top("header")
            .exact_size(52.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.bg_muted).inner_margin(Margin::symmetric(14, 8)))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // 标记
                    let (rect, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                    let p = ui.painter_at(rect);
                    p.circle_filled(rect.center(), 11.0, t.fg_default);
                    p.circle_filled(rect.center() + vec2(0.0, 3.5), 5.0, t.bg_muted);

                    ui.label(
                        RichText::new("GitHub-d")
                            .font(bold(15.0))
                            .color(t.fg_default),
                    );

                    ui.add_space(6.0);
                    if chip_button(ui, "仓库", self.view == MainView::Repo, t).clicked() {
                        want_view = Some(MainView::Repo);
                    }
                    let notif_label = if unread_count > 0 {
                        format!("通知 ({unread_count})")
                    } else {
                        "通知".to_string()
                    };
                    if chip_button(ui, &notif_label, self.view == MainView::Notifications, t)
                        .clicked()
                    {
                        want_view = Some(MainView::Notifications);
                    }
                    if chip_button(ui, "全局搜", self.view == MainView::Search, t).clicked() {
                        want_view = Some(MainView::Search);
                    }

                    ui.add_space(4.0);
                    let jump_resp = ui.add(
                        TextEdit::singleline(&mut self.jump_input)
                            .hint_text("直达 owner/repo (Ctrl+K)")
                            .desired_width(165.0),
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
                        if primer_button(
                            ui,
                            match t.mode {
                                Mode::Dark => "浅色",
                                Mode::Light => "深色",
                            },
                            t,
                            false,
                        )
                        .clicked()
                        {
                            want_theme = true;
                        }
                        if primer_button_icon(ui, "刷新", Some(icons::refresh), t, true).clicked() {
                            want_refresh = true;
                        }
                        ui.add(
                            TextEdit::singleline(&mut self.item_filter)
                                .hint_text("筛选标题 / 作者 / #号")
                                .desired_width(175.0),
                        );
                        let (r, _) =
                            ui.allocate_exact_size(vec2(18.0, 24.0), Sense::hover());
                        icons::search(&ui.painter_at(r), r.center(), 7.0, t.fg_muted);
                    });
                });
            });

        if let Some(v) = want_view {
            self.view = v;
            self.detail_wide = false;
            if v == MainView::Notifications && self.notifications.is_empty() && !self.notif_loading
            {
                self.request_notifications();
            }
        }
        if let Some(full) = want_jump {
            self.jump_input.clear();
            self.open_external_repo(&full);
        }
        if want_theme {
            self.toggle_theme();
        }
        if want_refresh {
            match self.view {
                MainView::Repo => self.refresh_all(),
                MainView::Notifications => self.request_notifications(),
                MainView::Search => self.request_search(),
            }
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, t: &Theme) {
        let mut clicked: Option<usize> = None;

        egui::Panel::left("repos")
            .exact_size(280.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(t.bg_default).inner_margin(Margin::ZERO))
            .show(ui, |ui| {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("仓库")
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
                    ui.add(
                        TextEdit::singleline(&mut self.repo_filter)
                            .hint_text("筛选仓库…")
                            .desired_width(256.0),
                    );
                });
                ui.add_space(8.0);

                if let Some(err) = &self.repos_error {
                    ui.add_space(12.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(err)
                                .font(prop(12.5))
                                .color(t.danger),
                        );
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
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, REPO_ROW_H, filtered.len(), |ui, range| {
                        for i in range {
                            let idx = filtered[i];
                            let repo = &self.repos[idx];
                            if draw_repo_row(ui, repo, selected == Some(idx), t).clicked() {
                                clicked = Some(idx);
                            }
                        }
                    });

                let r = ui.max_rect();
                ui.painter()
                    .vline(r.right(), r.y_range(), Stroke::new(1.0, t.border_default));
            });

        if let Some(idx) = clicked {
            self.select_repo(idx);
        }
    }

    fn main_panel(&mut self, ui: &mut Ui, t: &Theme) {
        let mut want_tab: Option<Tab> = None;
        let mut want_filter: Option<StateFilter> = None;
        let mut clicked_item: Option<u64> = None;

        egui::CentralPanel::no_frame().show(ui, |ui| {
            if self.selected_repo.is_none() {
                empty_state(ui, t, "从左侧选一个仓库", "一次 GraphQL 请求拉完 issue 与 PR");
                return;
            }

            // 标签页
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                if tab_button(ui, "Issues", self.items.issue_total, self.tab == Tab::Issues, t)
                    .clicked()
                {
                    want_tab = Some(Tab::Issues);
                }
                if tab_button(
                    ui,
                    "Pull requests",
                    self.items.pr_total,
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

            // 状态筛选 + 新建 Issue
            ui.add_space(10.0);
            let mut want_new_issue = false;
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                for (label, f) in [
                    ("开放", StateFilter::Open),
                    ("已关闭", StateFilter::Closed),
                    ("全部", StateFilter::All),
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
                    if primer_button(ui, "新建 Issue", t, true).clicked() {
                        want_new_issue = true;
                    }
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
                        RichText::new("换个状态筛选，或清空右上角的筛选框")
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
            };
            let mut want_more = false;
            let footer_h = if has_next || self.items_loading_more { 40.0 } else { 0.0 };
            let list_h = (ui.available_height() - footer_h).max(120.0);

            ui.allocate_ui_with_layout(
                vec2(ui.available_width(), list_h),
                Layout::top_down(Align::Min),
                |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show_rows(ui, ITEM_ROW_H, visible.len(), |ui, range| {
                            for i in range {
                                let it = visible[i];
                                if draw_item_row(ui, it, selected == Some(it.number), t).clicked()
                                {
                                    clicked_item = Some(it.number);
                                }
                            }
                        });
                },
            );

            if has_next || self.items_loading_more {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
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
            }
            if want_more {
                self.request_more();
            }
            if want_retry {
                self.refresh_all();
            }
        });

        if let Some(tab) = want_tab {
            self.tab = tab;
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

    fn notifications_panel(&mut self, ui: &mut Ui, t: &Theme) {
        let mut want_toggle_all = false;
        let mut want_refresh = false;
        let mut open_target: Option<(String, Option<u64>)> = None;
        let mut mark_id: Option<String> = None;

        egui::CentralPanel::no_frame().show(ui, |ui| {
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
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for n in &self.notifications {
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 58.0),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(rect, 0.0, t.bg_inset);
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
        });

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

        egui::CentralPanel::no_frame().show(ui, |ui| {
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
                .auto_shrink([false, false])
                .show_rows(ui, ITEM_ROW_H, self.search_hits.len(), |ui, range| {
                    for i in range {
                        let hit = &self.search_hits[i];
                        let (rect, resp) = ui.allocate_exact_size(
                            vec2(ui.available_width(), ITEM_ROW_H),
                            Sense::click(),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(rect, 0.0, t.bg_inset);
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
        });

        if want_search {
            self.request_search();
        }
        if let Some((repo, num)) = open_target {
            self.open_repo_and_item(&repo, num);
        }
    }

    fn detail_panel(&mut self, ui: &mut Ui, t: &Theme) {
        if self.detail_wide {
            egui::CentralPanel::no_frame().show(ui, |ui| {
                self.detail_panel_body(ui, t);
            });
        } else {
            egui::Panel::right("detail")
                .default_size(460.0)
                .min_size(320.0)
                .max_size(900.0)
                .show_separator_line(false)
                .frame(Frame::new().fill(t.bg_default).inner_margin(Margin::ZERO))
                .show(ui, |ui| {
                    let r = ui.max_rect();
                    ui.painter()
                        .vline(r.left(), r.y_range(), Stroke::new(1.0, t.border_default));
                    self.detail_panel_body(ui, t);
                });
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

        Frame::new()
            .inner_margin(Margin::symmetric(18, 12))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if primer_button(ui, "关闭", t, false).clicked() {
                        want_close = true;
                    }
                    if let Some(d) = &self.detail {
                        if d.kind == ItemKind::PullRequest {
                            ui.add_space(6.0);
                            if chip_button(
                                ui,
                                "对话",
                                self.detail_tab == DetailTab::Conversation,
                                t,
                            )
                            .clicked()
                            {
                                want_tab = Some(DetailTab::Conversation);
                            }
                            let files_label = if d.changed_files > 0 {
                                format!("文件变更 ({})", d.changed_files)
                            } else {
                                "文件变更".to_string()
                            };
                            if chip_button(
                                ui,
                                &files_label,
                                self.detail_tab == DetailTab::Files,
                                t,
                            )
                            .clicked()
                            {
                                want_tab = Some(DetailTab::Files);
                            }
                        }
                        ui.add_space(6.0);
                        let wide_label = if self.detail_wide { "还原" } else { "宽屏" };
                        if primer_button(ui, wide_label, t, false).clicked() {
                            want_wide = Some(!self.detail_wide);
                        }

                        if d.state != State::Merged {
                            ui.add_space(4.0);
                            let target_open = d.state == State::Closed;
                            if self.state_submitting {
                                let _ = primer_button(ui, "处理中…", t, false);
                            } else if self.state_confirm {
                                let confirm_txt = if target_open {
                                    "确认重开"
                                } else {
                                    "确认关闭"
                                };
                                if primer_button(ui, confirm_txt, t, true).clicked() {
                                    want_set_state = Some((d.number, target_open));
                                }
                                if primer_button(ui, "取消", t, false).clicked() {
                                    self.state_confirm = false;
                                }
                            } else {
                                let action_txt = match (d.kind, target_open) {
                                    (_, true) => "重新打开",
                                    (ItemKind::Issue, false) => "关闭 Issue",
                                    (ItemKind::PullRequest, false) => "关闭 PR",
                                };
                                if primer_button(ui, action_txt, t, false).clicked() {
                                    self.state_confirm = true;
                                }
                            }
                        }
                    }
                    if let Some(url) = self.current_item_url() {
                        ui.add_space(4.0);
                        if primer_button(ui, "浏览器", t, false).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(url.clone()));
                        }
                        if primer_button(ui, "复制链接", t, false).clicked() {
                            ui.ctx().copy_text(url);
                            self.status = "已复制链接到剪贴板".to_string();
                        }
                    }
                    if self.detail_loading || self.pr_files_loading {
                        ui.add_space(4.0);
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
            ScrollArea::vertical()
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
                                        RichText::new(&d.title)
                                            .font(bold(16.0))
                                            .color(t.fg_default),
                                    )
                                    .wrap(),
                                );
                            });
                            ui.add_space(4.0);

                            let meta = format!(
                                "#{} · {} · {} 在 {} 打开",
                                d.number,
                                state_text(d.state, d.kind),
                                d.author,
                                abs_time(&d.created_at)
                            );
                            ui.label(RichText::new(meta).font(prop(12.5)).color(t.fg_muted));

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

                            ui.add_space(12.0);
                            if d.body.trim().is_empty() {
                                ui.label(
                                    RichText::new("（没有正文）")
                                        .font(prop(13.0))
                                        .color(t.fg_subtle),
                                );
                            } else {
                                md::render(ui, &d.body, t);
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

                            for c in &d.comments {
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
                                        md::render(ui, &c.body, t);
                                    });
                                ui.add_space(8.0);
                            }

                            // 底部评论编辑器
                            ui.add_space(4.0);
                            let item_num = d.number;
                            Frame::new()
                                .fill(t.bg_muted)
                                .stroke(Stroke::new(1.0, t.border_default))
                                .corner_radius(6)
                                .inner_margin(Margin::same(12))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("发表评论")
                                                .font(bold(13.0))
                                                .color(t.fg_default),
                                        );
                                        ui.add_space(8.0);
                                        if chip_button(ui, "编辑", !self.comment_preview, t)
                                            .clicked()
                                        {
                                            self.comment_preview = false;
                                        }
                                        if chip_button(ui, "预览", self.comment_preview, t)
                                            .clicked()
                                        {
                                            self.comment_preview = true;
                                        }
                                    });
                                    ui.add_space(8.0);
                                    if self.comment_preview {
                                        if self.comment_draft.trim().is_empty() {
                                            ui.label(
                                                RichText::new("（暂无内容）")
                                                    .font(prop(12.5))
                                                    .color(t.fg_subtle),
                                            );
                                        } else {
                                            md::render(ui, &self.comment_draft, t);
                                        }
                                    } else {
                                        let resp = ui.add(
                                            TextEdit::multiline(&mut self.comment_draft)
                                                .desired_rows(4)
                                                .desired_width(f32::INFINITY)
                                                .hint_text("写下评论（支持 Markdown，Ctrl+Enter 发送）"),
                                        );
                                        if resp.has_focus()
                                            && ui.input(|i| {
                                                i.modifiers.command
                                                    && i.key_pressed(egui::Key::Enter)
                                            })
                                        {
                                            want_send_comment = Some(item_num);
                                        }
                                    }
                                    if let Some(err) = &self.comment_error {
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(err)
                                                .font(prop(12.0))
                                                .color(t.danger),
                                        );
                                    }
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        let can_send = !self.comment_draft.trim().is_empty()
                                            && !self.comment_submitting;
                                        let btn_txt = if self.comment_submitting {
                                            "发送中…"
                                        } else {
                                            "发送评论"
                                        };
                                        if primer_button(ui, btn_txt, t, can_send).clicked()
                                            && can_send
                                        {
                                            want_send_comment = Some(item_num);
                                        }
                                    });
                                });
                        });
                });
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
            if tab == DetailTab::Files {
                self.detail_wide = true;
                if self.diff.files.is_empty() {
                    if let Some(n) = self.selected_item {
                        self.request_pr_files(n);
                    }
                }
            } else {
                self.detail_wide = false;
            }
        }
        if let Some(wide) = want_wide {
            self.detail_wide = wide;
        }
    }

    fn new_issue_modal(&mut self, ctx: &egui::Context, t: &Theme) {
        if !self.new_issue_open {
            return;
        }
        let repo_name = self
            .selected_repo
            .and_then(|i| self.repos.get(i))
            .map(|r| r.name_with_owner.clone())
            .unwrap_or_default();
        let mut want_submit = false;
        let mut want_cancel = false;

        egui::Window::new("新建 Issue")
            .collapsible(false)
            .resizable(true)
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
                if w >= 960.0 && h >= 600.0 {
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
        {
            self.ctx
                .request_repaint_after(Duration::from_millis(200));
        }

        if ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::K)) {
            self.focus_jump = true;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.new_issue_open {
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
            match self.view {
                MainView::Repo => self.refresh_all(),
                MainView::Notifications => self.request_notifications(),
                MainView::Search => self.request_search(),
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() && self.view == MainView::Repo {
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
        match self.view {
            MainView::Repo => {
                self.sidebar(ui, &t);
                if self.selected_item.is_some() {
                    self.detail_panel(ui, &t);
                }
                if !(self.selected_item.is_some() && self.detail_wide) {
                    self.main_panel(ui, &t);
                }
            }
            MainView::Notifications => {
                self.notifications_panel(ui, &t);
            }
            MainView::Search => {
                self.search_panel(ui, &t);
            }
        }
        self.new_issue_modal(ui.ctx(), &t);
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
    p.rect_stroke(rect, CornerRadius::same(6), Stroke::new(1.0, border), StrokeKind::Middle);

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
        StrokeKind::Middle,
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

fn tab_button(ui: &mut Ui, label: &str, count: u64, selected: bool, t: &Theme) -> egui::Response {
    let font = prop(14.0);
    let tw = md::text_width(ui.painter(), label, &font);
    let count_txt = count.to_string();
    let cf = prop(11.5);
    let cw = md::text_width(ui.painter(), &count_txt, &cf);
    let w = tw + 8.0 + cw + 14.0 + 16.0;

    let (rect, resp) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click());
    let p = ui.painter_at(rect);

    let color = if selected || resp.hovered() {
        t.fg_default
    } else {
        t.fg_muted
    };
    p.text(
        rect.min + vec2(8.0, 9.0),
        Align2::LEFT_TOP,
        label,
        font,
        color,
    );

    let pill = Rect::from_min_size(rect.min + vec2(8.0 + tw + 8.0, 10.0), vec2(cw + 14.0, 18.0));
    p.rect_filled(pill, CornerRadius::same(9), t.bg_neutral_muted);
    p.text(pill.center(), Align2::CENTER_CENTER, count_txt, cf, t.fg_muted);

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

fn draw_repo_row(ui: &mut Ui, repo: &Repo, selected: bool, t: &Theme) -> egui::Response {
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
        p.rect_filled(rect, 0.0, t.bg_muted);
    }

    let ic = rect.min + vec2(20.0, 17.0);
    if repo.is_private {
        icons::lock(&p, ic, 6.5, t.fg_muted);
    } else {
        icons::repo(&p, ic, 6.5, t.fg_muted);
    }

    let name_font: FontId = if selected { bold(13.5) } else { prop(13.5) };
    md::draw_text(
        &p,
        pos2(rect.min.x + 36.0, rect.min.y + 8.0),
        &repo.name_with_owner,
        &name_font,
        t.fg_default,
        rect.width() - 36.0 - 56.0,
    );

    let rel = rel_time(&repo.updated_at);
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

fn draw_item_row(ui: &mut Ui, item: &Item, selected: bool, t: &Theme) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), ITEM_ROW_H), Sense::click());
    let p = ui.painter_at(rect);

    if selected {
        p.rect_filled(rect, 0.0, t.accent_muted);
    } else if resp.hovered() {
        p.rect_filled(rect, 0.0, t.bg_muted);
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
    let tw = md::draw_text(
        &p,
        pos2(x0, rect.min.y + 9.0),
        &item.title,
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
        rel_time(&item.updated_at),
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
