//! GraphQL 数据层。
//!
//! 一屏一次请求：仓库列表 1 次、issue+PR 列表 1 次、详情+评论 1 次。
//! token 从本机凭据取（`git credential fill`），不落盘、不进日志。

use crate::model::*;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Duration;

const UA: &str = concat!("github-d/", env!("CARGO_PKG_VERSION"));

const Q_REPOS: &str = r#"
query {
  viewer {
    login
    name
    avatarUrl
    repositories(first: 60, orderBy: {field: PUSHED_AT, direction: DESC},
                 affiliations: [OWNER, COLLABORATOR, ORGANIZATION_MEMBER]) {
      totalCount
      nodes {
        nameWithOwner
        name
        owner { login }
        description
        isPrivate
        stargazerCount
        updatedAt
        primaryLanguage { name color }
        issues(states: OPEN) { totalCount }
        pullRequests(states: OPEN) { totalCount }
      }
    }
  }
}"#;

const Q_ITEMS: &str = r#"
query($owner: String!, $name: String!, $issueStates: [IssueState!], $prStates: [PullRequestState!]) {
  repository(owner: $owner, name: $name) {
    issues(first: 60, states: $issueStates, orderBy: {field: UPDATED_AT, direction: DESC}) {
      totalCount
      pageInfo { hasNextPage endCursor }
      nodes {
        number title state updatedAt
        author { login }
        comments { totalCount }
        labels(first: 6) { nodes { name color } }
      }
    }
    pullRequests(first: 60, states: $prStates, orderBy: {field: UPDATED_AT, direction: DESC}) {
      totalCount
      pageInfo { hasNextPage endCursor }
      nodes {
        number title state isDraft updatedAt
        author { login }
        comments { totalCount }
        labels(first: 6) { nodes { name color } }
      }
    }
  }
}"#;

const Q_MORE_ISSUES: &str = r#"
query($owner: String!, $name: String!, $states: [IssueState!], $after: String!) {
  repository(owner: $owner, name: $name) {
    issues(first: 60, states: $states, after: $after, orderBy: {field: UPDATED_AT, direction: DESC}) {
      pageInfo { hasNextPage endCursor }
      nodes {
        number title state updatedAt
        author { login }
        comments { totalCount }
        labels(first: 6) { nodes { name color } }
      }
    }
  }
}"#;

const Q_MORE_PRS: &str = r#"
query($owner: String!, $name: String!, $states: [PullRequestState!], $after: String!) {
  repository(owner: $owner, name: $name) {
    pullRequests(first: 60, states: $states, after: $after, orderBy: {field: UPDATED_AT, direction: DESC}) {
      pageInfo { hasNextPage endCursor }
      nodes {
        number title state isDraft updatedAt
        author { login }
        comments { totalCount }
        labels(first: 6) { nodes { name color } }
      }
    }
  }
}"#;

const Q_SEARCH: &str = r#"
query($q: String!) {
  search(query: $q, type: ISSUE, first: 40) {
    issueCount
    nodes {
      __typename
      ... on Issue {
        number title state updatedAt
        author { login }
        comments { totalCount }
        repository { nameWithOwner }
      }
      ... on PullRequest {
        number title state isDraft updatedAt
        author { login }
        comments { totalCount }
        repository { nameWithOwner }
      }
    }
  }
}"#;

const Q_DETAIL: &str = r#"
query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    issue(number: $number) {
      number title state body createdAt
      author { login }
      labels(first: 20) { nodes { name color } }
      comments(first: 60) {
        totalCount
        nodes { author { login } body createdAt }
      }
    }
    pullRequest(number: $number) {
      number title state isDraft body createdAt
      author { login }
      additions deletions changedFiles
      labels(first: 20) { nodes { name color } }
      comments(first: 60) {
        totalCount
        nodes { author { login } body createdAt }
      }
    }
  }
}"#;

const Q_REPO_HOME: &str = r#"
query($owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) {
    description
    homepageUrl
    stargazerCount
    forkCount
    watchers { totalCount }
    defaultBranchRef { name }
    licenseInfo { spdxId name }
    latestRelease { tagName }
    repositoryTopics(first: 10) { nodes { topic { name } } }
    tree: object(expression: "HEAD:") {
      ... on Tree {
        entries {
          name
          type
          object { ... on Blob { byteSize } }
        }
      }
    }
    readmeMd: object(expression: "HEAD:README.md") { ... on Blob { text } }
    readmeLower: object(expression: "HEAD:readme.md") { ... on Blob { text } }
    readmePlain: object(expression: "HEAD:README") { ... on Blob { text } }
  }
}"#;

const Q_REPO_OBJECT: &str = r#"
query($owner: String!, $name: String!, $expr: String!) {
  repository(owner: $owner, name: $name) {
    object(expression: $expr) {
      __typename
      ... on Tree {
        entries {
          name
          type
          object { ... on Blob { byteSize } }
        }
      }
      ... on Blob {
        byteSize
        isBinary
        text
      }
    }
  }
}"#;

const Q_REPO_BRANCH_ROOT: &str = r#"
query($owner: String!, $name: String!, $treeExpr: String!, $mdExpr: String!, $lowerExpr: String!, $plainExpr: String!) {
  repository(owner: $owner, name: $name) {
    tree: object(expression: $treeExpr) {
      ... on Tree {
        entries {
          name
          type
          object { ... on Blob { byteSize } }
        }
      }
    }
    readmeMd: object(expression: $mdExpr) { ... on Blob { text } }
    readmeLower: object(expression: $lowerExpr) { ... on Blob { text } }
    readmePlain: object(expression: $plainExpr) { ... on Blob { text } }
  }
}"#;

const Q_VIEWER_PROFILE: &str = r#"
query {
  viewer {
    login
    name
    bio
    company
    location
    websiteUrl
    followers { totalCount }
    following { totalCount }
    repositories { totalCount }
    pinnedItems(first: 6, types: REPOSITORY) {
      nodes {
        ... on Repository {
          nameWithOwner
          description
          isPrivate
          stargazerCount
          primaryLanguage { name color }
        }
      }
    }
    topRepos: repositories(first: 6, ownerAffiliations: OWNER, orderBy: {field: STARGAZERS, direction: DESC}) {
      nodes {
        nameWithOwner
        description
        isPrivate
        stargazerCount
        primaryLanguage { name color }
      }
    }
    contributionsCollection {
      contributionCalendar {
        totalContributions
        weeks {
          contributionDays {
            date
            contributionCount
            contributionLevel
          }
        }
      }
      commitContributionsByRepository(maxRepositories: 6) {
        repository { nameWithOwner }
        contributions { totalCount }
      }
      repositoryContributions(first: 6) {
        nodes {
          occurredAt
          repository {
            nameWithOwner
            primaryLanguage { name color }
          }
        }
      }
    }
  }
}"#;

const Q_VIEWER_STARS: &str = r#"
query {
  viewer {
    starredRepositories(first: 50, orderBy: {field: STARRED_AT, direction: DESC}) {
      nodes {
        nameWithOwner
        description
        stargazerCount
        updatedAt
        primaryLanguage { name color }
      }
    }
  }
}"#;

