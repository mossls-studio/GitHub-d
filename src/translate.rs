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

/// FNV-1a 64-bit 稳定缓存键（v3：含块级前缀与 HTML/Markdown 标记保护）
pub fn cache_key(target_lang: &str, text: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in text.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("v3:{target_lang}:{h:016x}:{}", text.len())
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x309F | 0x30A0..=0x30FF)
}

fn is_cyrillic(c: char) -> bool {
    matches!(c as u32, 0x0400..=0x04FF)
}

/// 粗筛：过短、纯符号/数字、或目标语言与原文一致时跳过翻译
pub fn needs_translate(text: &str, target_lang: &str) -> bool {
    let t = text.trim();
    if t.chars().count() < 2 {
        return false;
    }
    let mut cjk = 0usize;
    let mut kana = 0usize;
    let mut cyr = 0usize;
    let mut ascii_alpha = 0usize;
    let mut alpha = 0usize;
    for ch in t.chars() {
        if is_kana(ch) {
            kana += 1;
            alpha += 1;
        } else if is_cjk(ch) {
            cjk += 1;
            alpha += 1;
        } else if is_cyrillic(ch) {
            cyr += 1;
            alpha += 1;
        } else if ch.is_ascii_alphabetic() {
            ascii_alpha += 1;
            alpha += 1;
        } else if ch.is_alphabetic() {
            alpha += 1;
        }
    }
    if alpha == 0 {
        return false;
    }
    let low = target_lang.to_ascii_lowercase();
    if low.starts_with("zh") && (cjk as f32 / alpha as f32) >= 0.35 && kana == 0 {
        return false;
    }
    if low.starts_with("ja") && kana > 0 {
        return false;
    }
    if low.starts_with("ru") && (cyr as f32 / alpha as f32) >= 0.35 {
        return false;
    }
    if low.starts_with("en") && (ascii_alpha as f32 / alpha as f32) >= 0.90 {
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
        let (masked, tokens) = protect_markup(trimmed);
        if !has_translatable_letters(&masked) {
            return Ok(trimmed.to_string());
        }
        // 超长文本按行切分，避免单段过长或超时
        let raw_tr = if masked.chars().count() > 1200 {
            let mut out = Vec::new();
            let mut chunk = String::new();
            for line in masked.lines() {
                if chunk.chars().count() + line.chars().count() > 1000 && !chunk.is_empty() {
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
            out.join("\n")
        } else {
            self.translate_chunk(cfg, &masked)?
        };
        Ok(restore_markup(&raw_tr, &tokens))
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
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t",
            url_encode(target_lang)
        );
        let resp = self
            .agent
            .post(&url)
            .set("User-Agent", "Mozilla/5.0")
            .set("Content-Type", "application/x-www-form-urlencoded;charset=utf-8")
            .send_string(&format!("q={encoded}"))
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

/// 保护围栏代码块、HTML 注释、HTML 标签、行内代码、Markdown 链接 URL 目标，避免翻译器破坏标签与链接。
pub fn protect_markup(text: &str) -> (String, Vec<String>) {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut tokens = Vec::new();
    let mut i = 0usize;

    let push_tok = |tok: &str, out: &mut String, tokens: &mut Vec<String>| {
        let idx = tokens.len();
        tokens.push(tok.to_string());
        out.push_str(&format!("@@{idx}@@"));
    };

    while i < len {
        // 0. 行首 Markdown 块级前缀（标题 #、GitHub 提示块 > [!NOTE]、列表 -/*/+/任务、引用 >）
        if i == 0 || bytes[i - 1] == b'\n' {
            let line_rest = &text[i..];
            let ws_len = line_rest.len() - line_rest.trim_start_matches([' ', '\t']).len();
            let after_ws = &line_rest[ws_len..];
            if let Some(prefix_len) = match_md_line_prefix(after_ws) {
                let total_len = ws_len + prefix_len;
                push_tok(&text[i..i + total_len], &mut out, &mut tokens);
                i += total_len;
                continue;
            }
        }

        // 1. 围栏代码块 ```...```
        if text[i..].starts_with("```") {
            let start = i;
            if let Some(rel_end) = text[i + 3..].find("```") {
                let end = i + 3 + rel_end + 3;
                push_tok(&text[start..end], &mut out, &mut tokens);
                i = end;
                continue;
            }
        }

        // 2. HTML 注释 <!-- ... -->
        if text[i..].starts_with("<!--") {
            let start = i;
            if let Some(rel_end) = text[i + 4..].find("-->") {
                let end = i + 4 + rel_end + 3;
                push_tok(&text[start..end], &mut out, &mut tokens);
                i = end;
                continue;
            }
        }

        // 3. HTML 标签 <tag ...> / </tag>
        if bytes[i] == b'<' && i + 1 < len {
            let next = bytes[i + 1];
            if next.is_ascii_alphabetic() || next == b'/' || next == b'!' {
                if let Some(end_rel) = find_html_tag_end(&text[i..]) {
                    let end = i + end_rel;
                    push_tok(&text[i..end], &mut out, &mut tokens);
                    i = end;
                    continue;
                }
            }
        }

        // 4. 行内代码 `...`
        if bytes[i] == b'`' {
            if let Some(rel_end) = text[i + 1..].find('`') {
                let candidate = &text[i + 1..i + 1 + rel_end];
                if !candidate.contains('\n') {
                    let end = i + 1 + rel_end + 1;
                    push_tok(&text[i..end], &mut out, &mut tokens);
                    i = end;
                    continue;
                }
            }
        }

        // 5. Markdown 图片 ![alt](url) 与链接目标 ](url)
        if text[i..].starts_with("![") {
            if let Some(end_rel) = find_md_link_end(&text[i + 1..]) {
                let end = i + 1 + end_rel;
                push_tok(&text[i..end], &mut out, &mut tokens);
                i = end;
                continue;
            }
        }
        if text[i..].starts_with("](") {
            if let Some(end_rel) = find_paren_end(&text[i + 2..]) {
                let end = i + 2 + end_rel;
                push_tok(&text[i..end], &mut out, &mut tokens);
                i = end;
                continue;
            }
        }

        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, tokens)
}

fn match_md_line_prefix(s: &str) -> Option<usize> {
    // GitHub Callout Alert: > [!NOTE] ...
    for pat in [
        "> [!NOTE]",
        "> [!TIP]",
        "> [!IMPORTANT]",
        "> [!WARNING]",
        "> [!CAUTION]",
    ] {
        if s.len() >= pat.len() && s[..pat.len()].eq_ignore_ascii_case(pat) {
            return Some(pat.len());
        }
    }
    // 标题: # ~ ###### 后跟空格
    let hashes = s.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && s.as_bytes().get(hashes) == Some(&b' ') {
        return Some(hashes + 1);
    }
    // 任务列表 / 无序列表 / 引用
    for pat in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "+ ", "> "] {
        if s.starts_with(pat) {
            return Some(pat.len());
        }
    }
    None
}

fn find_html_tag_end(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut quote: Option<u8> = None;
    for (idx, &b) in bytes.iter().enumerate().skip(1) {
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            return Some(idx + 1);
        } else if b == b'\n' && idx > 512 {
            return None;
        }
    }
    None
}

fn find_paren_end(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in s.char_indices() {
        if ch == '\n' {
            return None;
        }
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
            if depth == 0 {
                return Some(idx + 1);
            }
        }
    }
    None
}

