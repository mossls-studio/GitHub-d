# GitHub-d

[English](README.md) | 简体中文

基于 **Rust**（`eframe`/`egui` + GraphQL v4 + REST v3 + SQLite）编写的轻量级跨平台 GitHub 原生桌面客户端，采用 GitHub Primer 设计语言。

## 核心特性

- **6 国语言界面（联合国五语 + 日语）**：原生支持 **简体中文 (`zh-CN`)**、**English (`en`)**、**Français (`fr`)**、**Español (`es`)**、**Русский (`ru`)**、**日本語 (`ja`)**，首次启动自动识别系统语言，可在「设置 → 外观与排版」实时切换。
- **全局内容翻译**：支持仓库简介、Issue、PR、Release、README 与组织主页的按需翻译（Google / 微软 Edge / Azure），支持双语对照与本地 SQLite 缓存。
- **极速冷启动与离线缓存**：直读本机凭据（Windows 凭据管理器、`git credential fill` 或 `gh auth token`），SQLite WAL 模式异步缓存与 ETag `304` 条件请求。
- **原生仓库浏览与 PR Diff**：代码文件树、源码语法高亮、Markdown + HTML/SVG 徽章渲染、虚拟化三色 Unified Diff、分支切换与 Release 查看器。
- **内置多线程下载器**：自动按平台分组（`Windows`、`macOS`、`Linux`、`Android`、`iOS`、`其他`），纯 Rust 多线程 HTTP Range 下载（1–16 线程）、常用目录预设，并支持转发外部 `aria2` JSON-RPC。
- **个人中心与组织主页**：GitHub 风格个人主页（贡献热力图、热门仓库、Stars、Gists、组织）与原生组织主页（`概述` / `仓库` / `成员`）及「设置 → 组织管理」。
- **可停靠工作区**：支持拖拽分栏与标签停靠（`仓库`、`列表`、`详情`、`通知`、`全局搜索`、`个人中心`），内置多套布局与自定义工作区预设。

## 安装与下载

前往 [GitHub Releases](https://github.com/mossls-studio/GitHub-d/releases) 下载对应系统的安装版或便携版：

- **Windows (`x86_64`)**：`github-d-v*-windows-x86_64-setup.exe`（GitHub Primer 风格自研原生安装器）或 `github-d-v*-windows-x86_64-portable.zip`（便携版）
- **macOS (`Apple Silicon` & `Intel`)**：`github-d-v*-macos-{aarch64,x86_64}.dmg`（安装镜像）或 `github-d-v*-macos-{aarch64,x86_64}-portable.zip`（便携 `.app` 压缩包）
- **Linux (`x86_64`)**：`github-d-v*-linux-x86_64.deb`（Debian/Ubuntu 安装包）或 `github-d-v*-linux-x86_64-portable.tar.gz`（便携版）

### 登录认证

GitHub-d 自动复用本机已有 GitHub 凭据（不会在本地落盘保存任何明文 token）：

1. **Windows**：Windows 凭据管理器 / Git Credential Manager（`git credential fill`）或 `gh auth login`。
2. **macOS / Linux**：`git credential fill`（钥匙串 / `libsecret`）或 GitHub CLI（`gh auth login`）。

## 快捷键

| 快捷键 | 作用 |
|---|---|
| `Ctrl+K` | 聚焦顶栏 `owner/repo` 快速跳转框 |
| `F5` / `Ctrl+R` | 刷新当前仓库与通知数据 |
| `j` / `k` 或 `↓` / `↑` | 在列表中上下切换条目 |
| `o` | 在浏览器中打开当前条目 |
| `c` | 复制当前条目链接 |
| `Ctrl+Enter` | 发送评论 |
| `Esc` | 关闭当前弹窗或详情面板 |

## 从源码构建

### 环境依赖

- Rust 稳定版工具链（`rustup`）
- **仅 Linux 需要额外安装系统依赖**：
  ```bash
  sudo apt-get install -y \
    libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libxkbcommon-dev libssl-dev pkg-config libgl1-mesa-dev
  ```

### 编译与运行

```bash
cargo test
cargo build --release
cargo run --release
```

只验证数据层接口（不启动图形窗口）：

```bash
cargo run -- --selftest
```

## GitHub 自动构建发布

推送以 `v` 开头的版本标签（例如 `git tag v2.0.0 && git push origin v2.0.0`）即可自动触发 [`.github/workflows/release.yml`](.github/workflows/release.yml)，生成 Windows 安装包/便携版、macOS 双架构 `.dmg`、Linux `.deb`/`.tar.gz` 与 `SHA256SUMS.txt` 并发布到 GitHub Release。

## 开源协议

[MIT](LICENSE)
