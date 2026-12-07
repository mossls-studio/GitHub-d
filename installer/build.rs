use flate2::write::GzEncoder;
use flate2::Compression;
use std::env;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=GITHUB_D_PAYLOAD");
    println!("cargo:rerun-if-changed=../Cargo.toml");
    println!("cargo:rerun-if-changed=../assets/github.ico");

    // 读取主程序版本号
    let version = fs::read_to_string("../Cargo.toml")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.trim_start().starts_with("version ="))
                .and_then(|l| l.split('"').nth(1).map(|v| v.to_string()))
        })
        .unwrap_or_else(|| "2.0.0".to_string());
    println!("cargo:rustc-env=GITHUB_D_VERSION={version}");

    let bin_name = if cfg!(windows) {
        "github-d.exe"
    } else {
        "github-d"
    };
    let payload_path = env::var_os("GITHUB_D_PAYLOAD")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../target/release").join(bin_name));

    println!("cargo:rerun-if-changed={}", payload_path.display());

    let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR not set"));
    let out_gz = out_dir.join("payload.bin.gz");

    if payload_path.exists() {
        let mut src = File::open(&payload_path).expect("failed to open payload binary");
        let dst = File::create(&out_gz).expect("failed to create payload.bin.gz");
        let mut enc = GzEncoder::new(dst, Compression::fast());
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = src.read(&mut buf).expect("failed to read payload");
            if n == 0 {
                break;
            }
            enc.write_all(&buf[..n]).expect("failed to compress payload");
        }
        enc.finish().expect("failed to finish gzip stream");
        println!("cargo:rustc-env=GITHUB_D_HAS_PAYLOAD=1");
    } else {
        println!(
            "cargo:warning=Payload binary not found at {}; build main crate in --release first.",
            payload_path.display()
        );
        let dst = File::create(&out_gz).expect("failed to create empty payload.bin.gz");
        let enc = GzEncoder::new(dst, Compression::fast());
        let _ = enc.finish();
        let _ = io::stdout().flush();
        println!("cargo:rustc-env=GITHUB_D_HAS_PAYLOAD=0");
    }

    #[cfg(windows)]
    {
        if std::path::Path::new("../assets/github.ico").exists() {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("../assets/github.ico");
            if let Err(e) = res.compile() {
                println!("cargo:warning=failed to embed installer icon: {e}");
            }
        }
    }
}
