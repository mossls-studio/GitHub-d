//! Release 附件平台自动分类 + 纯 Rust 多线程 HTTP Range 下载器（可选转发外部 aria2 RPC）。

use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Platform {
    Windows,
    MacOS,
    Linux,
    Android,
    Ios,
    Other,
}

impl Platform {
    pub const ALL_ORDERED: [Platform; 6] = [
        Platform::Windows,
        Platform::MacOS,
        Platform::Linux,
        Platform::Android,
        Platform::Ios,
        Platform::Other,
    ];

    pub fn current() -> Self {
        #[cfg(windows)]
        {
            Platform::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Platform::MacOS
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            Platform::Linux
        }
        #[cfg(not(any(windows, unix)))]
        {
            Platform::Other
        }
    }

    pub fn label_l(self, lang: crate::i18n::UiLang) -> &'static str {
        match self {
            Platform::Windows => "Windows",
            Platform::MacOS => if lang == crate::i18n::UiLang::Zh { "macOS (苹果电脑)" } else { "macOS" },
            Platform::Linux => "Linux",
            Platform::Android => if lang == crate::i18n::UiLang::Zh { "Android (安卓)" } else { "Android" },
            Platform::Ios => if lang == crate::i18n::UiLang::Zh { "iOS (苹果手机/平板)" } else { "iOS" },
            Platform::Other => crate::i18n::tr(lang, "其他 / 源码与校验文件"),
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Platform::Windows => "Windows",
            Platform::MacOS => "macOS",
            Platform::Linux => "Linux",
            Platform::Android => "Android",
            Platform::Ios => "iOS",
            Platform::Other => "其他",
        }
    }
}

pub fn classify_asset(filename: &str) -> Platform {
    let low = filename.to_ascii_lowercase();

    // 1. 校验与签名文件优先归为 Other
    if low.ends_with(".sha256")
        || low.ends_with(".sha512")
        || low.ends_with(".sha1")
        || low.ends_with(".md5")
        || low.ends_with(".sig")
        || low.ends_with(".asc")
        || low.ends_with(".minisig")
        || low.ends_with(".blockmap")
        || low.contains("checksums")
        || low.contains("sha256sums")
    {
        return Platform::Other;
    }

    // 2. Android
    if low.ends_with(".apk") || low.ends_with(".aab") || low.contains("android") {
        return Platform::Android;
    }

    // 3. iOS
    if low.ends_with(".ipa")
        || low.contains("ios")
        || low.contains("iphone")
        || low.contains("ipad")
    {
        return Platform::Ios;
    }

    // 4. Windows
    if low.ends_with(".exe")
        || low.ends_with(".msi")
        || low.ends_with(".msix")
        || low.ends_with(".appx")
        || low.contains("windows")
        || low.contains("win64")
        || low.contains("win32")
        || low.contains("win-x64")
        || low.contains("win-arm64")
        || low.contains("-win")
        || low.contains("_win")
        || low.contains("win_")
        || low.contains("msvc")
        || low.contains("mingw")
        || low.contains("pc-windows")
    {
        return Platform::Windows;
    }

    // 5. macOS
    if low.ends_with(".dmg")
        || low.ends_with(".pkg")
        || low.contains("macos")
        || low.contains("darwin")
        || low.contains("osx")
        || low.contains("apple-darwin")
        || low.contains("-mac")
        || low.contains("_mac")
        || low.contains("mac-")
    {
        return Platform::MacOS;
    }

    // 6. Linux
    if low.ends_with(".appimage")
        || low.ends_with(".deb")
        || low.ends_with(".rpm")
        || low.ends_with(".flatpak")
        || low.ends_with(".snap")
        || low.contains(".pkg.tar")
        || low.contains("linux")
        || low.contains("ubuntu")
        || low.contains("debian")
        || low.contains("fedora")
        || low.contains("unknown-linux")
        || low.contains("-gnu")
        || low.contains("-musl")
    {
        return Platform::Linux;
    }

    Platform::Other
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DownloadPreset {
    pub label: String,
    pub path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadConfig {
    pub default_dir: String,
    pub presets: Vec<DownloadPreset>,
    pub threads: u8,
    pub aria2_enabled: bool,
    pub aria2_rpc_url: String,
    pub aria2_secret: String,
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            default_dir: default_download_dir(),
            presets: Vec::new(),
            threads: 8,
            aria2_enabled: false,
            aria2_rpc_url: "http://127.0.0.1:6800/jsonrpc".to_string(),
            aria2_secret: String::new(),
        }
    }
}

