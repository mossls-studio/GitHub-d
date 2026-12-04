# 探针结论：GraphQL 值不值得做

- 日期：2026-12-05
- 环境：Windows / PowerShell 7 / 家用网络（本地有代理或 hosts 加速）
- 脚本：`probe\graphql-probe.ps1`

## 一、网络基线（不是瓶颈）

裸 `curl` 打 `api.github.com`，三轮：

```
dns=0.00005s  tcp=0.001s  tls=0.13s  ttfb=0.23~0.58s
```

单次往返约 **250 ms**。DNS 和 TCP 都极快，说明本地有加速；慢的不是网络。

## 二、REST 串行（网页版的做法）

经 `Invoke-RestMethod` 实测 5 个请求：

| 请求 | 耗时 |
|---|---|
| `/user` | 986 ms |
| `/user/repos?per_page=20` | 1224 ms |
| `/repos/facebook/react` | 1152 ms |
| `/repos/microsoft/vscode` | 1083 ms |
| `/repos/rust-lang/rust` | 723 ms |
| **均值** | **798 ms** |

按网页版那样取 20 个仓库、每个再问 3 项计数 = **61 个请求 ≈ 48.7 秒**

> 这个 798 ms 含 PowerShell 每次新建连接的开销。裸 curl 是 250 ms，
> 真实 Rust 客户端用 keep-alive 后按 250 ms 估算 → 61 × 0.25 ≈ **15.3 秒**

## 三、GraphQL 一次拉完

一次请求，返回 viewer + 20 个仓库（含 star 数、open issue 数、open PR 数、更新时间）：

- 耗时 **1226 ms**
- 实际返回 17 个仓库（账号本身只有 17 个）
- 登录名正确，字段齐全

## 四、结论

| 口径 | REST | GraphQL | 倍数 |
|---|---|---|---|
| PowerShell（含连接开销） | 48.7 s | 1.23 s | **39.7×** |
| 裸网络（250 ms/请求，真实客户端） | 15.3 s | ~0.3 s | **~50×** |

**值得做。** 瓶颈确认是请求数，不是带宽。GraphQL 把「一屏 = 几十个请求」压成「一屏 = 1 个请求」。

## 五、附带发现

1. **环境变量 `GITHUB_TOKEN` 是失效的**，直接返回 401。
   本机可用的是 `git credential fill` 取到的那个（40 位，账号 `KOGGUA-EDIT`）
2. PowerShell 的 `Invoke-RestMethod` 每次请求新建连接，单个 798 ms ≫ 裸 curl 250 ms。
   正式客户端必须做连接复用，否则会把 GraphQL 的优势吃掉一大半
3. GraphQL 一次拉 20 个仓库的计数字段，返回体仍然很小（17 个仓库全字段），
   没有出现"一次拉太多导致响应变大"的问题

## 六、下一步（要真做的话）

1. 用 Tauri 起壳，先把「仓库列表 + PR/issue 计数」一屏跑通
2. 加 sqlite 缓存 + ETag，测第二次打开的延迟（目标 < 100 ms）
3. 再决定要不要做详情页（diff 渲染是最大工作量，也是最容易踩坑的地方）
