//! 数据模型：只保留界面真正要用的字段。

use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Viewer {
    pub login: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub avatar_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Repo {
    pub owner: String,
    pub name: String,
    pub name_with_owner: String,
    pub description: String,
    pub is_private: bool,
    pub stars: u32,
    pub open_issues: u32,
    pub open_prs: u32,
    pub updated_at: String,
    pub lang: Option<(String, String)>, // (名称, 颜色)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ItemKind {
    Issue,
    PullRequest,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum State {
    Open,
    Closed,
    Merged,
    Draft,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    pub color: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub kind: ItemKind,
    pub number: u64,
    pub title: String,
    pub state: State,
    pub author: String,
    pub updated_at: String,
    pub comment_count: u32,
    pub labels: Vec<Label>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ItemsPayload {
    pub items: Vec<Item>,
    pub issue_total: u64,
    pub pr_total: u64,
    #[serde(default)]
    pub issue_cursor: Option<String>,
    #[serde(default)]
    pub issue_has_next: bool,
    #[serde(default)]
    pub pr_cursor: Option<String>,
    #[serde(default)]
    pub pr_has_next: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Comment {
    pub author: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Detail {
    pub kind: ItemKind,
    pub number: u64,
    pub title: String,
    pub state: State,
    pub author: String,
    pub created_at: String,
    pub body: String,
    pub labels: Vec<Label>,
    pub comments: Vec<Comment>,
    pub comment_total: u64,
    // PR 独有
    pub additions: u64,
    pub deletions: u64,
    pub changed_files: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrFile {
    pub filename: String,
    #[serde(default)]
    pub previous_filename: Option<String>,
    pub status: String,
    #[serde(default)]
    pub additions: u32,
    #[serde(default)]
    pub deletions: u32,
    #[serde(default)]
    pub patch: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Notification {
    pub id: String,
    pub repo: String,
    pub title: String,
    pub subject_type: String,
    pub number: Option<u64>,
    pub reason: String,
    pub unread: bool,
    pub updated_at: String,
}

#[derive(Clone, Debug)]
pub struct SearchHit {
    pub repo: String,
    pub kind: ItemKind,
    pub number: u64,
    pub title: String,
    pub state: State,
    pub author: String,
    pub updated_at: String,
    pub comment_count: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TreeEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RepoHome {
    pub default_branch: String,
    pub description: String,
    pub homepage_url: String,
    pub stars: u32,
    pub forks: u32,
    pub watchers: u32,
    pub license: String,
    pub topics: Vec<String>,
    pub latest_release: Option<String>,
    pub entries: Vec<TreeEntry>,
    pub readme: Option<String>,
    pub readme_name: String,
}

#[derive(Clone, Debug)]
pub enum RepoObject {
    Dir(Vec<TreeEntry>),
    File {
        #[allow(dead_code)]
        name: String,
        text: Option<String>,
        is_binary: bool,
        size: u64,
    },
}

#[derive(Clone, Debug)]
pub struct PinnedRepo {
    pub name_with_owner: String,
    pub description: String,
    pub is_private: bool,
    pub stars: u32,
    pub lang: Option<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct ContribDay {
    pub date: String,
    pub count: u32,
    pub level: u8,
}

#[derive(Clone, Debug)]
pub struct ContribRepoActivity {
    pub name_with_owner: String,
    pub count: u32,
}

#[derive(Clone, Debug)]
pub struct CreatedRepoActivity {
    pub name_with_owner: String,
    pub occurred_at: String,
    pub lang: Option<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct ContributionSummary {
    pub total: u32,
    pub weeks: Vec<Vec<ContribDay>>,
    pub commits_by_repo: Vec<ContribRepoActivity>,
    pub created_repos: Vec<CreatedRepoActivity>,
}

#[derive(Clone, Debug, Default)]
pub struct UserProfile {
    pub login: String,
    pub name: String,
    pub bio: String,
    pub company: String,
    pub location: String,
    pub website_url: String,
    pub followers: u32,
    pub following: u32,
    pub repo_count: u32,
    pub pinned: Vec<PinnedRepo>,
    pub top_repos: Vec<PinnedRepo>,
    pub contributions: ContributionSummary,
}

#[derive(Clone, Debug)]
pub struct StarredRepo {
    pub name_with_owner: String,
    pub description: String,
    pub stars: u32,
    pub updated_at: String,
    pub lang: Option<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct GistFile {
    pub name: String,
    pub size: u64,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct GistItem {
    pub id: String,
    pub description: String,
    pub is_public: bool,
    pub updated_at: String,
    pub files: Vec<GistFile>,
}

#[derive(Clone, Debug)]
pub struct OrgItem {
    pub login: String,
    pub name: String,
    pub description: String,
    pub avatar_url: String,
    pub public_repos: u32,
    pub followers: u32,
    pub role: Option<String>,
    pub repos: Vec<PinnedRepo>,
}

#[derive(Clone, Debug)]
pub struct OrgMember {
    pub login: String,
    pub avatar_url: String,
    pub html_url: String,
}

#[derive(Clone, Debug)]
pub struct OrgRepoItem {
    pub name: String,
    pub name_with_owner: String,
    pub description: String,
    pub is_private: bool,
    pub is_archived: bool,
    pub is_fork: bool,
    pub stars: u32,
    pub forks: u32,
    pub open_issues: u32,
    pub updated_at: String,
    pub lang: Option<(String, String)>,
    pub topics: Vec<String>,
    pub license: String,
}

#[derive(Clone, Debug)]
pub struct OrgDetail {
    pub login: String,
    pub name: String,
    pub description: String,
    pub avatar_url: String,
    pub html_url: String,
    pub blog: String,
    pub location: String,
    pub email: String,
    pub twitter: String,
    pub is_verified: bool,
    pub public_repos: u32,
    pub followers: u32,
    pub created_at: String,
    pub readme: Option<String>,
    pub repos: Vec<OrgRepoItem>,
    pub members: Vec<OrgMember>,
}

#[derive(Clone, Debug)]
pub struct ReleaseAsset {
    pub name: String,
    pub size: u64,
    pub download_url: String,
}

#[derive(Clone, Debug)]
pub struct ReleaseItem {
    pub tag: String,
    pub name: String,
    pub body: String,
    pub published_at: String,
    pub is_prerelease: bool,
    pub html_url: String,
    pub assets: Vec<ReleaseAsset>,
}

/// ISO8601（`2026-12-05T18:14:00Z`）→ Unix 秒
fn parse_iso(s: &str) -> Option<i64> {
    if s.len() < 19 {
        return None;
    }
    let y: i64 = s.get(0..4)?.parse().ok()?;
    let mo: i64 = s.get(5..7)?.parse().ok()?;
    let d: i64 = s.get(8..10)?.parse().ok()?;
    let h: i64 = s.get(11..13)?.parse().ok()?;
    let mi: i64 = s.get(14..16)?.parse().ok()?;
    let se: i64 = s.get(17..19)?.parse().ok()?;

    // days from civil（Howard Hinnant 的算法）
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = if mo > 2 { mo - 3 } else { mo + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;

    Some(days * 86400 + h * 3600 + mi * 60 + se)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// 相对时间（按界面语言格式化）
pub fn rel_time_l(iso: &str, lang: crate::i18n::UiLang) -> String {
    let Some(ts) = parse_iso(iso) else {
        return String::new();
    };
    let diff = (now_secs() - ts).max(0);
    crate::i18n::fmt_rel_time(lang, diff)
}

/// 相对时间：GitHub 列表里那种「3 小时前」
pub fn rel_time(iso: &str) -> String {
    rel_time_l(iso, crate::i18n::UiLang::Zh)
}

/// 绝对时间：`2026-12-05 18:14`
pub fn abs_time(iso: &str) -> String {
    if iso.len() < 16 {
        return iso.to_string();
    }
    format!("{} {}", &iso[0..10], &iso[11..16])
}

pub fn state_text_l(state: State, kind: ItemKind, lang: crate::i18n::UiLang) -> &'static str {
    let zh = match (state, kind) {
        (State::Open, ItemKind::Issue) => "开放",
        (State::Open, ItemKind::PullRequest) => "开放",
        (State::Closed, ItemKind::Issue) => "已关闭",
        (State::Closed, ItemKind::PullRequest) => "已关闭",
        (State::Merged, _) => "已合并",
        (State::Draft, _) => "草稿",
    };
    crate::i18n::tr(lang, zh)
}

pub fn state_text(state: State, kind: ItemKind) -> &'static str {
    state_text_l(state, kind, crate::i18n::UiLang::Zh)
}