/// 默认下载目录：Windows 下为程序根目录 `download`，macOS/Linux 下为 `~/Downloads/github-d`
pub fn default_download_dir() -> String {
    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let mut p = PathBuf::from(home);
            p.push("Downloads");
            p.push("github-d");
            return p.to_string_lossy().to_string();
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let pname = parent
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let base = if pname == "release" || pname == "debug" {
                parent
                    .parent()
                    .and_then(|p| p.parent())
                    .unwrap_or(parent)
            } else {
                parent
            };
            return base.join("download").to_string_lossy().to_string();
        }
    }
    PathBuf::from("download").to_string_lossy().to_string()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DownloadStatus {
    Starting,
    Running,
    Done(String),
    Cancelled,
    Error(String),
}

pub struct DownloadTask {
    pub id: u64,
    pub name: String,
    pub dest_path: PathBuf,
    pub started_at: Instant,
    pub downloaded: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
    pub threads_used: Arc<AtomicU8>,
    pub cancelled: Arc<AtomicBool>,
    pub status: Arc<Mutex<DownloadStatus>>,
}

impl DownloadTask {
    pub fn snapshot(&self) -> (u64, u64, u8, DownloadStatus, f32) {
        let dl = self.downloaded.load(Ordering::Relaxed);
        let tot = self.total.load(Ordering::Relaxed);
        let thr = self.threads_used.load(Ordering::Relaxed);
        let st = self
            .status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(DownloadStatus::Running);
        let elapsed = self.started_at.elapsed().as_secs_f32().max(0.1);
        let speed_mb = (dl as f32 / (1024.0 * 1024.0)) / elapsed;
        (dl, tot, thr, st, speed_mb)
    }
}

pub struct DownloadManager {
    next_id: u64,
    pub tasks: Vec<DownloadTask>,
}

impl DownloadManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tasks: Vec::new(),
        }
    }

    pub fn has_active(&self) -> bool {
        self.tasks.iter().any(|t| {
            t.status
                .lock()
                .map(|s| matches!(*s, DownloadStatus::Starting | DownloadStatus::Running))
                .unwrap_or(false)
        })
    }

    pub fn clear_finished(&mut self) {
        self.tasks.retain(|t| {
            t.status
                .lock()
                .map(|s| matches!(*s, DownloadStatus::Starting | DownloadStatus::Running))
                .unwrap_or(false)
        });
    }

    pub fn start(
        &mut self,
        ctx: &egui::Context,
        url: String,
        filename: String,
        dir: &str,
        expected_size: u64,
        cfg: &DownloadConfig,
    ) {
        let target_dir = if dir.trim().is_empty() {
            PathBuf::from(default_download_dir())
        } else {
            PathBuf::from(dir.trim())
        };
        let _ = fs::create_dir_all(&target_dir);
        let dest_path = target_dir.join(&filename);

        let id = self.next_id;
        self.next_id += 1;
        let downloaded = Arc::new(AtomicU64::new(0));
        let total = Arc::new(AtomicU64::new(expected_size));
        let threads_used = Arc::new(AtomicU8::new(1));
        let cancelled = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(DownloadStatus::Starting));

        self.tasks.insert(
            0,
            DownloadTask {
                id,
                name: filename.clone(),
                dest_path: dest_path.clone(),
                started_at: Instant::now(),
                downloaded: downloaded.clone(),
                total: total.clone(),
                threads_used: threads_used.clone(),
                cancelled: cancelled.clone(),
                status: status.clone(),
            },
        );

        let ctx = ctx.clone();
        let cfg = cfg.clone();

        std::thread::spawn(move || {
            let set_status = |st: DownloadStatus| {
                if let Ok(mut g) = status.lock() {
                    *g = st;
                }
                ctx.request_repaint();
            };

            if cfg.aria2_enabled && !cfg.aria2_rpc_url.trim().is_empty() {
                match send_to_aria2(&cfg, &url, &target_dir, &filename) {
                    Ok(()) => set_status(DownloadStatus::Done("已推送到本机 aria2".to_string())),
                    Err(e) => set_status(DownloadStatus::Error(e)),
                }
                return;
            }

            let res = run_multithread_download(
                &url,
                &dest_path,
                expected_size,
                cfg.threads.clamp(1, 16),
                &downloaded,
                &total,
                &threads_used,
                &cancelled,
                &status,
                &ctx,
            );
            match res {
                Ok(()) => set_status(DownloadStatus::Done("下载完成".to_string())),
                Err(e) => {
                    if cancelled.load(Ordering::Relaxed) {
                        set_status(DownloadStatus::Cancelled);
                    } else {
                        set_status(DownloadStatus::Error(e));
                    }
                }
            }
        });
    }
}