fn find_md_link_end(s: &str) -> Option<usize> {
    let close_bracket = s.find("](")?;
    if s[..close_bracket].contains('\n') {
        return None;
    }
    let paren_end = find_paren_end(&s[close_bracket + 2..])?;
    Some(close_bracket + 2 + paren_end)
}

fn has_translatable_letters(masked: &str) -> bool {
    let bytes = masked.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if masked[i..].starts_with("@@") {
            if let Some(rel) = masked[i + 2..].find("@@") {
                if masked[i + 2..i + 2 + rel].chars().all(|c| c.is_ascii_digit()) {
                    i = i + 2 + rel + 2;
                    continue;
                }
            }
        }
        let ch = masked[i..].chars().next().unwrap();
        if ch.is_alphabetic() {
            return true;
        }
        i += ch.len_utf8();
    }
    false
}

pub fn restore_markup(translated: &str, tokens: &[String]) -> String {
    if tokens.is_empty() {
        return translated.to_string();
    }
    let mut out = String::with_capacity(translated.len() + tokens.len() * 16);
    let mut i = 0usize;
    let len = translated.len();

    while i < len {
        if translated[i..].starts_with("@@") {
            if let Some(rel) = translated[i + 2..].find("@@") {
                let inner = translated[i + 2..i + 2 + rel].trim();
                if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(idx) = inner.parse::<usize>() {
                        if let Some(orig) = tokens.get(idx) {
                            out.push_str(orig);
                            i = i + 2 + rel + 2;
                            continue;
                        }
                    }
                }
            }
        }
        let ch = translated[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protect_and_restore_html_and_markdown() {
        let src = r#"<p align="center"><img src="a.svg" alt="logo"><b>Hello world</b></p> and [click here](https://example.com) with `code_id`"#;
        let (masked, tokens) = protect_markup(src);
        assert!(!masked.contains("<p"));
        assert!(!masked.contains("align"));
        assert!(!masked.contains("<img"));
        assert!(!masked.contains("https://example.com"));
        assert!(!masked.contains("code_id"));
        assert!(masked.contains("Hello world"));
        assert!(masked.contains("[click here"));

        let fake_tr = masked
            .replace("Hello world", "你好世界")
            .replace("click here", "点击这里")
            .replace("@@0@@", "@@ 0 @@");
        let restored = restore_markup(&fake_tr, &tokens);
        assert_eq!(
            restored,
            r#"<p align="center"><img src="a.svg" alt="logo"><b>你好世界</b></p> and [点击这里](https://example.com) with `code_id`"#
        );
    }

    #[test]
    fn protect_markdown_headings_alerts_and_lists() {
        let src = "## Animation\n> [!NOTE]\n- **Built-in** support";
        let (masked, tokens) = protect_markup(src);
        assert!(!masked.contains("##"));
        assert!(!masked.contains("[!NOTE]"));
        let fake_tr = masked
            .replace("Animation", "动画")
            .replace("Built-in", "内置")
            .replace("support", "支持");
        let restored = restore_markup(&fake_tr, &tokens);
        assert_eq!(restored, "## 动画\n> [!NOTE]\n- **内置** 支持");
    }
}
