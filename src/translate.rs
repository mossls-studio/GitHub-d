//! 全局内容翻译（仅翻译 GitHub 数据内容，不翻译本软件 UI 文本）。
//!
//! 支持 Google 翻译（免 Key）与微软翻译（默认免 Key Edge 通道，亦支持 Azure Key/Region）。

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Provider {
    Google,
    Microsoft,
}

impl Default for Provider {
    fn default() -> Self {
        Self::Google
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TranslateConfig {
    pub enabled: bool,
    pub provider: Provider,
    pub target_lang: String,
    pub repo_name: bool,
    pub repo_desc: bool,
    pub item_title: bool,
    pub item_body: bool,
    pub bilingual: bool,
    pub azure_key: String,
    pub azure_region: String,
}

impl Default for TranslateConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: Provider::Google,
            target_lang: "zh-CN".to_string(),
            repo_name: false,
            repo_desc: true,
            item_title: true,
            item_body: true,
            bilingual: true,
            azure_key: String::new(),
            azure_region: String::new(),
        }
    }
}

/// FNV-1a 64-bit 稳定缓存键
pub fn cache_key(target_lang: &str, text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in text.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{target_lang}:{h:016x}:{}", text.len())
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

/// 粗筛：过短、纯符号/数字、或目标为中文且原文已是中文时跳过翻译
pub fn needs_translate(text: &str, target_lang: &str) -> bool {
    let t = text.trim();
    if t.chars().count() < 2 {
        return false;
    }
    let mut cjk = 0usize;
    let mut alpha = 0usize;
    for ch in t.chars() {
        if is_cjk(ch) {
            cjk += 1;
            alpha += 1;
        } else if ch.is_alphabetic() {
            alpha += 1;
        }
    }
    if alpha == 0 {
        return false;
    }
    if target_lang.starts_with("zh") && (cjk as f32 / alpha as f32) >= 0.35 {
        return false;
    }
    true
}

pub struct Translator {
    agent: ureq::Agent,
    edge_jwt: Mutex<Option<(String, Instant)>>,
}

impl Translator {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(6))
            .timeout_read(Duration::from_secs(12))
            .build();
        Self {
            agent,
            edge_jwt: Mutex::new(None),
        }
    }

    pub fn translate(&self, cfg: &TranslateConfig, text: &str) -> Result<String, String> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(String::new());
        }
        // 超长文本按行切分，避免 GET URL 过长或单段超时
        if trimmed.chars().count() > 2200 {
            let mut out = Vec::new();
            let mut chunk = String::new();
            for line in trimmed.lines() {
                if chunk.chars().count() + line.chars().count() > 1800 && !chunk.is_empty() {
                    out.push(self.translate_chunk(cfg, &chunk)?);
                    chunk.clear();
                }
                if !chunk.is_empty() {
                    chunk.push('\n');
                }
                chunk.push_str(line);
            }
            if !chunk.is_empty() {
                out.push(self.translate_chunk(cfg, &chunk)?);
            }
            return Ok(out.join("\n"));
        }
        self.translate_chunk(cfg, trimmed)
    }

    fn translate_chunk(&self, cfg: &TranslateConfig, text: &str) -> Result<String, String> {
        match cfg.provider {
            Provider::Google => self.google(text, &cfg.target_lang),
            Provider::Microsoft => self.microsoft(cfg, text),
        }
    }

    fn google(&self, text: &str, target_lang: &str) -> Result<String, String> {
        let encoded = url_encode(text);
        let url = format!(
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t&q={encoded}",
            url_encode(target_lang)
        );
        let resp = self
            .agent
            .get(&url)
            .set("User-Agent", "Mozilla/5.0")
            .call()
            .map_err(|e| format!("Google 翻译请求失败：{e}"))?;
        let v: Value = resp
            .into_json()
            .map_err(|e| format!("Google 翻译解析失败：{e}"))?;
        let arr = v
            .get(0)
            .and_then(|x| x.as_array())
            .ok_or_else(|| "Google 翻译返回格式异常".to_string())?;
        let mut out = String::new();
        for seg in arr {
            if let Some(s) = seg.get(0).and_then(|x| x.as_str()) {
                out.push_str(s);
            }
        }
        if out.is_empty() {
            Err("Google 翻译返回空结果".to_string())
        } else {
            Ok(out)
        }
    }

    fn edge_token(&self) -> Result<String, String> {
        if let Ok(guard) = self.edge_jwt.lock() {
            if let Some((tok, ts)) = &*guard {
                if ts.elapsed() < Duration::from_secs(480) {
                    return Ok(tok.clone());
                }
            }
        }
        let resp = self
            .agent
            .get("https://edge.microsoft.com/translate/auth")
            .set("User-Agent", "Mozilla/5.0")
            .call()
            .map_err(|e| format!("获取微软翻译令牌失败：{e}"))?;
        let tok = resp
            .into_string()
            .map_err(|e| format!("读取微软翻译令牌失败：{e}"))?
            .trim()
            .to_string();
        if tok.is_empty() {
            return Err("微软翻译返回空令牌".to_string());
        }
        if let Ok(mut guard) = self.edge_jwt.lock() {
            *guard = Some((tok.clone(), Instant::now()));
        }
        Ok(tok)
    }

    fn microsoft(&self, cfg: &TranslateConfig, text: &str) -> Result<String, String> {
        let to = match cfg.target_lang.as_str() {
            "zh-CN" => "zh-Hans",
            "zh-TW" => "zh-Hant",
            other => other,
        };
        let body = json!([{ "Text": text }]);
        let key = cfg.azure_key.trim();

        let resp = if !key.is_empty() {
            let url = format!(
                "https://api.cognitive.microsofttranslator.com/translate?api-version=3.0&to={}",
                url_encode(to)
            );
            let mut req = self
                .agent
                .post(&url)
                .set("Ocp-Apim-Subscription-Key", key)
                .set("Content-Type", "application/json");
            let reg = cfg.azure_region.trim();
            if !reg.is_empty() {
                req = req.set("Ocp-Apim-Subscription-Region", reg);
            }
            req.send_json(body)
                .map_err(|e| format!("微软 Azure 翻译请求失败：{e}"))?
        } else {
            let jwt = self.edge_token()?;
            let url = format!(
                "https://api-edge.cognitive.microsofttranslator.com/translate?from=&to={}&api-version=3.0&includeSentenceLength=false",
                url_encode(to)
            );
            self.agent
                .post(&url)
                .set("Authorization", &format!("Bearer {jwt}"))
                .set("Content-Type", "application/json")
                .set("User-Agent", "Mozilla/5.0")
                .send_json(body)
                .map_err(|e| format!("微软免费翻译请求失败：{e}"))?
        };

        let v: Value = resp
            .into_json()
            .map_err(|e| format!("微软翻译解析失败：{e}"))?;
        v.get(0)
            .and_then(|x| x.get("translations"))
            .and_then(|x| x.get(0))
            .and_then(|x| x.get("text"))
            .and_then(|x| x.as_str())
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "微软翻译返回空结果".to_string())
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for &b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}
