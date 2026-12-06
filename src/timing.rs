//! 冷启动计时：加 `--timing` 或环境变量 `GITHUB_D_TIMING=1` 时，把各阶段耗时打到 stderr。
//! 用来回答「启动慢在哪」，优化前后都靠它对比。

use std::sync::OnceLock;
use std::time::Instant;

static T0: OnceLock<Instant> = OnceLock::new();
static ON: OnceLock<bool> = OnceLock::new();

pub fn start() {
    let _ = T0.set(Instant::now());
    let on = std::env::args().any(|a| a == "--timing")
        || std::env::var("GITHUB_D_TIMING").is_ok();
    let _ = ON.set(on);
}

pub fn mark(label: &str) {
    if !*ON.get_or_init(|| false) {
        return;
    }
    let t0 = T0.get().copied().unwrap_or_else(Instant::now);
    eprintln!(
        "[timing] {:>8.1} ms  {}",
        t0.elapsed().as_secs_f64() * 1000.0,
        label
    );
}
