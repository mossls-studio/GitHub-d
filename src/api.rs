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
      nodes {
        number title state updatedAt
        author { login }
        comments { totalCount }
        labels(first: 6) { nodes { name color } }
      }
    }
    pullRequests(first: 60, states: $prStates, orderBy: {field: UPDATED_AT, direction: DESC}) {
      totalCount
      nodes {
        number title state isDraft updatedAt
        author { login }
        comments { totalCount }
        labels(first: 6) { nodes { name color } }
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

/// 从本机凭据管理器取 GitHub token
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

    /// 一次请求拿完侧栏：登录名 + 仓库列表（含 star / open issue / open PR 计数）
    pub fn repos(&self) -> Result<(String, Vec<Repo>), String> {
        let data = self.post(Q_REPOS, json!({}))?;
        if get(&data, &["viewer"]).map(|x| x.is_null()).unwrap_or(true) {
            return Err("拿不到 viewer：token 可能已失效".to_string());
        }
        let login = gs(&data, &["viewer", "login"]);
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

        Ok((login, repos))
    }

    /// 一次请求拿完列表：issue 与 PR 同屏
    pub fn items(
        &self,
        owner: &str,
        name: &str,
        open_only: bool,
        closed_only: bool,
    ) -> Result<ItemsPayload, String> {
        let issue_states = if open_only {
            json!(["OPEN"])
        } else if closed_only {
            json!(["CLOSED"])
        } else {
            json!(["OPEN", "CLOSED"])
        };
        let pr_states = if open_only {
            json!(["OPEN"])
        } else if closed_only {
            json!(["CLOSED", "MERGED"])
        } else {
            json!(["OPEN", "CLOSED", "MERGED"])
        };

        let data = self.post(
            Q_ITEMS,
            json!({
                "owner": owner,
                "name": name,
                "issueStates": issue_states,
                "prStates": pr_states,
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

        if let Some(arr) = get(&data, &["repository", "issues", "nodes"]).and_then(|x| x.as_array()) {
            for n in arr {
                out.items.push(Item {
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
                });
            }
        }

        if let Some(arr) =
            get(&data, &["repository", "pullRequests", "nodes"]).and_then(|x| x.as_array())
        {
            for n in arr {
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
                out.items.push(Item {
                    kind: ItemKind::PullRequest,
                    number: gu(n, &["number"]),
                    title: gs(n, &["title"]),
                    state,
                    author: author(n),
                    updated_at: gs(n, &["updatedAt"]),
                    comment_count: gu(n, &["comments", "totalCount"]) as u32,
                    labels: labels(n),
                });
            }
        }

        out.items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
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
}