const Q_VIEWER_GISTS: &str = r#"
query {
  viewer {
    gists(first: 30, privacy: ALL, orderBy: {field: UPDATED_AT, direction: DESC}) {
      nodes {
        name
        description
        isPublic
        updatedAt
        files { name size text }
      }
    }
  }
}"#;



/// 从本机凭据管理器取 GitHub token（慢路径：起一个 git 进程，Git Credential Manager 要 700 ms+）
pub fn token_from_git() -> Result<String, String> {
    let mut child = Command::new("git")
        .args(["credential", "fill"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("无法执行 git：{e}"))?;

    {
        let mut si = child.stdin.take().ok_or("拿不到 git 的 stdin")?;
        si.write_all(b"protocol=https\nhost=github.com\n\n")
            .map_err(|e| format!("写凭据查询失败：{e}"))?;
    }

    let out = child
        .wait_with_output()
        .map_err(|e| format!("读取凭据失败：{e}"))?;
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("password=") {
            let t = v.trim().to_string();
            if !t.is_empty() {
                return Ok(t);
            }
        }
    }
    Err("本机凭据里没有 github.com 的 token".to_string())
}

/// 尝试通过 GitHub CLI (`gh auth token`) 读取登录凭据（Windows/macOS/Linux 通用兜底）
fn token_from_gh_cli() -> Option<String> {
    let out = Command::new("gh")
        .args(["auth", "token"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let tok = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if looks_like_token(&tok) { Some(tok) } else { None }
}

/// 直接读本机凭据（Windows 凭据管理器快路径 → `git credential fill` → `gh auth token`）
pub fn token_fast() -> Result<String, String> {
    #[cfg(windows)]
    {
        for target in wincred::CANDIDATES {
            if let Some(t) = wincred::read(target) {
                if looks_like_token(&t) {
                    crate::timing::mark(&format!("token 走凭据直读：{target}"));
                    return Ok(t);
                }
            }
        }
        crate::timing::mark("凭据直读没拿到，回退 git credential fill");
    }
    match token_from_git() {
        Ok(t) => Ok(t),
        Err(e) => {
            if let Some(t) = token_from_gh_cli() {
                crate::timing::mark("token 走 gh auth token");
                return Ok(t);
            }
            Err(e)
        }
    }
}

/// 开发用：试各个凭据名，只报哪个命中、长度多少，不打印内容
pub fn cred_probe() {
    #[cfg(windows)]
    {
        for target in wincred::CANDIDATES {
            match wincred::read(target) {
                Some(t) => println!(
                    "命中 {target}：长度 {}，像 token={}",
                    t.len(),
                    looks_like_token(&t)
                ),
                None => println!("未命中 {target}"),
            }
        }
    }
    #[cfg(not(windows))]
    println!("只在 Windows 上可用");
}

/// 粗筛：不是 token 形状的东西（比如误存的别的凭据）就别用
fn looks_like_token(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 20 || t.len() > 255 {
        return false;
    }
    const PREFIXES: [&str; 6] = [
        "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_",
    ];
    if PREFIXES.iter().any(|p| t.starts_with(p)) {
        return true;
    }
    // 经典 40 位十六进制 token
    t.len() == 40 && t.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(windows)]
mod wincred {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct CredentialW {
        flags: u32,
        type_: u32,
        target_name: *mut u16,
        comment: *mut u16,
        last_written: FileTime,
        credential_blob_size: u32,
        credential_blob: *mut u8,
        persist: u32,
        attribute_count: u32,
        attributes: *mut core::ffi::c_void,
        target_alias: *mut u16,
        user_name: *mut u16,
    }

    const CRED_TYPE_GENERIC: u32 = 1;

    /// cmdkey 里显示成 `LegacyGeneric:target=git:https://github.com`，
    /// 实际 TargetName 可能是带前缀的整串，两种都试
    pub const CANDIDATES: [&str; 5] = [
        "git:https://github.com",
        "LegacyGeneric:target=git:https://github.com",
        "git:https://github.com/",
        "LegacyGeneric:target=git:https://github.com/",
        "gh:github.com",
    ];

    #[link(name = "advapi32")]
    extern "system" {
        fn CredReadW(
            target_name: *const u16,
            type_: u32,
            flags: u32,
            credential: *mut *mut CredentialW,
        ) -> i32;
        fn CredFree(buffer: *mut core::ffi::c_void);
    }

    pub fn read(target: &str) -> Option<String> {
        let wide: Vec<u16> = OsStr::new(target)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        let mut p: *mut CredentialW = std::ptr::null_mut();
        let ok = unsafe { CredReadW(wide.as_ptr(), CRED_TYPE_GENERIC, 0, &mut p) };
        // CredReadW 返回非 0 才算成功
        if ok == 0 || p.is_null() {
            return None;
        }

        let cred = unsafe { &*p };
        let size = cred.credential_blob_size as usize;
        let out = if size == 0 || cred.credential_blob.is_null() {
            None
        } else {
            let bytes = unsafe { std::slice::from_raw_parts(cred.credential_blob, size) };
            decode(bytes)
        };

        unsafe { CredFree(p as *mut core::ffi::c_void) };
        out
    }

    /// GCM 存的是 UTF-8；也有工具存 UTF-16LE（奇数位全 0），两种都认
    fn decode(bytes: &[u8]) -> Option<String> {
        let utf16_shaped = bytes.len() >= 2
            && bytes.len() % 2 == 0
            && bytes.iter().skip(1).step_by(2).all(|b| *b == 0);

        let s = if utf16_shaped {
            let u: Vec<u16> = bytes
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&u).ok()?
        } else {
            String::from_utf8(bytes.to_vec()).ok()?
        };

        let t = s.trim_end_matches('\0').trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    }
}

pub enum PrFilesResp {
    NotModified,
    Fresh {
        files: Vec<PrFile>,
        etag: Option<String>,
    },
}

pub struct Client {
    agent: ureq::Agent,
    token: String,
}

fn get<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    let mut cur = v;
    for p in path {
        cur = cur.get(*p)?;
    }
    Some(cur)
}

fn gs(v: &Value, path: &[&str]) -> String {
    get(v, path)
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string()
}

fn gu(v: &Value, path: &[&str]) -> u64 {
    get(v, path).and_then(|x| x.as_u64()).unwrap_or(0)
}

