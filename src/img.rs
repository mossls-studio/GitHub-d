//! 异步图片与 SVG 加载缓存（支持 PNG / JPEG / GIF / WebP / SVG）。
//!
//! 磁盘缓存在 `%LOCALAPPDATA%\github-d\img-cache\`，GPU 纹理按 URL 缓存。

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub enum ImgState {
    Loading,
    Ready { tex: TextureHandle, size: [f32; 2] },
    Failed,
}

#[derive(Clone)]
pub enum ImgRef {
    Loading,
    Ready { tex: TextureHandle, size: [f32; 2] },
    Failed,
}

pub struct ImageStore {
    cache: HashMap<String, ImgState>,
    in_flight: HashSet<String>,
    tx: Sender<(String, Result<ColorImage, String>)>,
    rx: Receiver<(String, Result<ColorImage, String>)>,
    cache_dir: Option<PathBuf>,
}

impl ImageStore {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        let cache_dir = std::env::var_os("LOCALAPPDATA").map(|base| {
            let mut p = PathBuf::from(base);
            p.push("github-d");
            p.push("img-cache");
            let _ = std::fs::create_dir_all(&p);
            p
        });
        Self {
            cache: HashMap::new(),
            in_flight: HashSet::new(),
            tx,
            rx,
            cache_dir,
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        let mut updated = false;
        while let Ok((url, res)) = self.rx.try_recv() {
            self.in_flight.remove(&url);
            match res {
                Ok(img) => {
                    let s = img.resolution();
                    let size = [s[0] as f32, s[1] as f32];
                    let tex = ctx.load_texture(
                        format!("img_{}", fnv1a(&url)),
                        img,
                        TextureOptions::LINEAR,
                    );
                    self.cache.insert(url, ImgState::Ready { tex, size });
                }
                Err(_) => {
                    self.cache.insert(url, ImgState::Failed);
                }
            }
            updated = true;
        }
        if updated {
            ctx.request_repaint();
        }
    }

    pub fn get_or_load(&mut self, ctx: &egui::Context, url: &str) -> ImgRef {
        if url.trim().is_empty() {
            return ImgRef::Failed;
        }
        if let Some(st) = self.cache.get(url) {
            return match st {
                ImgState::Loading => ImgRef::Loading,
                ImgState::Ready { tex, size } => ImgRef::Ready {
                    tex: tex.clone(),
                    size: *size,
                },
                ImgState::Failed => ImgRef::Failed,
            };
        }

        if !self.in_flight.contains(url) && self.in_flight.len() < 16 {
            self.in_flight.insert(url.to_string());
            self.cache.insert(url.to_string(), ImgState::Loading);

            let url_s = url.to_string();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let disk_path = self
                .cache_dir
                .as_ref()
                .map(|d| d.join(format!("{:016x}.bin", fnv1a(&url_s))));

            std::thread::spawn(move || {
                let res = load_or_fetch(&url_s, disk_path.as_ref());
                let _ = tx.send((url_s, res));
                ctx.request_repaint();
            });
        }

        ImgRef::Loading
    }
}

fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn load_or_fetch(url: &str, disk_path: Option<&PathBuf>) -> Result<ColorImage, String> {
    if let Some(p) = disk_path {
        if let Ok(bytes) = std::fs::read(p) {
            if !bytes.is_empty() {
                if let Ok(img) = decode_image(url, &bytes) {
                    return Ok(img);
                }
            }
        }
    }

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(10))
        .build();
    let resp = agent
        .get(url)
        .set("User-Agent", "github-d/1.4")
        .set("Accept", "image/avif,image/webp,image/png,image/svg+xml,image/*;q=0.8")
        .call()
        .map_err(|e| format!("图片请求失败：{e}"))?;

    let mut bytes = Vec::new();
    resp.into_reader()
        .take(3 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取图片失败：{e}"))?;

    let img = decode_image(url, &bytes)?;
    if let Some(p) = disk_path {
        let _ = std::fs::write(p, &bytes);
    }
    Ok(img)
}

fn svg_fontdb() -> &'static Arc<resvg::usvg::fontdb::Database> {
    static DB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = resvg::usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
}

fn looks_like_svg(url: &str, bytes: &[u8]) -> bool {
    let path_part = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path_part.ends_with(".svg") || path_part.ends_with(".svgz") {
        return true;
    }
    let head = std::str::from_utf8(&bytes[..bytes.len().min(256)]).unwrap_or("");
    let trimmed = head.trim_start();
    trimmed.starts_with("<svg") || trimmed.starts_with("<?xml") || head.contains("<svg")
}

fn decode_image(url: &str, bytes: &[u8]) -> Result<ColorImage, String> {
    if looks_like_svg(url, bytes) {
        return decode_svg(bytes);
    }
    let img = image::load_from_memory(bytes).map_err(|e| format!("图片解码失败：{e}"))?;
    let w = img.width();
    let h = img.height();
    let img = if w > 1200 {
        let nh = ((h as f32) * (1200.0 / w as f32)).round().max(1.0) as u32;
        img.resize(1200, nh, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn decode_svg(bytes: &[u8]) -> Result<ColorImage, String> {
    let mut opt = resvg::usvg::Options::default();
    opt.fontdb = Arc::clone(svg_fontdb());
    let tree = resvg::usvg::Tree::from_data(bytes, &opt)
        .map_err(|e| format!("SVG 解析失败：{e}"))?;
    let orig = tree.size();
    let ow = orig.width().max(1.0);
    let oh = orig.height().max(1.0);

    // 小徽章（如 shields.io 20px 高）适度放大保证清晰，大图上限 1024px
    let scale = if ow < 320.0 && oh <= 40.0 {
        2.0
    } else if ow > 1024.0 {
        1024.0 / ow
    } else {
        1.0
    };
    let pw = (ow * scale).round().clamp(1.0, 1200.0) as u32;
    let ph = (oh * scale).round().clamp(1.0, 1200.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph)
        .ok_or_else(|| "SVG 分配画布失败".to_string())?;
    let tf = resvg::tiny_skia::Transform::from_scale(pw as f32 / ow, ph as f32 / oh);
    resvg::render(&tree, tf, &mut pixmap.as_mut());
    Ok(ColorImage::from_rgba_premultiplied(
        [pw as usize, ph as usize],
        pixmap.data(),
    ))
}
