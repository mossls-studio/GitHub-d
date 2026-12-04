use serde_json::Value;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::Instant;

fn token_from_git() -> String {
    let mut child = Command::new("git")
        .args(["credential", "fill"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("无法执行 git credential fill");

    {
        let mut si = child.stdin.take().expect("stdin");
        si.write_all(b"protocol=https\nhost=github.com\n\n")
            .expect("写入凭据查询");
    }

    let out = child.wait_with_output().expect("读取凭据");
    let s = String::from_utf8_lossy(&out.stdout);
    for line in s.lines() {
        if let Some(v) = line.strip_prefix("password=") {
            return v.trim().to_string();
        }
    }
    String::new()
}

fn main() {
    let tok = token_from_git();
    if tok.is_empty() {
        eprintln!("拿不到 token，退出");
        std::process::exit(1);
    }
    println!("token 长度 {}（不显示内容）", tok.len());

    // 单个 Agent = 一条 keep-alive 连接复用池
    let agent = ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(30))
        .build();
    let auth = format!("bearer {}", tok);
    let ua = "github-d-probe/0.1";

    let get = |url: &str| -> Option<Value> {
        match agent.get(url).set("Authorization", &auth).set("User-Agent", ua).call() {
            Ok(r) => r.into_json::<Value>().ok(),
            Err(e) => {
                eprintln!("  ! {} -> {}", url, e);
                None
            }
        }
    };

    // ---------- REST：复刻网页版的 N+1 ----------
    println!("\n== REST 串行（连接复用）==");
    let t_rest = Instant::now();

    let me = get("https://api.github.com/user");
    if me.is_none() {
        eprintln!("认证失败");
        std::process::exit(1);
    }

    let mut n_rest = 1usize; // /user
    let repos = get("https://api.github.com/user/repos?per_page=20&sort=pushed&affiliation=owner");
    n_rest += 1;

    let mut names: Vec<String> = Vec::new();
    if let Some(v) = &repos {
        if let Some(arr) = v.as_array() {
            for r in arr.iter().take(20) {
                if let Some(f) = r.get("full_name").and_then(|x| x.as_str()) {
                    names.push(f.to_string());
                }
            }
        }
    }
    println!("仓库 {} 个：{}", names.len(), names.join(", "));

    for full in &names {
        // 每个仓库 3 个子请求：详情、open issues、open PRs
        get(&format!("https://api.github.com/repos/{}", full));
        get(&format!(
            "https://api.github.com/repos/{}/issues?state=open&per_page=1",
            full
        ));
        get(&format!(
            "https://api.github.com/repos/{}/pulls?state=open&per_page=1",
            full
        ));
        n_rest += 3;
    }

    let rest_ms = t_rest.elapsed().as_millis();
    println!("REST 共 {} 个请求，用时 {} ms（均值 {} ms/请求）",
             n_rest, rest_ms,
             if n_rest > 0 { rest_ms as f64 / n_rest as f64 } else { 0.0 });

    // ---------- GraphQL：一次拉完 ----------
    println!("\n== GraphQL 一次请求 ==");
    let q = r#"query {
      viewer {
        login
        repositories(first: 20, orderBy: {field: PUSHED_AT, direction: DESC}, affiliations: [OWNER]) {
          totalCount
          nodes {
            nameWithOwner
            stargazerCount
            updatedAt
            issues(states: OPEN) { totalCount }
            pullRequests(states: OPEN) { totalCount }
          }
        }
      }
    }"#;
    let body = serde_json::json!({ "query": q });

    let t_gql = Instant::now();
    let resp = agent
        .post("https://api.github.com/graphql")
        .set("Authorization", &auth)
        .set("User-Agent", ua)
        .set("Content-Type", "application/json")
        .send_json(&body);
    let gql_ms = t_gql.elapsed().as_millis();

    match resp {
        Ok(r) => {
            let v: Value = r.into_json().unwrap_or(Value::Null);
            let login = v["data"]["viewer"]["login"].as_str().unwrap_or("?");
            let total = v["data"]["viewer"]["repositories"]["totalCount"]
                .as_u64()
                .unwrap_or(0);
            let nodes = v["data"]["viewer"]["repositories"]["nodes"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            println!("GraphQL 用时 {} ms，返回 {} 个仓库（totalCount {}），登录名 {}", gql_ms, nodes.len(), total, login);
            if let Some(n) = nodes.first() {
                println!(
                    "  示例：{}  ★{}  issue {}  PR {}",
                    n["nameWithOwner"].as_str().unwrap_or("?"),
                    n["stargazerCount"].as_u64().unwrap_or(0),
                    n["issues"]["totalCount"].as_u64().unwrap_or(0),
                    n["pullRequests"]["totalCount"].as_u64().unwrap_or(0)
                );
            }
            println!("\n== 结论 ==");
            println!(
                "REST {} 请求 {} ms  vs  GraphQL 1 请求 {} ms   →  快约 {:.1}×",
                n_rest, rest_ms, gql_ms,
                if gql_ms > 0 { rest_ms as f64 / gql_ms as f64 } else { 0.0 }
            );
            println!("（以上为真实 keep-alive 连接，不含 PowerShell 开销）");
        }
        Err(e) => {
            eprintln!("GraphQL 失败：{e}（{} ms）", gql_ms);
        }
    }
}
