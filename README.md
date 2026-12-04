# GitHub-d

GitHub 的第三方桌面客户端。目标是解决网页版的两个慢点：**N+1 请求** 和 **DOM 渲染**。

## 现在的状态

只有验证脚本，还没开始写界面。第一阶段只回答一个问题：
**用 GraphQL 一次拉完一屏，能不能把刷新做到 1 秒以内。**

答案：能。实测数据见 `docs/probe-result.md`。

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
probe\graphql-probe.ps1   REST vs GraphQL 的耗时对比，一次性验证脚本
docs\probe-result.md      实测数据与结论
```

## 规矩

- 新建功能先提交能跑的版本，再迭代
- token 从本机凭据取（`git credential fill`），不写进任何文件
  —— 注意：环境变量 `GITHUB_TOKEN` 本机是失效的，别用
