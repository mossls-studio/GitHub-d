//! 安装与卸载核心引擎：内嵌 gzip 负载解压、快捷方式、系统卸载项注册与清理。

use eframe::egui;
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;

fn hidden_cmd(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub const APP_VERSION: &str = env!("GITHUB_D_VERSION");
pub fn has_payload() -> bool {
    option_env!("GITHUB_D_HAS_PAYLOAD") == Some("1")
}
pub const PAYLOAD_GZ: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.bin.gz"));
pub const LICENSE_TXT: &str = include_str!("../../LICENSE");
pub const ICON_ICO: &[u8] = include_bytes!("../../assets/github.ico");
pub const ICON_PNG: &[u8] = include_bytes!("../../assets/github-icon-64.png");
pub const MARK_PNG: &[u8] = include_bytes!("../../assets/github-mark.png");

#[derive(Clone, Debug)]
pub struct InstallOptions {
    pub install_dir: String,
    pub create_desktop_shortcut: bool,
    pub create_start_menu: bool,
    pub register_uninstaller: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            install_dir: default_install_dir(),
            create_desktop_shortcut: true,
            create_start_menu: true,
            register_uninstaller: true,
        }
    }
}

#[derive(Clone, Debug)]
pub enum InstallEvent {
    Progress { pct: f32, log: String },
    Done,
    Error(String),
}

pub fn default_install_dir() -> String {
    #[cfg(windows)]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let mut p = PathBuf::from(local);
            p.push("Programs");
            p.push("GitHub-d");
            return p.to_string_lossy().to_string();
        }
        r"C:\Program Files\GitHub-d".to_string()
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Applications")
                .join("GitHub-d.app")
                .to_string_lossy()
                .to_string();
        }
        "/Applications/GitHub-d.app".to_string()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("bin")
                .to_string_lossy()
                .to_string();
        }
        "/usr/local/bin".to_string()
    }
}

pub fn existing_installed_exe(dir: &str) -> bool {
    let p = Path::new(dir);
    #[cfg(windows)]
    {
        p.join("github-d.exe").exists()
    }
    #[cfg(target_os = "macos")]
    {
        p.join("Contents/MacOS/github-d").exists() || p.join("github-d").exists()
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        p.join("github-d").exists()
    }
}

pub fn pick_folder(initial: &str) -> Option<String> {
    #[cfg(windows)]
    {
        let escaped = initial.replace('\'', "''");
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = 'Select installation folder'; \
             if ('{escaped}' -ne '' -and (Test-Path '{escaped}')) {{ $d.SelectedPath = '{escaped}' }}; \
             if ($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {{ Write-Output $d.SelectedPath }}"
        );
        let out = hidden_cmd("powershell")
            .args(["-NoProfile", "-STA", "-WindowStyle", "Hidden", "-Command", &ps])
            .output()
            .ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if p.is_empty() { None } else { Some(p) }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = initial;
        let out = Command::new("osascript")
            .args(["-e", "POSIX path of (choose folder with prompt \"Select installation folder\")"])
            .output()
            .ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if p.is_empty() { None } else { Some(p) }
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(out) = Command::new("zenity")
            .args(["--file-selection", "--directory", "--title=Select installation folder"])
            .output()
        {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !p.is_empty() {
                    return Some(p);
                }
            }
        }
        let _ = initial;
        None
    }
}

pub fn verify_payload() -> Result<usize, String> {
    if !has_payload() || PAYLOAD_GZ.is_empty() {
        return Err("未嵌入主程序二进制（请先运行 cargo build --release）".to_string());
    }
    let mut dec = GzDecoder::new(PAYLOAD_GZ);
    let mut total = 0usize;
    let mut first_two = [0u8; 2];
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = dec
            .read(&mut buf)
            .map_err(|e| format!("gzip 解压校验失败：{e}"))?;
        if n == 0 {
            break;
        }
        if total == 0 && n >= 2 {
            first_two = [buf[0], buf[1]];
        }
        total += n;
    }
    if total < 1024 {
        return Err(format!("内嵌程序体积异常（{total} B）"));
    }
    #[cfg(windows)]
    if &first_two != b"MZ" {
        return Err("内嵌 Windows 可执行文件魔数校验失败".to_string());
    }
    let _ = first_two;
    Ok(total)
}

pub fn spawn_install(opts: InstallOptions, tx: Sender<InstallEvent>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let send = |pct: f32, msg: &str| {
            let _ = tx.send(InstallEvent::Progress {
                pct,
                log: msg.to_string(),
            });
            ctx.request_repaint();
        };

        if let Err(e) = do_install(&opts, &send) {
            let _ = tx.send(InstallEvent::Error(e));
        } else {
            let _ = tx.send(InstallEvent::Done);
        }
        ctx.request_repaint();
    });
}

