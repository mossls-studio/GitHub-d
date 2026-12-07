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
    pub win_size: Option<[f32; 2]>,
    pub win_pos: Option<[f32; 2]>,
    pub maximized: Option<bool>,
    pub translate: crate::translate::TranslateConfig,
    pub layout: crate::dock::WorkspaceState,
    pub ui_scale: Option<f32>,
    pub ui_lang: Option<crate::i18n::UiLang>,
    pub default_tab: Option<String>,
    pub download: crate::download::DownloadConfig,
}

/// 跨平台应用数据目录：
/// - Windows: `%LOCALAPPDATA%\github-d`
/// - macOS: `~/Library/Application Support/github-d`
/// - Linux/Unix: `$XDG_DATA_HOME/github-d` 或 `~/.local/share/github-d`
pub fn app_data_dir() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let base = std::env::var_os("LOCALAPPDATA")?;
        let mut p = std::path::PathBuf::from(base);
        p.push("github-d");
        return Some(p);
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        let mut p = std::path::PathBuf::from(home);
        p.push("Library");
        p.push("Application Support");
        p.push("github-d");
        return Some(p);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
            let mut p = std::path::PathBuf::from(xdg);
            p.push("github-d");
            return Some(p);
        }
        let home = std::env::var_os("HOME")?;
        let mut p = std::path::PathBuf::from(home);
        p.push(".local");
        p.push("share");
        p.push("github-d");
        return Some(p);
    }
    #[cfg(not(any(windows, unix)))]
    {
        None
    }
}

pub fn avatar_cache_path() -> Option<std::path::PathBuf> {
    let mut p = app_data_dir()?;
    p.push("avatar256.bin");
    Some(p)
}

pub fn load_avatar_bytes() -> Option<Vec<u8>> {
    std::fs::read(avatar_cache_path()?).ok()
}

pub fn save_avatar_bytes(bytes: &[u8]) {
    let Some(p) = avatar_cache_path() else {
        return;
    };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&p, bytes);
}

fn read_pair(v: &Value, key: &str) -> Option<[f32; 2]> {
    let arr = v.get(key)?.as_array()?;
    if arr.len() != 2 {
        return None;
    }
    let a = arr[0].as_f64()? as f32;
    let b = arr[1].as_f64()? as f32;
    if a.is_finite() && b.is_finite() {
        Some([a, b])
    } else {
        None
    }
}

fn path() -> Option<std::path::PathBuf> {
    let mut p = app_data_dir()?;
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
        win_size: read_pair(&v, "win_size"),
        win_pos: read_pair(&v, "win_pos"),
        maximized: v.get("maximized").and_then(|x| x.as_bool()),
        translate: v
            .get("translate")
            .and_then(|x| serde_json::from_value(x.clone()).ok())
            .unwrap_or_default(),
        layout: {
            let mut ws: crate::dock::WorkspaceState = v
                .get("layout")
                .and_then(|x| serde_json::from_value(x.clone()).ok())
                .unwrap_or_default();
            ws.ensure_valid();
            ws
        },
        ui_scale: v
            .get("ui_scale")
            .and_then(|x| x.as_f64())
            .map(|f| f as f32),
        ui_lang: v
            .get("ui_lang")
            .and_then(|x| x.as_str())
            .and_then(crate::i18n::UiLang::from_code),
        default_tab: v
            .get("default_tab")
            .and_then(|x| x.as_str())
            .map(|s| s.to_string()),
        download: {
            let mut dc: crate::download::DownloadConfig = v
                .get("download")
                .and_then(|x| serde_json::from_value(x.clone()).ok())
                .unwrap_or_default();
            if dc.default_dir.trim().is_empty() {
                dc.default_dir = crate::download::default_download_dir();
            }
            dc
        },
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
        "win_size": state.win_size,
        "win_pos": state.win_pos,
        "maximized": state.maximized,
        "translate": state.translate,
        "layout": state.layout,
        "ui_scale": state.ui_scale,
        "ui_lang": state.ui_lang.map(|l| l.code()),
        "default_tab": state.default_tab,
        "download": state.download,
    });
    let _ = std::fs::write(&p, v.to_string());
}
