# 验证 GitHub GraphQL 是否比网页版 REST 快
# 用法：pwsh D:\app edit\GitHub-d\probe\graphql-probe.ps1
$ErrorActionPreference = 'Stop'
try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }

# --- 取 token：优先本机凭据（环境变量里的 GITHUB_TOKEN 可能是失效的），不打印 ---
$token = ''
$cred = ("protocol=https`nhost=github.com`n`n" | git credential fill) | Out-String
if ($cred -match 'password=(.+)') { $token = $Matches[1].Trim() }
if (-not $token) { $token = $env:GITHUB_TOKEN }
if (-not $token) { throw "拿不到 GitHub token" }

$H = @{
    Authorization        = "bearer $token"
    'User-Agent'         = 'GitHub-d-probe'
    'X-GitHub-Api-Version' = '2022-11-28'
}

function Time-Request([string]$label, [scriptblock]$action) {
    $sw = [Diagnostics.Stopwatch]::StartNew()
    try { $r = & $action } catch { throw "$label 失败：$($_.Exception.Message)" }
    $sw.Stop()
    return [pscustomobject]@{ step = $label; ms = [math]::Round($sw.Elapsed.TotalMilliseconds); body = $r }
}

Write-Host "`n== REST：串行请求 ==" -ForegroundColor Cyan
$rest = @()
$rest += Time-Request 'viewer' { Invoke-RestMethod -Uri 'https://api.github.com/user' -Headers $H }
$rest += Time-Request 'repos(20)' { Invoke-RestMethod -Uri 'https://api.github.com/user/repos?per_page=20&sort=pushed' -Headers $H }
$samples = @('facebook/react', 'microsoft/vscode', 'rust-lang/rust')
foreach ($s in $samples) {
    $rest += Time-Request "repo:$s" { Invoke-RestMethod -Uri "https://api.github.com/repos/$s" -Headers $H }
}
$rest | Format-Table -AutoSize | Out-String | Write-Host

$restTotal = ($rest | Measure-Object ms -Sum).Sum
$restAvg = [math]::Round(($rest | Measure-Object ms -Average).Average)
Write-Host ("REST 实测 5 个请求共 {0} ms，均值 {1} ms/请求" -f $restTotal, $restAvg)
Write-Host ("若按网页版那样取 20 个仓库 + 每仓库 3 项计数 = 61 个请求，估算 {0:N1} 秒" -f (61 * $restAvg / 1000))

Write-Host "`n== GraphQL：一次请求 ==" -ForegroundColor Cyan
$q = @'
query {
  viewer {
    login
    repositories(first: 20, orderBy: {field: PUSHED_AT, direction: DESC}) {
      nodes {
        nameWithOwner
        stargazerCount
        updatedAt
        issues(states: OPEN) { totalCount }
        pullRequests(states: OPEN) { totalCount }
      }
    }
  }
}
'@
$body = @{ query = $q } | ConvertTo-Json -Compress

$gql = Time-Request 'graphql(20 repos + counts)' {
    Invoke-RestMethod -Uri 'https://api.github.com/graphql' -Headers $H -Method Post -Body $body -ContentType 'application/json'
}
$gql | Format-Table -AutoSize | Out-String | Write-Host

# 校验：确认真的拿到了数据，不是空壳
$nodes = $gql.body.data.viewer.repositories.nodes
$login = $gql.body.data.viewer.login
Write-Host ("返回仓库 {0} 个，登录名 {1}" -f @($nodes).Count, $login)
if (@($nodes).Count -gt 0) {
    Write-Host ("示例：{0}　★{1}　issue {2}　PR {3}" -f $nodes[0].nameWithOwner, $nodes[0].stargazerCount, $nodes[0].issues.totalCount, $nodes[0].pullRequests.totalCount)
}

Write-Host "`n== 结论 ==" -ForegroundColor Cyan
$speedup = [math]::Round((61 * $restAvg) / $gql.ms, 1)
Write-Host ("GraphQL 单次 {0} ms vs REST 61 次估算 {1:N1} 秒 → 快约 {2}x" -f $gql.ms, (61 * $restAvg / 1000), $speedup)