fn labels(v: &Value) -> Vec<Label> {
    get(v, &["labels", "nodes"])
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .map(|l| Label {
                    name: gs(l, &["name"]),
                    color: gs(l, &["color"]),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn author(v: &Value) -> String {
    let a = gs(v, &["author", "login"]);
    if a.is_empty() {
        "ghost".to_string()
    } else {
        a
    }
}

fn issue_states_json(open_only: bool, closed_only: bool) -> Value {
    if open_only {
        json!(["OPEN"])
    } else if closed_only {
        json!(["CLOSED"])
    } else {
        json!(["OPEN", "CLOSED"])
    }
}

fn pr_states_json(open_only: bool, closed_only: bool) -> Value {
    if open_only {
        json!(["OPEN"])
    } else if closed_only {
        json!(["CLOSED", "MERGED"])
    } else {
        json!(["OPEN", "CLOSED", "MERGED"])
    }
}

fn parse_issue_node(n: &Value) -> Item {
    Item {
        kind: ItemKind::Issue,
        number: gu(n, &["number"]),
        title: gs(n, &["title"]),
        state: if gs(n, &["state"]) == "CLOSED" {
            State::Closed
        } else {
            State::Open
        },
        author: author(n),
        updated_at: gs(n, &["updatedAt"]),
        comment_count: gu(n, &["comments", "totalCount"]) as u32,
        labels: labels(n),
    }
}

fn parse_pr_node(n: &Value) -> Item {
    let raw = gs(n, &["state"]);
    let draft = get(n, &["isDraft"]).and_then(|x| x.as_bool()).unwrap_or(false);
    let state = if draft {
        State::Draft
    } else if raw == "MERGED" {
        State::Merged
    } else if raw == "CLOSED" {
        State::Closed
    } else {
        State::Open
    };
    Item {
        kind: ItemKind::PullRequest,
        number: gu(n, &["number"]),
        title: gs(n, &["title"]),
        state,
        author: author(n),
        updated_at: gs(n, &["updatedAt"]),
        comment_count: gu(n, &["comments", "totalCount"]) as u32,
        labels: labels(n),
    }
}

fn parse_page_info(conn: &Value) -> (Option<String>, bool) {
    let has_next = get(conn, &["pageInfo", "hasNextPage"])
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let cursor = get(conn, &["pageInfo", "endCursor"])
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    (cursor, has_next)
}

impl Client {
    pub fn new(token: String) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(30))
            .timeout_connect(Duration::from_secs(10))
            .build();
        Self { agent, token }
    }

    fn post(&self, query: &str, vars: Value) -> Result<Value, String> {
        let body = json!({ "query": query, "variables": vars });
        let resp = self
            .agent
            .post("https://api.github.com/graphql")
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Content-Type", "application/json")
            .send_json(body)
            .map_err(|e| format!("请求失败：{e}"))?;

        let v: Value = resp
            .into_json()
            .map_err(|e| format!("响应解析失败：{e}"))?;

        let err_msg = || {
            v.get("errors")
                .and_then(|e| e.as_array())
                .map(|errs| {
                    errs.iter()
                        .filter_map(|e| e.get("message").and_then(|m| m.as_str()))
                        .collect::<Vec<_>>()
                        .join("；")
                })
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "未知错误".to_string())
        };

        // GraphQL 允许部分成功：比如详情查询里 issue 命中、pullRequest 报错。
        // 只要 data 里有东西就继续用，data 为空才当失败。
        match v.get("data") {
            Some(d) if !d.is_null() => Ok(d.clone()),
            _ => Err(format!("GraphQL 报错：{}", err_msg())),
        }
    }

    /// 一次请求拿完侧栏：登录信息 + 仓库列表（含 star / open issue / open PR 计数）
    pub fn repos(&self) -> Result<(Viewer, Vec<Repo>), String> {
        let data = self.post(Q_REPOS, json!({}))?;
        if get(&data, &["viewer"]).map(|x| x.is_null()).unwrap_or(true) {
            return Err("拿不到 viewer：token 可能已失效".to_string());
        }
        let viewer = Viewer {
            login: gs(&data, &["viewer", "login"]),
            name: gs(&data, &["viewer", "name"]),
            avatar_url: gs(&data, &["viewer", "avatarUrl"]),
        };
        let nodes = get(&data, &["viewer", "repositories", "nodes"])
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();

        let repos = nodes
            .iter()
            .map(|n| Repo {
                owner: gs(n, &["owner", "login"]),
                name: gs(n, &["name"]),
                name_with_owner: gs(n, &["nameWithOwner"]),
                description: gs(n, &["description"]),
                is_private: get(n, &["isPrivate"]).and_then(|x| x.as_bool()).unwrap_or(false),
                stars: gu(n, &["stargazerCount"]) as u32,
                open_issues: gu(n, &["issues", "totalCount"]) as u32,
                open_prs: gu(n, &["pullRequests", "totalCount"]) as u32,
                updated_at: gs(n, &["updatedAt"]),
                lang: get(n, &["primaryLanguage"]).map(|l| {
                    (gs(l, &["name"]), gs(l, &["color"]))
                }),
            })
            .collect();

        Ok((viewer, repos))
    }

    /// 下载用户头像（256px，兼顾个人主页大图与顶栏缩略图）
    pub fn fetch_avatar(&self, url: &str) -> Result<Vec<u8>, String> {
        let sep = if url.contains('?') { '&' } else { '?' };
        let sized = format!("{url}{sep}s=256");
        let resp = self
            .agent
            .get(&sized)
            .set("User-Agent", UA)
            .call()
            .map_err(|e| format!("拉取头像失败：{e}"))?;
        let mut bytes = Vec::new();
        use std::io::Read;
        resp.into_reader()
            .take(512 * 1024)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("读取头像失败：{e}"))?;
        Ok(bytes)
    }

    /// 一次请求拿完列表：issue 与 PR 同屏
    pub fn items(
        &self,
        owner: &str,
        name: &str,
        open_only: bool,
        closed_only: bool,
    ) -> Result<ItemsPayload, String> {
        let data = self.post(
            Q_ITEMS,
            json!({
                "owner": owner,
                "name": name,
                "issueStates": issue_states_json(open_only, closed_only),
                "prStates": pr_states_json(open_only, closed_only),
            }),
        )?;

        if get(&data, &["repository"]).map(|x| x.is_null()).unwrap_or(true) {
            return Err(format!("仓库 {owner}/{name} 不存在或没有权限"));
        }

        let mut out = ItemsPayload {
            issue_total: gu(&data, &["repository", "issues", "totalCount"]),
            pr_total: gu(&data, &["repository", "pullRequests", "totalCount"]),
            ..Default::default()
        };

        if let Some(issues) = get(&data, &["repository", "issues"]) {
            let (cur, has_next) = parse_page_info(issues);
            out.issue_cursor = cur;
            out.issue_has_next = has_next;
            if let Some(arr) = get(issues, &["nodes"]).and_then(|x| x.as_array()) {
                out.items.extend(arr.iter().map(parse_issue_node));
            }
        }

        if let Some(prs) = get(&data, &["repository", "pullRequests"]) {
            let (cur, has_next) = parse_page_info(prs);
            out.pr_cursor = cur;
            out.pr_has_next = has_next;
            if let Some(arr) = get(prs, &["nodes"]).and_then(|x| x.as_array()) {
                out.items.extend(arr.iter().map(parse_pr_node));
            }
        }

        out.items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    /// 游标分页：只拉下一页 issue
    pub fn more_issues(
        &self,
        owner: &str,
        name: &str,
        open_only: bool,
        closed_only: bool,
        after: &str,
    ) -> Result<(Vec<Item>, Option<String>, bool), String> {
        let data = self.post(
            Q_MORE_ISSUES,
            json!({
                "owner": owner,
                "name": name,
                "states": issue_states_json(open_only, closed_only),
                "after": after,
            }),
        )?;
        let Some(conn) = get(&data, &["repository", "issues"]).filter(|x| !x.is_null()) else {
            return Err(format!("仓库 {owner}/{name} 不存在或没有权限"));
        };
        let (cur, has_next) = parse_page_info(conn);
        let items = get(conn, &["nodes"])
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().map(parse_issue_node).collect())
            .unwrap_or_default();
        Ok((items, cur, has_next))
    }

    /// 游标分页：只拉下一页 PR
    pub fn more_prs(
        &self,
        owner: &str,
        name: &str,
        open_only: bool,
        closed_only: bool,
        after: &str,
    ) -> Result<(Vec<Item>, Option<String>, bool), String> {
        let data = self.post(
            Q_MORE_PRS,
            json!({
                "owner": owner,
                "name": name,
                "states": pr_states_json(open_only, closed_only),
                "after": after,
            }),
        )?;
        let Some(conn) = get(&data, &["repository", "pullRequests"]).filter(|x| !x.is_null()) else {
            return Err(format!("仓库 {owner}/{name} 不存在或没有权限"));
        };
        let (cur, has_next) = parse_page_info(conn);
        let items = get(conn, &["nodes"])
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().map(parse_pr_node).collect())
            .unwrap_or_default();
        Ok((items, cur, has_next))
    }

    /// 详情：issue 与 PR 用同一个查询，命中哪个用哪个
    pub fn detail(&self, owner: &str, name: &str, number: u64) -> Result<Detail, String> {
        let data = self.post(
            Q_DETAIL,
            json!({ "owner": owner, "name": name, "number": number }),
        )?;
        let repo = get(&data, &["repository"]).filter(|x| !x.is_null());
        let Some(repo) = repo else {
            return Err(format!("仓库 {owner}/{name} 不存在或没有权限"));
        };

        let (node, kind) = match get(repo, &["issue"]).filter(|x| !x.is_null()) {
            Some(n) => (n, ItemKind::Issue),
            None => match get(repo, &["pullRequest"]).filter(|x| !x.is_null()) {
                Some(n) => (n, ItemKind::PullRequest),
                None => return Err(format!("#{number} 在这个仓库里找不到")),
            },
        };

        let raw = gs(node, &["state"]);
        let draft = get(node, &["isDraft"]).and_then(|x| x.as_bool()).unwrap_or(false);
        let state = if draft {
            State::Draft
        } else if raw == "MERGED" {
            State::Merged
        } else if raw == "CLOSED" {
            State::Closed
        } else {
            State::Open
        };

        let comments = get(node, &["comments", "nodes"])
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|c| Comment {
                        author: author(c),
                        body: gs(c, &["body"]),
                        created_at: gs(c, &["createdAt"]),
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(Detail {
            kind,
            number: gu(node, &["number"]),
            title: gs(node, &["title"]),
            state,
            author: author(node),
            created_at: gs(node, &["createdAt"]),
            body: gs(node, &["body"]),
            labels: labels(node),
            comments,
            comment_total: gu(node, &["comments", "totalCount"]),
            additions: gu(node, &["additions"]),
            deletions: gu(node, &["deletions"]),
            changed_files: gu(node, &["changedFiles"]),
        })
    }

    /// REST 拉取 PR 文件变更列表（支持 ETag 304 条件请求）
    pub fn pr_files(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        etag: Option<&str>,
    ) -> Result<PrFilesResp, String> {
        let url = format!(
            "https://api.github.com/repos/{owner}/{name}/pulls/{number}/files?per_page=100"
        );
        let mut req = self
            .agent
            .get(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28");
        if let Some(tag) = etag.filter(|s| !s.is_empty()) {
            req = req.set("If-None-Match", tag);
        }

        let resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(304, _)) => return Ok(PrFilesResp::NotModified),
            Err(e) => return Err(format!("拉取 PR 文件失败：{e}")),
        };
        if resp.status() == 304 {
            return Ok(PrFilesResp::NotModified);
        }
        let new_etag = resp.header("etag").map(|s| s.to_string());
        let files: Vec<PrFile> = resp
            .into_json()
            .map_err(|e| format!("PR 文件解析失败：{e}"))?;
        Ok(PrFilesResp::Fresh {
            files,
            etag: new_etag,
        })
    }

    /// 跨仓全局搜索 issue / PR（GraphQL search）
    pub fn search_issues(&self, query: &str) -> Result<(u64, Vec<SearchHit>), String> {
        let data = self.post(Q_SEARCH, json!({ "q": query }))?;
        let total = gu(&data, &["search", "issueCount"]);
        let nodes = get(&data, &["search", "nodes"])
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();

        let mut hits = Vec::with_capacity(nodes.len());
        for n in &nodes {
            let repo = gs(n, &["repository", "nameWithOwner"]);
            let number = gu(n, &["number"]);
            if repo.is_empty() || number == 0 {
                continue;
            }
            let is_pr = gs(n, &["__typename"]) == "PullRequest";
            let raw = gs(n, &["state"]);
            let draft = get(n, &["isDraft"]).and_then(|x| x.as_bool()).unwrap_or(false);
            let state = if is_pr && draft {
                State::Draft
            } else if is_pr && raw == "MERGED" {
                State::Merged
            } else if raw == "CLOSED" {
                State::Closed
            } else {
                State::Open
            };
            hits.push(SearchHit {
                repo,
                kind: if is_pr {
                    ItemKind::PullRequest
                } else {
                    ItemKind::Issue
                },
                number,
                title: gs(n, &["title"]),
                state,
                author: author(n),
                updated_at: gs(n, &["updatedAt"]),
                comment_count: gu(n, &["comments", "totalCount"]) as u32,
            });
        }
        Ok((total, hits))
    }

    /// REST 拉取通知收件箱
    pub fn notifications(&self, all: bool) -> Result<Vec<Notification>, String> {
        let url = format!("https://api.github.com/notifications?per_page=50&all={all}");
        let resp = match self
            .agent
            .get(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
        {
            Ok(r) => r,
            Err(ureq::Error::Status(403, _)) => {
                return Err("当前凭据缺少 notifications 权限（需在 GitHub token 中勾选 notifications）".to_string());
            }
            Err(e) => return Err(format!("拉取通知失败：{e}")),
        };

        let arr: Vec<Value> = resp
            .into_json()
            .map_err(|e| format!("通知解析失败：{e}"))?;

        let out = arr
            .iter()
            .map(|v| {
                let subj_url = gs(v, &["subject", "url"]);
                let number = subj_url
                    .rsplit('/')
                    .next()
                    .and_then(|s| s.parse::<u64>().ok());
                Notification {
                    id: gs(v, &["id"]),
                    repo: gs(v, &["repository", "full_name"]),
                    title: gs(v, &["subject", "title"]),
                    subject_type: gs(v, &["subject", "type"]),
                    number,
                    reason: gs(v, &["reason"]),
                    unread: get(v, &["unread"]).and_then(|x| x.as_bool()).unwrap_or(false),
                    updated_at: gs(v, &["updated_at"]),
                }
            })
            .collect();
        Ok(out)
    }

    /// 标为已读（PATCH /notifications/threads/{id}）
    pub fn mark_thread_read(&self, thread_id: &str) -> Result<(), String> {
        let url = format!("https://api.github.com/notifications/threads/{thread_id}");
        match self
            .agent
            .patch(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
        {
            Ok(_) => Ok(()),
            Err(e) => Err(format!("标为已读失败：{e}")),
        }
    }

    fn rest_err(action: &str, err: ureq::Error) -> String {
        match err {
            ureq::Error::Status(code, resp) => {
                let body: Value = resp.into_json().unwrap_or(Value::Null);
                let msg = gs(&body, &["message"]);
                let hint = match code {
                    401 => "凭据无效或已过期",
                    403 => "没有写权限或 token 缺少对应权限",
                    404 => "目标不存在或没有访问权限",
                    422 => "参数校验失败",
                    _ => "请求被拒绝",
                };
                if msg.is_empty() {
                    format!("{action}失败（HTTP {code}：{hint}）")
                } else {
                    format!("{action}失败（HTTP {code}：{hint}，{msg}）")
                }
            }
            e => format!("{action}失败：{e}"),
        }
    }

    /// 发表评论（POST /repos/{owner}/{name}/issues/{number}/comments）
    pub fn add_comment(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        body: &str,
    ) -> Result<Comment, String> {
        let url = format!(
            "https://api.github.com/repos/{owner}/{name}/issues/{number}/comments"
        );
        let resp = self
            .agent
            .post(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .send_json(json!({ "body": body }))
            .map_err(|e| Self::rest_err("发表评论", e))?;
        let v: Value = resp
            .into_json()
            .map_err(|e| format!("评论响应解析失败：{e}"))?;
        let user = gs(&v, &["user", "login"]);
        Ok(Comment {
            author: if user.is_empty() {
                "ghost".to_string()
            } else {
                user
            },
            body: gs(&v, &["body"]),
            created_at: gs(&v, &["created_at"]),
        })
    }

    /// 关闭或重新打开 Issue / PR（PATCH /repos/{owner}/{name}/issues/{number}）
    pub fn set_issue_state(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        open: bool,
    ) -> Result<State, String> {
        let url = format!("https://api.github.com/repos/{owner}/{name}/issues/{number}");
        let state_str = if open { "open" } else { "closed" };
        self.agent
            .patch(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .send_json(json!({ "state": state_str }))
            .map_err(|e| Self::rest_err(if open { "重新打开" } else { "关闭" }, e))?;
        Ok(if open { State::Open } else { State::Closed })
    }

    /// 新建 Issue（POST /repos/{owner}/{name}/issues）
    pub fn create_issue(
        &self,
        owner: &str,
        name: &str,
        title: &str,
        body: &str,
    ) -> Result<u64, String> {
        let url = format!("https://api.github.com/repos/{owner}/{name}/issues");
        let resp = self
            .agent
            .post(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .send_json(json!({ "title": title, "body": body }))
            .map_err(|e| Self::rest_err("创建 Issue", e))?;
        let v: Value = resp
            .into_json()
            .map_err(|e| format!("创建 Issue 响应解析失败：{e}"))?;
        let num = gu(&v, &["number"]);
        if num == 0 {
            return Err("创建 Issue 成功但未返回编号".to_string());
        }
        Ok(num)
    }

    /// 拉取仓库全部标签（只读：GET /repos/{owner}/{name}/labels?per_page=100）
    pub fn repo_labels(&self, owner: &str, name: &str) -> Result<Vec<Label>, String> {
        let url = format!("https://api.github.com/repos/{owner}/{name}/labels?per_page=100");
        let resp = self
            .agent
            .get(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(|e| Self::rest_err("拉取仓库标签", e))?;
        let arr: Vec<Value> = resp
            .into_json()
            .map_err(|e| format!("仓库标签解析失败：{e}"))?;
        Ok(arr
            .iter()
            .map(|l| Label {
                name: gs(l, &["name"]),
                color: gs(l, &["color"]),
            })
            .filter(|l| !l.name.is_empty())
            .collect())
    }

    /// 替换 Issue / PR 标签（PUT /repos/{owner}/{name}/issues/{number}/labels）
    pub fn set_issue_labels(
        &self,
        owner: &str,
        name: &str,
        number: u64,
        labels: &[String],
    ) -> Result<Vec<Label>, String> {
        let url = format!(
            "https://api.github.com/repos/{owner}/{name}/issues/{number}/labels"
        );
        let resp = self
            .agent
            .put(&url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .send_json(json!({ "labels": labels }))
            .map_err(|e| Self::rest_err("更新标签", e))?;
        let arr: Vec<Value> = resp
            .into_json()
            .map_err(|e| format!("标签响应解析失败：{e}"))?;
        Ok(arr
            .iter()
            .map(|l| Label {
                name: gs(l, &["name"]),
                color: gs(l, &["color"]),
            })
            .filter(|l| !l.name.is_empty())
            .collect())
    }

    fn parse_tree_entries(v: Option<&Value>) -> Vec<TreeEntry> {
        let mut entries: Vec<TreeEntry> = v
            .and_then(|t| t.get("entries"))
            .and_then(|e| e.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|e| TreeEntry {
                        name: gs(e, &["name"]),
                        is_dir: gs(e, &["type"]) == "tree",
                        size: gu(e, &["object", "byteSize"]),
                    })
                    .filter(|e| !e.name.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        entries
    }

    fn parse_pinned_repo(n: &Value) -> Option<PinnedRepo> {
        let name_with_owner = gs(n, &["nameWithOwner"]);
        if name_with_owner.is_empty() {
            return None;
        }
        let lang = get(n, &["primaryLanguage"])
            .filter(|x| !x.is_null())
            .map(|l| (gs(l, &["name"]), gs(l, &["color"])));
        Some(PinnedRepo {
            name_with_owner,
            description: gs(n, &["description"]),
            is_private: get(n, &["isPrivate"])
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            stars: gu(n, &["stargazerCount"]) as u32,
            lang,
        })
    }

    /// 仓库首页：一次 GraphQL 拉取元信息 + 根目录树 + README
    pub fn repo_home(&self, owner: &str, name: &str) -> Result<RepoHome, String> {
        let data = self.post(Q_REPO_HOME, json!({ "owner": owner, "name": name }))?;
        let Some(repo) = get(&data, &["repository"]).filter(|x| !x.is_null()) else {
            return Err(format!("仓库 {owner}/{name} 不存在或没有权限"));
        };

        let spdx = gs(repo, &["licenseInfo", "spdxId"]);
        let license = if !spdx.is_empty() && spdx != "NOASSERTION" {
            spdx
        } else {
            gs(repo, &["licenseInfo", "name"])
        };
        let topics = get(repo, &["repositoryTopics", "nodes"])
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .map(|t| gs(t, &["topic", "name"]))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let (readme, readme_name) = if let Some(t) = get(repo, &["readmeMd", "text"]).and_then(|x| x.as_str()) {
            (Some(t.to_string()), "README.md".to_string())
        } else if let Some(t) = get(repo, &["readmeLower", "text"]).and_then(|x| x.as_str()) {
            (Some(t.to_string()), "readme.md".to_string())
        } else if let Some(t) = get(repo, &["readmePlain", "text"]).and_then(|x| x.as_str()) {
            (Some(t.to_string()), "README".to_string())
        } else {
            (None, String::new())
        };

        let latest_release = get(repo, &["latestRelease", "tagName"])
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());

        Ok(RepoHome {
            default_branch: {
                let b = gs(repo, &["defaultBranchRef", "name"]);
                if b.is_empty() { "main".to_string() } else { b }
            },
            description: gs(repo, &["description"]),
            homepage_url: gs(repo, &["homepageUrl"]),
            stars: gu(repo, &["stargazerCount"]) as u32,
            forks: gu(repo, &["forkCount"]) as u32,
            watchers: gu(repo, &["watchers", "totalCount"]) as u32,
            license,
            topics,
            latest_release,
            entries: Self::parse_tree_entries(get(repo, &["tree"])),
            readme,
            readme_name,
        })
    }

    /// 仓库目录或文件对象（`HEAD:src` 或 `HEAD:src/main.rs`）
    pub fn repo_object(&self, owner: &str, name: &str, expr: &str) -> Result<RepoObject, String> {
        let data = self.post(
            Q_REPO_OBJECT,
            json!({ "owner": owner, "name": name, "expr": expr }),
        )?;
        let Some(obj) = get(&data, &["repository", "object"]).filter(|x| !x.is_null()) else {
            return Err(format!("找不到路径 {expr}"));
        };
        if gs(obj, &["__typename"]) == "Tree" {
            Ok(RepoObject::Dir(Self::parse_tree_entries(Some(obj))))
        } else {
            let name = expr.rsplit('/').next().unwrap_or(expr).to_string();
            let is_binary = get(obj, &["isBinary"]).and_then(|x| x.as_bool()).unwrap_or(false);
            let text = get(obj, &["text"]).and_then(|x| x.as_str()).map(|s| s.to_string());
            let size = gu(obj, &["byteSize"]);
            Ok(RepoObject::File {
                name,
                text,
                is_binary,
                size,
            })
        }
    }

    /// 个人主页资料、置顶/热门仓库与贡献热力图
    pub fn viewer_profile(&self) -> Result<UserProfile, String> {
        let data = self.post(Q_VIEWER_PROFILE, json!({}))?;
        let Some(v) = get(&data, &["viewer"]).filter(|x| !x.is_null()) else {
            return Err("无法读取个人资料".to_string());
        };
        let pinned = get(v, &["pinnedItems", "nodes"])
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().filter_map(Self::parse_pinned_repo).collect())
            .unwrap_or_default();
        let top_repos = get(v, &["topRepos", "nodes"])
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().filter_map(Self::parse_pinned_repo).collect())
            .unwrap_or_default();

        let cc = get(v, &["contributionsCollection"]);
        let cal = cc.and_then(|c| c.get("contributionCalendar"));
        let total = cal
            .and_then(|c| c.get("totalContributions"))
            .and_then(|x| x.as_u64())
            .unwrap_or(0) as u32;
        let weeks = cal
            .and_then(|c| c.get("weeks"))
            .and_then(|x| x.as_array())
            .map(|ws| {
                ws.iter()
                    .map(|w| {
                        w.get("contributionDays")
                            .and_then(|x| x.as_array())
                            .map(|ds| {
                                ds.iter()
                                    .map(|d| {
                                        let level = match gs(d, &["contributionLevel"]).as_str() {
                                            "FIRST_QUARTILE" => 1,
                                            "SECOND_QUARTILE" => 2,
                                            "THIRD_QUARTILE" => 3,
                                            "FOURTH_QUARTILE" => 4,
                                            _ => 0,
                                        };
                                        ContribDay {
                                            date: gs(d, &["date"]),
                                            count: gu(d, &["contributionCount"]) as u32,
                                            level,
                                        }
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default();

        let commits_by_repo = cc
            .and_then(|c| c.get("commitContributionsByRepository"))
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let name = gs(item, &["repository", "nameWithOwner"]);
                        if name.is_empty() {
                            return None;
                        }
                        Some(ContribRepoActivity {
                            name_with_owner: name,
                            count: gu(item, &["contributions", "totalCount"]) as u32,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        let created_repos = cc
            .and_then(|c| c.get("repositoryContributions"))
            .and_then(|x| x.get("nodes"))
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let repo = item.get("repository")?;
                        let name = gs(repo, &["nameWithOwner"]);
                        if name.is_empty() {
                            return None;
                        }
                        let lang = get(repo, &["primaryLanguage"])
                            .filter(|x| !x.is_null())
                            .map(|l| (gs(l, &["name"]), gs(l, &["color"])));
                        Some(CreatedRepoActivity {
                            name_with_owner: name,
                            occurred_at: gs(item, &["occurredAt"]),
                            lang,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(UserProfile {
            login: gs(v, &["login"]),
            name: gs(v, &["name"]),
            bio: gs(v, &["bio"]),
            company: gs(v, &["company"]),
            location: gs(v, &["location"]),
            website_url: gs(v, &["websiteUrl"]),
            followers: gu(v, &["followers", "totalCount"]) as u32,
            following: gu(v, &["following", "totalCount"]) as u32,
            repo_count: gu(v, &["repositories", "totalCount"]) as u32,
            pinned,
            top_repos,
            contributions: ContributionSummary {
                total,
                weeks,
                commits_by_repo,
                created_repos,
            },
        })
    }

    /// 个人 Star 仓库列表
    pub fn viewer_stars(&self) -> Result<Vec<StarredRepo>, String> {
        let data = self.post(Q_VIEWER_STARS, json!({}))?;
        let nodes = get(&data, &["viewer", "starredRepositories", "nodes"])
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(nodes
            .iter()
            .map(|n| {
                let lang = get(n, &["primaryLanguage"])
                    .filter(|x| !x.is_null())
                    .map(|l| (gs(l, &["name"]), gs(l, &["color"])));
                StarredRepo {
                    name_with_owner: gs(n, &["nameWithOwner"]),
                    description: gs(n, &["description"]),
                    stars: gu(n, &["stargazerCount"]) as u32,
                    updated_at: gs(n, &["updatedAt"]),
                    lang,
                }
            })
            .filter(|r| !r.name_with_owner.is_empty())
            .collect())
    }

    /// 个人 Gists
    pub fn viewer_gists(&self) -> Result<Vec<GistItem>, String> {
        let data = self.post(Q_VIEWER_GISTS, json!({}))?;
        let nodes = get(&data, &["viewer", "gists", "nodes"])
            .and_then(|x| x.as_array())
            .cloned()
            .unwrap_or_default();
        Ok(nodes
            .iter()
            .map(|n| {
                let files = get(n, &["files"])
                    .and_then(|x| x.as_array())
                    .map(|arr| {
                        arr.iter()
                            .map(|f| GistFile {
                                name: gs(f, &["name"]),
                                size: gu(f, &["size"]),
                                text: gs(f, &["text"]),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                GistItem {
                    id: gs(n, &["name"]),
                    description: gs(n, &["description"]),
                    is_public: get(n, &["isPublic"]).and_then(|x| x.as_bool()).unwrap_or(true),
                    updated_at: gs(n, &["updatedAt"]),
                    files,
                }
            })
            .collect())
    }

    fn rest_get_json(&self, url: &str) -> Result<Value, String> {
        let resp = self
            .agent
            .get(url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .map_err(|e| Self::rest_err("请求接口", e))?;
        resp.into_json()
            .map_err(|e| format!("响应解析失败：{e}"))
    }

    fn rest_get_raw(&self, url: &str) -> Option<String> {
        let resp = self
            .agent
            .get(url)
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github.raw+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .call()
            .ok()?;
        let text = resp.into_string().ok()?;
        if text.trim().is_empty() { None } else { Some(text) }
    }

    /// 所属组织列表（优先走公开 `/users/{login}/orgs` 以兼容无 `read:org` scope 的 token，再尽力合并 `/user/orgs`）
    pub fn viewer_orgs(&self, login: &str) -> Result<Vec<OrgItem>, String> {
        let resolved_login = if login.trim().is_empty() {
            let u = self.rest_get_json("https://api.github.com/user")?;
            gs(&u, &["login"])
        } else {
            login.trim().to_string()
        };
        if resolved_login.is_empty() {
            return Err("无法获取当前用户登录名".to_string());
        }

        let mut raw_orgs: Vec<Value> = Vec::new();
        let pub_url = format!("https://api.github.com/users/{resolved_login}/orgs?per_page=30");
        match self.rest_get_json(&pub_url) {
            Ok(Value::Array(arr)) => raw_orgs.extend(arr),
            Ok(_) => {}
            Err(e) => {
                // 如果公开列表报错，再尝试 /user/orgs
                if let Ok(Value::Array(arr)) =
                    self.rest_get_json("https://api.github.com/user/orgs?per_page=30")
                {
                    raw_orgs.extend(arr);
                } else {
                    return Err(e);
                }
            }
        }

        // 尽力合并 /user/orgs（若 token 有 read:org 则可拿到私有成员关系；无权限时静默忽略）
        if let Ok(Value::Array(arr)) =
            self.rest_get_json("https://api.github.com/user/orgs?per_page=30")
        {
            for o in arr {
                let lg = gs(&o, &["login"]);
                if !lg.is_empty()
                    && !raw_orgs
                        .iter()
                        .any(|x| gs(x, &["login"]).eq_ignore_ascii_case(&lg))
                {
                    raw_orgs.push(o);
                }
            }
        }

        let mut out = Vec::new();
        for o in raw_orgs.into_iter().take(15) {
            let org_login = gs(&o, &["login"]);
            if org_login.is_empty() {
                continue;
            }
            let detail_url = format!("https://api.github.com/orgs/{org_login}");
            let detail = self.rest_get_json(&detail_url).ok();
            let pick_str = |k: &str| -> String {
                detail
                    .as_ref()
                    .map(|d| gs(d, &[k]))
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| gs(&o, &[k]))
            };
            let avatar_url = pick_str("avatar_url");
            let description = pick_str("description");
            let name = {
                let n = pick_str("name");
                if n.is_empty() { org_login.clone() } else { n }
            };
            let public_repos = detail.as_ref().map(|d| gu(d, &["public_repos"]) as u32).unwrap_or(0);
            let followers = detail.as_ref().map(|d| gu(d, &["followers"]) as u32).unwrap_or(0);

            // 尽力获取当前用户在组织中的角色（需 read:org；无权限时静默为 None）
            let role = self
                .rest_get_json(&format!(
                    "https://api.github.com/user/memberships/orgs/{org_login}"
                ))
                .ok()
                .map(|m| gs(&m, &["role"]))
                .filter(|r| !r.is_empty());

            let repos_url =
                format!("https://api.github.com/orgs/{org_login}/repos?sort=pushed&per_page=6");
            let repos = match self.rest_get_json(&repos_url) {
                Ok(Value::Array(arr)) => arr
                    .into_iter()
                    .filter_map(|r| {
                        let full = gs(&r, &["full_name"]);
                        if full.is_empty() {
                            return None;
                        }
                        let lang_name = gs(&r, &["language"]);
                        let lang = if lang_name.is_empty() {
                            None
                        } else {
                            let col = lang_color(&lang_name).to_string();
                            Some((lang_name, col))
                        };
                        Some(PinnedRepo {
                            name_with_owner: full,
                            description: gs(&r, &["description"]),
                            is_private: get(&r, &["private"])
                                .and_then(|x| x.as_bool())
                                .unwrap_or(false),
                            stars: gu(&r, &["stargazers_count"]) as u32,
                            lang,
                        })
                    })
                    .collect(),
                _ => Vec::new(),
            };
            out.push(OrgItem {
                login: org_login,
                name,
                description,
                avatar_url,
                public_repos,
                followers,
                role,
                repos,
            });
        }
        Ok(out)
    }

    /// 组织主页详情（资料 + 全量仓库 + 成员 + 组织 profile README）
    pub fn org_detail(&self, org_login: &str) -> Result<OrgDetail, String> {
        let login_clean = org_login.trim();
        if login_clean.is_empty() {
            return Err("组织名不能为空".to_string());
        }
        let info = self.rest_get_json(&format!("https://api.github.com/orgs/{login_clean}"))?;
        let login = {
            let l = gs(&info, &["login"]);
            if l.is_empty() { login_clean.to_string() } else { l }
        };
        let name = {
            let n = gs(&info, &["name"]);
            if n.is_empty() { login.clone() } else { n }
        };
        let html_url = {
            let u = gs(&info, &["html_url"]);
            if u.is_empty() { format!("https://github.com/{login}") } else { u }
        };

        let repos_url = format!("https://api.github.com/orgs/{login}/repos?sort=pushed&per_page=100");
        let repos = match self.rest_get_json(&repos_url) {
            Ok(Value::Array(arr)) => arr
                .into_iter()
                .filter_map(|r| {
                    let full = gs(&r, &["full_name"]);
                    if full.is_empty() {
                        return None;
                    }
                    let rname = {
                        let n = gs(&r, &["name"]);
                        if n.is_empty() { full.clone() } else { n }
                    };
                    let lang_name = gs(&r, &["language"]);
                    let lang = if lang_name.is_empty() {
                        None
                    } else {
                        let col = lang_color(&lang_name).to_string();
                        Some((lang_name, col))
                    };
                    let topics = get(&r, &["topics"])
                        .and_then(|x| x.as_array())
                        .map(|list| {
                            list.iter()
                                .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                .collect()
                        })
                        .unwrap_or_default();
                    let license = {
                        let spdx = gs(&r, &["license", "spdx_id"]);
                        if !spdx.is_empty() && spdx != "NOASSERTION" {
                            spdx
                        } else {
                            gs(&r, &["license", "name"])
                        }
                    };
                    let updated_at = {
                        let p = gs(&r, &["pushed_at"]);
                        if p.is_empty() { gs(&r, &["updated_at"]) } else { p }
                    };
                    Some(OrgRepoItem {
                        name: rname,
                        name_with_owner: full,
                        description: gs(&r, &["description"]),
                        is_private: get(&r, &["private"]).and_then(|x| x.as_bool()).unwrap_or(false),
                        is_archived: get(&r, &["archived"]).and_then(|x| x.as_bool()).unwrap_or(false),
                        is_fork: get(&r, &["fork"]).and_then(|x| x.as_bool()).unwrap_or(false),
                        stars: gu(&r, &["stargazers_count"]) as u32,
                        forks: gu(&r, &["forks_count"]) as u32,
                        open_issues: gu(&r, &["open_issues_count"]) as u32,
                        updated_at,
                        lang,
                        topics,
                        license,
                    })
                })
                .collect(),
            _ => Vec::new(),
        };

        let mut members: Vec<OrgMember> = Vec::new();
        for url in [
            format!("https://api.github.com/orgs/{login}/public_members?per_page=30"),
            format!("https://api.github.com/orgs/{login}/members?per_page=30"),
        ] {
            if let Ok(Value::Array(arr)) = self.rest_get_json(&url) {
                for m in arr {
                    let ml = gs(&m, &["login"]);
                    if ml.is_empty()
                        || members.iter().any(|x| x.login.eq_ignore_ascii_case(&ml))
                    {
                        continue;
                    }
                    let html = {
                        let h = gs(&m, &["html_url"]);
                        if h.is_empty() { format!("https://github.com/{ml}") } else { h }
                    };
                    members.push(OrgMember {
                        login: ml,
                        avatar_url: gs(&m, &["avatar_url"]),
                        html_url: html,
                    });
                }
            }
        }

        let readme = self.rest_get_raw(&format!(
            "https://api.github.com/repos/{login}/.github/contents/profile/README.md"
        ));

        Ok(OrgDetail {
            login,
            name,
            description: gs(&info, &["description"]),
            avatar_url: gs(&info, &["avatar_url"]),
            html_url,
            blog: gs(&info, &["blog"]),
            location: gs(&info, &["location"]),
            email: gs(&info, &["email"]),
            twitter: gs(&info, &["twitter_username"]),
            is_verified: get(&info, &["is_verified"])
                .and_then(|x| x.as_bool())
                .unwrap_or(false),
            public_repos: gu(&info, &["public_repos"]) as u32,
            followers: gu(&info, &["followers"]) as u32,
            created_at: gs(&info, &["created_at"]),
            readme,
            repos,
            members,
        })
    }

    /// 更新当前 GitHub 账号个人资料（PATCH /user）
    pub fn update_profile(
        &self,
        name: &str,
        bio: &str,
        company: &str,
        location: &str,
        blog: &str,
    ) -> Result<(), String> {
        self.agent
            .patch("https://api.github.com/user")
            .set("Authorization", &format!("bearer {}", self.token))
            .set("User-Agent", UA)
            .set("Accept", "application/vnd.github+json")
            .set("X-GitHub-Api-Version", "2022-11-28")
            .send_json(json!({
                "name": name,
                "bio": bio,
                "company": company,
                "location": location,
                "blog": blog,
            }))
            .map_err(|e| Self::rest_err("保存个人资料", e))?;
        Ok(())
    }

    /// 仓库分支列表（GET /repos/{owner}/{name}/branches?per_page=50）
    pub fn repo_branches(&self, owner: &str, name: &str) -> Result<Vec<String>, String> {
        let url = format!("https://api.github.com/repos/{owner}/{name}/branches?per_page=50");
        let v = self.rest_get_json(&url)?;
        let arr = v.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .filter_map(|b| {
                let s = gs(&b, &["name"]);
                if s.is_empty() { None } else { Some(s) }
            })
            .collect())
    }

    /// 切换分支后拉取该分支根目录文件树与 README
    pub fn repo_branch_root(
        &self,
        owner: &str,
        name: &str,
        branch: &str,
    ) -> Result<(Vec<TreeEntry>, Option<String>, String), String> {
        let data = self.post(
            Q_REPO_BRANCH_ROOT,
            json!({
                "owner": owner,
                "name": name,
                "treeExpr": format!("{branch}:"),
                "mdExpr": format!("{branch}:README.md"),
                "lowerExpr": format!("{branch}:readme.md"),
                "plainExpr": format!("{branch}:README"),
            }),
        )?;
        let Some(repo) = get(&data, &["repository"]).filter(|x| !x.is_null()) else {
            return Err(format!("仓库 {owner}/{name} 分支 {branch} 读取失败"));
        };
        let entries = Self::parse_tree_entries(get(repo, &["tree"]));
        let (readme, readme_name) = if let Some(t) = get(repo, &["readmeMd", "text"]).and_then(|x| x.as_str()) {
            (Some(t.to_string()), "README.md".to_string())
        } else if let Some(t) = get(repo, &["readmeLower", "text"]).and_then(|x| x.as_str()) {
            (Some(t.to_string()), "readme.md".to_string())
        } else if let Some(t) = get(repo, &["readmePlain", "text"]).and_then(|x| x.as_str()) {
            (Some(t.to_string()), "README".to_string())
        } else {
            (None, String::new())
        };
        Ok((entries, readme, readme_name))
    }

    /// 仓库 Releases 列表（GET /repos/{owner}/{name}/releases?per_page=10）
    pub fn repo_releases(&self, owner: &str, name: &str) -> Result<Vec<ReleaseItem>, String> {
        let url = format!("https://api.github.com/repos/{owner}/{name}/releases?per_page=10");
        let v = self.rest_get_json(&url)?;
        let arr = v.as_array().cloned().unwrap_or_default();
        Ok(arr
            .into_iter()
            .filter_map(|r| {
                let tag = gs(&r, &["tag_name"]);
                if tag.is_empty() {
                    return None;
                }
                let name = {
                    let n = gs(&r, &["name"]);
                    if n.is_empty() { tag.clone() } else { n }
                };
                let assets = get(&r, &["assets"])
                    .and_then(|x| x.as_array())
                    .map(|list| {
                        list.iter()
                            .filter_map(|a| {
                                let aname = gs(a, &["name"]);
                                let dl = gs(a, &["browser_download_url"]);
                                if aname.is_empty() || dl.is_empty() {
                                    return None;
                                }
                                Some(ReleaseAsset {
                                    name: aname,
                                    size: gu(a, &["size"]),
                                    download_url: dl,
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(ReleaseItem {
                    tag,
                    name,
                    body: gs(&r, &["body"]),
                    published_at: gs(&r, &["published_at"]),
                    is_prerelease: get(&r, &["prerelease"]).and_then(|x| x.as_bool()).unwrap_or(false),
                    html_url: gs(&r, &["html_url"]),
                    assets,
                })
            })
            .collect())
    }
}

fn lang_color(lang: &str) -> &'static str {
    match lang {
        "Rust" => "#dea584",
        "JavaScript" => "#f1e05a",
        "TypeScript" => "#3178c6",
        "Python" => "#3572A5",
        "C" => "#555555",
        "C++" => "#f34b7d",
        "Go" => "#00ADD8",
        "HTML" => "#e34c26",
        "CSS" => "#563d7c",
        "Shell" => "#89e051",
        "Vue" => "#41b883",
        "C#" => "#178600",
        "Java" => "#b07219",
        "Kotlin" => "#A97BFF",
        "Swift" => "#F05138",
        "PowerShell" => "#012456",
        "Batchfile" => "#C1F12E",
        _ => "#8b949e",
    }
}
