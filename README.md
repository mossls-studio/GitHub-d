# GitHub-d

GitHub 的第三方桌面客户端。目标是解决网页版的两个慢点：**N+1 请求** 和 **DOM 渲染**。

## 现在的状态

**v1.0.0 日用版本已落地（2026-12-06）。**

- **极速冷启动**：Windows 凭据管理器直读（毫秒级）+ `glow` 轻量渲染后端 + 三层防闪白（`DWMWA_CLOAK` + 背景画刷 + `clear_color`），首帧可用约 270~300 ms
- **本地缓存与离线容错**：SQLite（WAL 模式，异步写入线程）缓存仓库、列表、详情与 PR 文件变更，支持 ETag 304 条件请求；断网时自动展示本地缓存并附顶部重试横幅
- **一屏一次请求与分页**：仓库侧栏、issue / PR 列表（含 GraphQL 游标分页「加载更多」）与详情面板，支持明暗 Primer 主题切换
- **PR Diff 视图**：文件树 + 虚拟化三色 Unified Diff 高亮（超大文件自动折叠 + 宽屏阅读模式）
- **导航、通知与全局搜索**：顶栏 `owner/repo` / URL 快速跳转（`Ctrl+K`）、通知收件箱（支持标为已读）、跨仓全局搜索与常用筛选 chip
- **轻量写操作**：发表评论（Markdown 编辑/预览 + `Ctrl+Enter` 发送）、关闭/重开 issue 或 PR（二次确认）、新建 Issue、标签多选管理
- **Markdown 增强与窗口记忆**：支持 GFM 表格、代码块语法着色与一键复制、可点击链接/图片占位、任务列表、删除线/斜体；自动记忆窗口尺寸、位置与最大化状态

## 快捷键

| 快捷键 | 作用 |
|---|---|
| `Ctrl+K` | 聚焦顶栏仓库快速跳转框 |
| `F5` / `Ctrl+R` | 刷新当前视图数据 |
| `j` / `k` 或 `↓` / `↑` | 列表中上下切换选中条目 |
| `o` | 在浏览器中打开当前条目 |
| `c` | 复制当前条目链接到剪贴板 |
| `Ctrl+Enter` | 在评论输入框中直接发送评论 |
| `Esc` | 依次关闭新建弹窗、标签编辑器或详情面板 |

## 跑起来

```powershell
cargo run                      # 正常启动
cargo run -- --selftest        # 不起窗口，只验数据层（token → 仓库 → 列表 → 详情）
cargo run -- --shot D:\暂时\a.bmp --repo rust-lang/rust --shot-delay-ms 9000 [--light]
                               # 界面就绪后把窗口存成 BMP 再退出，界面自查用
```

`--repo owner/name` 会强制选中某个仓库（不在自己的列表里就临时插一条），用来给公开仓库截图。

## 技术选型（已定，2026-12-05）

| 项 | 决定 | 理由 |
|---|---|---|
| 界面 | **egui / eframe 0.38** | 与 colorms / Formatmos / MuxVideo 同一套栈；实测与 Web 渲染无实质差别 |
| 数据 | **GraphQL v4 一次拉取** | 实测 1 次 1.3 s vs REST 47 次 22.9 s |
| 缓存 | sqlite + ETag / 条件请求 | 待做，目标二次打开 < 100 ms |
| diff | egui 自绘 + 虚拟化 | 先做三色高亮；不够再考虑嵌 WebView |
| 范围 | 只做读 + 评论 + 状态 | 不做 commit / push / merge，那是本地 Git 客户端的地盘 |

### 为什么不用 GPUI

实测对比过（见 `demo/`）：注释斜体、抗锯齿、行高字距、滚动抖动——四项在 760×620 的窗口里
都看不出实质差别。GPUI 的优势要到 Houdini 那种量级（同屏几千节点）才兑现，这里用不上，
而它的代价是 API 不稳定、生态薄、要读源码。

### 为什么不用 WebView

同样的实测结论：渲染差别不构成理由。多一个 WebView2 进程（50~150 MB）+ 一套 HTML 构建链，
换不来看得见的收益。真到 diff 页撑不住了再嵌，那时也有 `SetVirtualHostNameToFolderMapping` 这条退路。

## 不做什么

- 不碰本地仓库操作（clone / merge / rebase）
- 不做编辑器
- 不做 Actions 日志的全量渲染（那是网页版做得最好的部分）

## 目录

```
src\main.rs      入口：凭据预取、装字体、恢复窗口几何、起窗口、--selftest / --shot / --timing
src\app.rs       界面：顶栏 / 仓库侧栏 / issue·PR 列表 / 详情与写操作 / 通知 / 全局搜索 / 状态栏
src\theme.rs     Primer 令牌（明暗两套）→ egui Style
src\api.rs       GraphQL v4 + REST v3 客户端（Windows 凭据直读、ETag 304、读写接口）
src\cache.rs     SQLite（WAL 模式）多仓库/详情/PR Diff 本地缓存与异步写入线程
src\diff.rs      PR Unified Diff 解析、文件侧栏与虚拟化三色渲染
src\state.rs     轻量状态持久化（上次仓库、明暗主题、最近访问、窗口尺寸位置）
src\win.rs       Windows DWM 防闪白隐身与沉浸式暗色标题栏同步
src\timing.rs    冷启动分阶段打点日志（--timing）
src\model.rs     数据模型 + 相对/绝对时间格式化
src\md.rs        markdown-lite 渲染（表格、代码块着色与复制、可点击链接、任务列表）
src\icons.rs     Octicon 风格图标，全部 painter 现画
src\shot.rs      开发用：窗口渲染结果写 BMP

probe\graphql-probe.ps1   REST vs GraphQL 的耗时对比，一次性验证脚本
probe-rs\                 Rust 版实测（keep-alive 下的真实延迟）
demo\egui-demo\           egui 与 Web 的 diff 渲染对照
docs\probe-result.md      实测数据与结论
```

## 规矩

- 新建功能先提交能跑的版本，再迭代
- token 从本机凭据取（`git credential fill`），不写进任何文件
  —— 注意：环境变量 `GITHUB_TOKEN` 本机是失效的，别用
