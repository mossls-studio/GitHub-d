//! 本地 SQLite 缓存（WAL 模式 + 后台异步写线程）。
//!
//! 放 `%LOCALAPPDATA%\github-d\cache.db`：
//! - `meta`：账号登录名与仓库列表
//! - `items_cache`：按 `(repo, filter)` 缓存 issue/PR 列表与分页游标
//! - `detail_cache`：按 `(repo, number)` 缓存已打开过的详情与评论

use crate::model::{Detail, ItemsPayload, PrFile, Repo, RepoHome, Viewer};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Sender};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize)]
struct ReposEntry {
    login: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    avatar_url: String,
    repos: Vec<Repo>,
}

enum WriteOp {
    Repos {
        viewer: Viewer,
        repos: Vec<Repo>,
    },
    Items {
        repo: String,
        filter: u8,
        payload: ItemsPayload,
    },
    Detail {
        repo: String,
        number: u64,
        detail: Detail,
    },
    PrFiles {
        repo: String,
        number: u64,
        etag: Option<String>,
        files: Vec<PrFile>,
    },
    Translation {
        k: String,
        v: String,
    },
    ClearTranslations,
    RepoHomeOp {
        repo: String,
        home: RepoHome,
    },
}

pub struct Store {
    reader: Mutex<Option<Connection>>,
    writer: Option<Sender<WriteOp>>,
}