fn send_to_aria2(
    cfg: &DownloadConfig,
    url: &str,
    dir: &Path,
    filename: &str,
) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(10))
        .build();
    let opts = json!({
        "dir": dir.to_string_lossy().to_string(),
        "out": filename,
    });
    let params = if cfg.aria2_secret.trim().is_empty() {
        json!([[url], opts])
    } else {
        json!([format!("token:{}", cfg.aria2_secret.trim()), [url], opts])
    };
    let body = json!({
        "jsonrpc": "2.0",
        "id": "github-d",
        "method": "aria2.addUri",
        "params": params,
    });
    agent
        .post(cfg.aria2_rpc_url.trim())
        .set("Content-Type", "application/json")
        .send_json(body)
        .map_err(|e| format!("推送 aria2 失败：{e}"))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_multithread_download(
    url: &str,
    dest_path: &Path,
    expected_size: u64,
    threads: u8,
    downloaded: &Arc<AtomicU64>,
    total: &Arc<AtomicU64>,
    threads_used: &Arc<AtomicU8>,
    cancelled: &Arc<AtomicBool>,
    status: &Arc<Mutex<DownloadStatus>>,
    ctx: &egui::Context,
) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .build();

    // 探测真实 CDN 地址、总字节数与 Range 支持
    let probe = agent
        .get(url)
        .set("User-Agent", "github-d/1.7")
        .set("Range", "bytes=0-0")
        .call()
        .map_err(|e| format!("连接下载服务器失败：{e}"))?;

    let probe_status = probe.status();
    let final_url = probe.get_url().to_string();
    let supports_range = probe_status == 206;
    let total_len = if let Some(cr) = probe.header("content-range") {
        cr.rsplit('/')
            .next()
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(expected_size)
    } else {
        probe
            .header("content-length")
            .and_then(|s| s.trim().parse::<u64>().ok())
            .unwrap_or(expected_size)
    };
    drop(probe);

    if total_len > 0 {
        total.store(total_len, Ordering::Relaxed);
    }
    if let Ok(mut g) = status.lock() {
        *g = DownloadStatus::Running;
    }
    ctx.request_repaint();

    let part_path = dest_path.with_extension(format!(
        "{}.part",
        dest_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("dl")
    ));

    if supports_range && total_len >= 1_048_576 && threads > 1 {
        let n = (threads as u64).min((total_len / 262_144).max(1));
        threads_used.store(n as u8, Ordering::Relaxed);

        // 预分配临时文件大小
        {
            let f = File::create(&part_path).map_err(|e| format!("创建临时文件失败：{e}"))?;
            f.set_len(total_len)
                .map_err(|e| format!("预分配文件空间失败：{e}"))?;
        }

        let chunk_sz = total_len.div_ceil(n);
        let err_slot: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let mut handles = Vec::with_capacity(n as usize);

        for i in 0..n {
            let start = i * chunk_sz;
            if start >= total_len {
                break;
            }
            let end = ((i + 1) * chunk_sz - 1).min(total_len - 1);
            let u = final_url.clone();
            let pp = part_path.clone();
            let dl = downloaded.clone();
            let cancel = cancelled.clone();
            let err_s = err_slot.clone();
            let ctx_c = ctx.clone();

            handles.push(std::thread::spawn(move || {
                let res = download_range(&u, &pp, start, end, &dl, &cancel, &ctx_c);
                if let Err(e) = res {
                    if let Ok(mut g) = err_s.lock() {
                        if g.is_none() {
                            *g = Some(e);
                        }
                    }
                    cancel.store(true, Ordering::Relaxed);
                }
            }));
        }

        for h in handles {
            let _ = h.join();
        }

        if cancelled.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&part_path);
            if let Ok(mut g) = err_slot.lock() {
                if let Some(e) = g.take() {
                    return Err(e);
                }
            }
            return Err("已取消".to_string());
        }
    } else {
        threads_used.store(1, Ordering::Relaxed);
        let resp = agent
            .get(&final_url)
            .set("User-Agent", "github-d/1.7")
            .call()
            .map_err(|e| format!("下载失败：{e}"))?;
        if total_len == 0 {
            if let Some(cl) = resp
                .header("content-length")
                .and_then(|s| s.trim().parse::<u64>().ok())
            {
                total.store(cl, Ordering::Relaxed);
            }
        }
        let mut file = File::create(&part_path).map_err(|e| format!("创建文件失败：{e}"))?;
        let mut reader = resp.into_reader();
        let mut buf = [0u8; 64 * 1024];
        loop {
            if cancelled.load(Ordering::Relaxed) {
                drop(file);
                let _ = fs::remove_file(&part_path);
                return Err("已取消".to_string());
            }
            let n = reader.read(&mut buf).map_err(|e| format!("读取数据失败：{e}"))?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| format!("写入文件失败：{e}"))?;
            downloaded.fetch_add(n as u64, Ordering::Relaxed);
            ctx.request_repaint();
        }
    }

    if dest_path.exists() {
        let _ = fs::remove_file(dest_path);
    }
    fs::rename(&part_path, dest_path).map_err(|e| format!("重命名目标文件失败：{e}"))?;
    Ok(())
}