fn do_install(opts: &InstallOptions, send: &dyn Fn(f32, &str)) -> Result<(), String> {
    if !has_payload() {
        return Err("安装器未包含主程序载荷，请先编译主程序 release 版本".to_string());
    }
    let dir = PathBuf::from(opts.install_dir.trim());
    if opts.install_dir.trim().is_empty() {
        return Err("安装目录不能为空".to_string());
    }

    send(0.08, "[1/5] Stopping running GitHub-d instances if any...");
    #[cfg(windows)]
    {
        let _ = hidden_cmd("taskkill")
            .args(["/F", "/IM", "github-d.exe"])
            .output();
    }

    send(0.18, &format!("[2/5] Preparing directory: {}", dir.display()));
    #[cfg(target_os = "macos")]
    let bin_dir = {
        let mac_dir = dir.join("Contents").join("MacOS");
        let res_dir = dir.join("Contents").join("Resources");
        fs::create_dir_all(&mac_dir).map_err(|e| format!("创建目录失败：{e}"))?;
        fs::create_dir_all(&res_dir).map_err(|e| format!("创建资源目录失败：{e}"))?;
        let plist = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\"><dict>\n\
             <key>CFBundleName</key><string>GitHub-d</string>\n\
             <key>CFBundleIdentifier</key><string>io.github.koggva.github-d</string>\n\
             <key>CFBundleVersion</key><string>{APP_VERSION}</string>\n\
             <key>CFBundleExecutable</key><string>github-d</string>\n\
             <key>CFBundlePackageType</key><string>APPL</string>\n\
             <key>NSHighResolutionCapable</key><true/>\n\
             </dict></plist>"
        );
        let _ = fs::write(dir.join("Contents/Info.plist"), plist);
        mac_dir
    };
    #[cfg(not(target_os = "macos"))]
    let bin_dir = {
        fs::create_dir_all(&dir).map_err(|e| format!("创建安装目录失败：{e}"))?;
        dir.clone()
    };

    let bin_name = if cfg!(windows) {
        "github-d.exe"
    } else {
        "github-d"
    };
    let target_exe = bin_dir.join(bin_name);
    send(0.32, &format!("[3/5] Extracting payload -> {}", target_exe.display()));

    let mut dec = GzDecoder::new(PAYLOAD_GZ);
    let mut out_file =
        File::create(&target_exe).map_err(|e| format!("写入程序文件失败：{e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut written = 0usize;
    loop {
        let n = dec
            .read(&mut buf)
            .map_err(|e| format!("解压主程序失败：{e}"))?;
        if n == 0 {
            break;
        }
        out_file
            .write_all(&buf[..n])
            .map_err(|e| format!("写入主程序失败：{e}"))?;
        written += n;
        let frac = (0.32 + (written as f32 / (18.0 * 1024.0 * 1024.0)).min(0.42)).min(0.74);
        send(frac, "");
    }
    out_file
        .flush()
        .map_err(|e| format!("刷新磁盘缓存失败：{e}"))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&target_exe, fs::Permissions::from_mode(0o755));
    }

    send(0.78, "[4/5] Writing license & icon assets...");
    let _ = fs::write(dir.join("LICENSE"), LICENSE_TXT);
    let _ = fs::write(dir.join("github.ico"), ICON_ICO);
    let _ = fs::write(dir.join("github-icon-64.png"), ICON_PNG);

    send(0.88, "[5/5] Configuring shortcuts & uninstaller...");
    #[cfg(windows)]
    {
        let exe_str = target_exe.to_string_lossy().to_string();
        let dir_str = dir.to_string_lossy().to_string();
        let ico_str = dir.join("github.ico").to_string_lossy().to_string();

        if opts.register_uninstaller {
            if let Ok(cur_exe) = std::env::current_exe() {
                let uninst = dir.join("uninstall.exe");
                if cur_exe != uninst {
                    let _ = fs::copy(&cur_exe, &uninst);
                }
                let uninst_cmd = format!("\"{}\" --uninstall --dir \"{}\"", uninst.display(), dir_str);
                let key = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\GitHub-d";
                for (name, typ, val) in [
                    ("DisplayName", "REG_SZ", "GitHub-d"),
                    ("DisplayVersion", "REG_SZ", APP_VERSION),
                    ("Publisher", "REG_SZ", "GitHub-d Contributors"),
                    ("DisplayIcon", "REG_SZ", ico_str.as_str()),
                    ("InstallLocation", "REG_SZ", dir_str.as_str()),
                    ("UninstallString", "REG_SZ", uninst_cmd.as_str()),
                    ("NoModify", "REG_DWORD", "1"),
                    ("NoRepair", "REG_DWORD", "1"),
                ] {
                    let _ = hidden_cmd("reg")
                        .args(["add", key, "/v", name, "/t", typ, "/d", val, "/f"])
                        .output();
                }
            }
        }

        if opts.create_desktop_shortcut {
            create_win_shortcut(
                "$env:USERPROFILE\\Desktop\\GitHub-d.lnk",
                &exe_str,
                &dir_str,
                &ico_str,
            );
        }
        if opts.create_start_menu {
            create_win_shortcut(
                "$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs\\GitHub-d.lnk",
                &exe_str,
                &dir_str,
                &ico_str,
            );
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    if opts.create_start_menu {
        if let Some(home) = std::env::var_os("HOME") {
            let apps = PathBuf::from(&home).join(".local/share/applications");
            let _ = fs::create_dir_all(&apps);
            let icon_p = PathBuf::from(&home).join(".local/share/icons/github-d.png");
            if let Some(p) = icon_p.parent() {
                let _ = fs::create_dir_all(p);
            }
            let _ = fs::write(&icon_p, ICON_PNG);
            let desktop = format!(
                "[Desktop Entry]\nName=GitHub-d\nExec={}\nIcon={}\nTerminal=false\nType=Application\nCategories=Development;\n",
                target_exe.display(),
                icon_p.display()
            );
            let _ = fs::write(apps.join("github-d.desktop"), desktop);
        }
    }

    send(1.0, &format!("Done! Installed GitHub-d v{APP_VERSION} ({written} bytes)."));
    Ok(())
}

#[cfg(windows)]
fn create_win_shortcut(lnk_ps_expr: &str, target: &str, workdir: &str, icon: &str) {
    let t = target.replace('\'', "''");
    let w = workdir.replace('\'', "''");
    let i = icon.replace('\'', "''");
    let ps = format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut(\"{lnk_ps_expr}\"); \
         $s.TargetPath = '{t}'; \
         $s.WorkingDirectory = '{w}'; \
         $s.IconLocation = '{i}'; \
         $s.Save()"
    );
    let _ = hidden_cmd("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .output();
}

pub fn spawn_uninstall(dir: PathBuf, tx: Sender<InstallEvent>, ctx: egui::Context) {
    std::thread::spawn(move || {
        let send = |pct: f32, msg: &str| {
            let _ = tx.send(InstallEvent::Progress {
                pct,
                log: msg.to_string(),
            });
            ctx.request_repaint();
        };
        send(0.2, "[1/3] Stopping GitHub-d...");
        #[cfg(windows)]
        {
            let _ = hidden_cmd("taskkill")
                .args(["/F", "/IM", "github-d.exe"])
                .output();
        }
        send(0.55, "[2/3] Removing shortcuts & registry entries...");
        #[cfg(windows)]
        {
            let _ = hidden_cmd("reg")
                .args([
                    "delete",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\GitHub-d",
                    "/f",
                ])
                .output();
            let _ = hidden_cmd("powershell")
                .args([
                    "-NoProfile",
                    "-WindowStyle",
                    "Hidden",
                    "-Command",
                    "Remove-Item \"$env:USERPROFILE\\Desktop\\GitHub-d.lnk\",\"$env:APPDATA\\Microsoft\\Windows\\Start Menu\\Programs\\GitHub-d.lnk\" -ErrorAction SilentlyContinue",
                ])
                .output();
        }
        send(0.85, "[3/3] Removing program files...");
        for name in ["github-d.exe", "github-d", "LICENSE", "github.ico", "github-icon-64.png"] {
            let _ = fs::remove_file(dir.join(name));
        }
        #[cfg(windows)]
        {
            let d = dir.to_string_lossy().to_string();
            let _ = hidden_cmd("cmd")
                .args([
                    "/C",
                    &format!("ping 127.0.0.1 -n 2 >nul & rmdir /S /Q \"{d}\""),
                ])
                .spawn();
        }
        send(1.0, "Uninstall finished.");
        let _ = tx.send(InstallEvent::Done);
        ctx.request_repaint();
    });
}

pub fn open_dir(dir: &str) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer.exe").arg(dir).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(dir).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}

pub fn launch_installed(dir: &str) {
    let p = Path::new(dir);
    #[cfg(windows)]
    {
        let exe = p.join("github-d.exe");
        let _ = Command::new(exe).current_dir(p).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(p).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new(p.join("github-d")).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_dir_is_non_empty() {
        assert!(!default_install_dir().trim().is_empty());
    }
}
