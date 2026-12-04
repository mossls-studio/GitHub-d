# GitHub-d

GitHub 的第三方桌面客户端。目标是解决网页版的两个慢点：**N+1 请求** 和 **DOM 渲染**。

## 现在的状态

只有验证脚本，还没开始写界面。第一阶段只回答一个问题：
**用 GraphQL 一次拉完一屏，能不能把刷新做到 1 秒以内。**

答案：能。实测数据见 `docs/probe-result.md`。

## 技术选型（待定）

| 项 | 倾向 | 理由 |
|---|---|---|
| 壳 | Tauri | 本机已有 colorms / Formatmos / MuxVideo 一套 Rust 经验 |
| 界面 | egui 或 Web 前端 | 前者与既有项目一致，后者排版更快 |
| 数据 | GraphQL v4 一次拉取 | 吃 REST 的 N+1 |
| 缓存 | sqlite + ETag / 条件请求 | 二次打开接近 0 延迟 |
| 范围 | 只做读 + 轻操作 | 不做完整 Git 客户端，那是 Fork/GitKraken 的地盘 |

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