fn download_range(
    url: &str,
    part_path: &Path,
    start: u64,
    end: u64,
    downloaded: &Arc<AtomicU64>,
    cancelled: &Arc<AtomicBool>,
    ctx: &egui::Context,
) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", "github-d/1.7")
        .set("Range", &format!("bytes={start}-{end}"))
        .call()
        .map_err(|e| format!("分片请求失败：{e}"))?;

    let mut file = OpenOptions::new()
        .write(true)
        .open(part_path)
        .map_err(|e| format!("打开临时文件失败：{e}"))?;
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("定位文件偏移失败：{e}"))?;

    let mut reader = resp.into_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut remaining = (end - start + 1) as usize;
    while remaining > 0 {
        if cancelled.load(Ordering::Relaxed) {
            return Err("已取消".to_string());
        }
        let want = buf.len().min(remaining);
        let n = reader
            .read(&mut buf[..want])
            .map_err(|e| format!("读取分片失败：{e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入分片失败：{e}"))?;
        remaining -= n;
        downloaded.fetch_add(n as u64, Ordering::Relaxed);
        ctx.request_repaint();
    }
    Ok(())
}

pub fn open_folder_select(path: &Path) {
    #[cfg(windows)]
    {
        if path.exists() && path.is_file() {
            let arg = format!("/select,{}", path.to_string_lossy());
            let _ = Command::new("explorer.exe").arg(arg).spawn();
        } else {
            let dir = if path.is_dir() {
                path
            } else {
                path.parent().unwrap_or(path)
            };
            let _ = fs::create_dir_all(dir);
            let _ = Command::new("explorer.exe").arg(dir).spawn();
        }
    }
    #[cfg(target_os = "macos")]
    {
        if path.exists() && path.is_file() {
            let _ = Command::new("open").arg("-R").arg(path).spawn();
        } else {
            let dir = if path.is_dir() {
                path
            } else {
                path.parent().unwrap_or(path)
            };
            let _ = fs::create_dir_all(dir);
            let _ = Command::new("open").arg(dir).spawn();
        }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = fs::create_dir_all(dir);
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

pub fn pick_folder_dialog(initial: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let escaped = initial.replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = '选择下载目录'; \
             if ('{escaped}' -ne '' -and (Test-Path '{escaped}')) {{ $d.SelectedPath = '{escaped}' }}; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", &ps])
            .output()
            .ok()?;
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if path.is_empty() { None } else { Some(path) }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = initial;
        let out = Command::new("osascript")
            .args(["-e", "POSIX path of (choose folder with prompt \"Select download folder\")"])
            .output()
            .ok()?;
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if path.is_empty() { None } else { Some(path) }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(out) = Command::new("zenity")
            .args(["--file-selection", "--directory", "--title=Select download folder"])
            .output()
        {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !p.is_empty() {
                    return Some(p);
                }
            }
        }
        if let Ok(out) = Command::new("kdialog")
            .args(["--getexistingdirectory", initial])
            .output()
        {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !p.is_empty() {
                    return Some(p);
                }
            }
        }
        None
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = initial;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_release_assets_by_platform() {
        assert_eq!(classify_asset("EffectCraft-0.26.0-win64-setup.exe"), Platform::Windows);
        assert_eq!(classify_asset("app-x86_64-pc-windows-msvc.zip"), Platform::Windows);
        assert_eq!(classify_asset("EffectCraft-0.26.0-universal.dmg"), Platform::MacOS);
        assert_eq!(classify_asset("app-aarch64-apple-darwin.tar.gz"), Platform::MacOS);
        assert_eq!(classify_asset("EffectCraft-0.26.0-x86_64.AppImage"), Platform::Linux);
        assert_eq!(classify_asset("app_amd64.deb"), Platform::Linux);
        assert_eq!(classify_asset("BiliDesk-arm64.apk"), Platform::Android);
        assert_eq!(classify_asset("Client-ios.ipa"), Platform::Ios);
        assert_eq!(classify_asset("SHA256SUMS.txt"), Platform::Other);
        assert_eq!(classify_asset("EffectCraft.exe.sha256"), Platform::Other);
    }
}
