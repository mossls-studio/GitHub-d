//! 本地磁盘缓存（stale-while-revalidate）。
//!
//! 放 `%LOCALAPPDATA%\github-d\cache.json`：冷启动首帧直接显示上次的仓库列表
//! 与选中仓库的 issue/PR 列表，后台静默拉最新数据再无感替换。

use crate::model::{ItemsPayload, Repo};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Cache {
    pub login: String,
    pub repos: Vec<Repo>,
    pub items_repo: String,
    pub items: ItemsPayload,
}

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let mut p = PathBuf::from(base);
    p.push("github-d");
    p.push("cache.json");
    Some(p)
}

pub fn load() -> Option<Cache> {
    let p = path()?;
    let bytes = std::fs::read(&p).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save_async(cache: Cache) {
    std::thread::spawn(move || {
        let Some(p) = path() else {
            return;
        };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let Ok(bytes) = serde_json::to_vec(&cache) else {
            return;
        };
        let tmp = p.with_extension("json.tmp");
        if std::fs::write(&tmp, &bytes).is_ok() {
            if std::fs::rename(&tmp, &p).is_ok() {
                return;
            }
            let _ = std::fs::remove_file(&tmp);
        }
        let _ = std::fs::write(&p, &bytes);
    });
}
