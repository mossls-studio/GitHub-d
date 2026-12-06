//! 轻量状态持久化：上次选的仓库、明暗主题。
//!
//! 只存非敏感的小字段，放 `%LOCALAPPDATA%\github-d\state.json`。
//! 冷启动时用它并行预取「上次那个仓库」的列表，省掉一整个请求往返。

use serde_json::{json, Value};

#[derive(Clone, Debug, Default)]
pub struct State {
    pub last_repo: Option<String>,
    pub dark: Option<bool>,
    pub recent_repos: Vec<String>,
}

fn path() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let mut p = std::path::PathBuf::from(base);
    p.push("github-d");
    p.push("state.json");
    Some(p)
}

pub fn load() -> State {
    let Some(p) = path() else {
        return State::default();
    };
    let Ok(txt) = std::fs::read_to_string(&p) else {
        return State::default();
    };
    let Ok(v) = serde_json::from_str::<Value>(&txt) else {
        return State::default();
    };
    State {
        last_repo: v
            .get("last_repo")
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string()),
        dark: v.get("dark").and_then(|x| x.as_bool()),
        recent_repos: v
            .get("recent_repos")
            .and_then(|x| x.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .take(12)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub fn save(state: &State) {
    let Some(p) = path() else {
        return;
    };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let v = json!({
        "last_repo": state.last_repo,
        "dark": state.dark,
        "recent_repos": state.recent_repos,
    });
    let _ = std::fs::write(&p, v.to_string());
}
