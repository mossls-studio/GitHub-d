# GitHub-d

GitHub 的第三方桌面客户端。目标是解决网页版的两个慢点：**N+1 请求** 和 **DOM 渲染**。

## 现在的状态

**界面已开工，首个可运行版本已落地（2026-12-06）。**

- 仓库侧栏 + issue/PR 列表 + 详情与评论三栏跑通，一屏一次 GraphQL 请求
- 界面用 GitHub Primer 设计语言（明暗两套令牌，见 `src/theme.rs`）
- 实测：仓库列表 1.2~1.9 s、列表 0.46 s、详情 0.5~0.8 s（一次请求一个数）
- 还没做：sqlite 缓存 + ETag（目标二次打开 < 100 ms）、写操作（评论 / 改状态）、diff 页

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
src\main.rs      入口：装字体、起窗口、--selftest / --shot 两个开发参数
src\app.rs       界面：顶栏 / 仓库侧栏 / issue·PR 列表 / 详情面板 / 状态栏
src\theme.rs     Primer 令牌（明暗两套）→ egui Style
src\api.rs       GraphQL 客户端（ureq 连接复用），三个查询
src\model.rs     数据模型 + 相对时间
src\md.rs        markdown-lite 渲染（正文与评论）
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