fn db_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let mut p = PathBuf::from(base);
    p.push("github-d");
    p.push("cache.db");
    Some(p)
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn open_conn(path: &PathBuf) -> Option<Connection> {
    let conn = Connection::open(path).ok()?;
    let _ = conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA busy_timeout = 3000;
         CREATE TABLE IF NOT EXISTS meta (
             k TEXT PRIMARY KEY,
             v TEXT NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS items_cache (
             repo TEXT NOT NULL,
             filter INTEGER NOT NULL,
             payload TEXT NOT NULL,
             updated_at INTEGER NOT NULL,
             PRIMARY KEY (repo, filter)
         );
         CREATE TABLE IF NOT EXISTS detail_cache (
             repo TEXT NOT NULL,
             number INTEGER NOT NULL,
             payload TEXT NOT NULL,
             updated_at INTEGER NOT NULL,
             PRIMARY KEY (repo, number)
         );
         CREATE TABLE IF NOT EXISTS pr_files_cache (
             repo TEXT NOT NULL,
             number INTEGER NOT NULL,
             etag TEXT,
             payload TEXT NOT NULL,
             updated_at INTEGER NOT NULL,
             PRIMARY KEY (repo, number)
         );
         CREATE TABLE IF NOT EXISTS translations (
             k TEXT PRIMARY KEY,
             v TEXT NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS repo_home_cache (
             repo TEXT PRIMARY KEY,
             payload TEXT NOT NULL,
             updated_at INTEGER NOT NULL
         );",
    );
    Some(conn)
}

impl Store {
    pub fn open() -> Self {
        let Some(path) = db_path() else {
            return Self {
                reader: Mutex::new(None),
                writer: None,
            };
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }

        let reader = open_conn(&path);
        if reader.is_none() {
            return Self {
                reader: Mutex::new(None),
                writer: None,
            };
        }

        let (tx, rx) = channel::<WriteOp>();
        let write_path = path;
        std::thread::spawn(move || {
            let Some(conn) = open_conn(&write_path) else {
                return;
            };
            while let Ok(op) = rx.recv() {
                let ts = now_ts();
                match op {
                    WriteOp::Repos { viewer, repos } => {
                        if let Ok(json) = serde_json::to_string(&ReposEntry {
                            login: viewer.login,
                            name: viewer.name,
                            avatar_url: viewer.avatar_url,
                            repos,
                        }) {
                            let _ = conn.execute(
                                "INSERT INTO meta (k, v, updated_at) VALUES ('repos', ?1, ?2)
                                 ON CONFLICT(k) DO UPDATE SET v = excluded.v, updated_at = excluded.updated_at",
                                params![json, ts],
                            );
                        }
                    }
                    WriteOp::Items {
                        repo,
                        filter,
                        payload,
                    } => {
                        if let Ok(json) = serde_json::to_string(&payload) {
                            let _ = conn.execute(
                                "INSERT INTO items_cache (repo, filter, payload, updated_at) VALUES (?1, ?2, ?3, ?4)
                                 ON CONFLICT(repo, filter) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
                                params![repo.to_ascii_lowercase(), filter as i64, json, ts],
                            );
                        }
                    }
                    WriteOp::Detail {
                        repo,
                        number,
                        detail,
                    } => {
                        if let Ok(json) = serde_json::to_string(&detail) {
                            let _ = conn.execute(
                                "INSERT INTO detail_cache (repo, number, payload, updated_at) VALUES (?1, ?2, ?3, ?4)
                                 ON CONFLICT(repo, number) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
                                params![repo.to_ascii_lowercase(), number as i64, json, ts],
                            );
                        }
                    }
                    WriteOp::PrFiles {
                        repo,
                        number,
                        etag,
                        files,
                    } => {
                        if let Ok(json) = serde_json::to_string(&files) {
                            let _ = conn.execute(
                                "INSERT INTO pr_files_cache (repo, number, etag, payload, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)
                                 ON CONFLICT(repo, number) DO UPDATE SET etag = excluded.etag, payload = excluded.payload, updated_at = excluded.updated_at",
                                params![repo.to_ascii_lowercase(), number as i64, etag, json, ts],
                            );
                        }
                    }
                    WriteOp::Translation { k, v } => {
                        let _ = conn.execute(
                            "INSERT INTO translations (k, v, updated_at) VALUES (?1, ?2, ?3)
                             ON CONFLICT(k) DO UPDATE SET v = excluded.v, updated_at = excluded.updated_at",
                            params![k, v, ts],
                        );
                    }
                    WriteOp::ClearTranslations => {
                        let _ = conn.execute("DELETE FROM translations", []);
                    }
                    WriteOp::RepoHomeOp { repo, home } => {
                        if let Ok(json) = serde_json::to_string(&home) {
                            let _ = conn.execute(
                                "INSERT INTO repo_home_cache (repo, payload, updated_at) VALUES (?1, ?2, ?3)
                                 ON CONFLICT(repo) DO UPDATE SET payload = excluded.payload, updated_at = excluded.updated_at",
                                params![repo.to_ascii_lowercase(), json, ts],
                            );
                        }
                    }
                }
            }
        });

        Self {
            reader: Mutex::new(reader),
            writer: Some(tx),
        }
    }

    pub fn load_repos(&self) -> Option<(Viewer, Vec<Repo>)> {
        let guard = self.reader.lock().ok()?;
        let conn = guard.as_ref()?;
        let json: String = conn
            .query_row("SELECT v FROM meta WHERE k = 'repos'", [], |r| r.get(0))
            .ok()?;
        let entry: ReposEntry = serde_json::from_str(&json).ok()?;
        if entry.repos.is_empty() {
            return None;
        }
        Some((
            Viewer {
                login: entry.login,
                name: entry.name,
                avatar_url: entry.avatar_url,
            },
            entry.repos,
        ))
    }

    pub fn load_items(&self, repo: &str, filter: u8) -> Option<ItemsPayload> {
        let guard = self.reader.lock().ok()?;
        let conn = guard.as_ref()?;
        let json: String = conn
            .query_row(
                "SELECT payload FROM items_cache WHERE repo = ?1 AND filter = ?2",
                params![repo.to_ascii_lowercase(), filter as i64],
                |r| r.get(0),
            )
            .ok()?;
        serde_json::from_str(&json).ok()
    }

    pub fn load_detail(&self, repo: &str, number: u64) -> Option<Detail> {
        let guard = self.reader.lock().ok()?;
        let conn = guard.as_ref()?;
        let json: String = conn
            .query_row(
                "SELECT payload FROM detail_cache WHERE repo = ?1 AND number = ?2",
                params![repo.to_ascii_lowercase(), number as i64],
                |r| r.get(0),
            )
            .ok()?;
        serde_json::from_str(&json).ok()
    }

    pub fn save_repos(&self, viewer: Viewer, repos: Vec<Repo>) {
        if repos.is_empty() {
            return;
        }
        if let Some(tx) = &self.writer {
            let _ = tx.send(WriteOp::Repos { viewer, repos });
        }
    }

    pub fn save_items(&self, repo: String, filter: u8, payload: ItemsPayload) {
        if repo.is_empty() {
            return;
        }
        if let Some(tx) = &self.writer {
            let _ = tx.send(WriteOp::Items {
                repo,
                filter,
                payload,
            });
        }
    }

    pub fn save_detail(&self, repo: String, number: u64, detail: Detail) {
        if repo.is_empty() {
            return;
        }
        if let Some(tx) = &self.writer {
            let _ = tx.send(WriteOp::Detail {
                repo,
                number,
                detail,
            });
        }
    }

    pub fn load_pr_files(&self, repo: &str, number: u64) -> Option<(Option<String>, Vec<PrFile>)> {
        let guard = self.reader.lock().ok()?;
        let conn = guard.as_ref()?;
        let (etag, json): (Option<String>, String) = conn
            .query_row(
                "SELECT etag, payload FROM pr_files_cache WHERE repo = ?1 AND number = ?2",
                params![repo.to_ascii_lowercase(), number as i64],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()?;
        let files: Vec<PrFile> = serde_json::from_str(&json).ok()?;
        Some((etag, files))
    }

    pub fn save_pr_files(
        &self,
        repo: String,
        number: u64,
        etag: Option<String>,
        files: Vec<PrFile>,
    ) {
        if repo.is_empty() {
            return;
        }
        if let Some(tx) = &self.writer {
            let _ = tx.send(WriteOp::PrFiles {
                repo,
                number,
                etag,
                files,
            });
        }
    }

    pub fn load_translation(&self, k: &str) -> Option<String> {
        let guard = self.reader.lock().ok()?;
        let conn = guard.as_ref()?;
        conn.query_row("SELECT v FROM translations WHERE k = ?1", params![k], |r| {
            r.get(0)
        })
        .ok()
    }

    pub fn save_translation(&self, k: String, v: String) {
        if let Some(tx) = &self.writer {
            let _ = tx.send(WriteOp::Translation { k, v });
        }
    }

    pub fn clear_translations(&self) {
        if let Ok(guard) = self.reader.lock() {
            if let Some(conn) = guard.as_ref() {
                let _ = conn.execute("DELETE FROM translations", []);
            }
        }
        if let Some(tx) = &self.writer {
            let _ = tx.send(WriteOp::ClearTranslations);
        }
    }

    pub fn load_repo_home(&self, repo: &str) -> Option<RepoHome> {
        let guard = self.reader.lock().ok()?;
        let conn = guard.as_ref()?;
        let json: String = conn
            .query_row(
                "SELECT payload FROM repo_home_cache WHERE repo = ?1",
                params![repo.to_ascii_lowercase()],
                |r| r.get(0),
            )
            .ok()?;
        serde_json::from_str(&json).ok()
    }

    pub fn save_repo_home(&self, repo: String, home: RepoHome) {
        if repo.is_empty() {
            return;
        }
        if let Some(tx) = &self.writer {
            let _ = tx.send(WriteOp::RepoHomeOp { repo, home });
        }
    }

    pub fn db_size_bytes() -> u64 {
        db_path()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0)
    }
}
