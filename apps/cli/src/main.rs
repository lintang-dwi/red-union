//! Operator CLI (`red-union`) for inspecting Control Plane health, nodes, and jobs.

use anyhow::Context;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("status");
    let base_url =
        std::env::var("RED_UNION_URL").unwrap_or_else(|_| "http://127.0.0.1:8080".to_string());

    let client = reqwest::Client::new();
    let endpoint = match cmd {
        "status" | "health" => "/api/v1/health",
        "nodes" => "/api/v1/nodes",
        "jobs" => "/api/v1/jobs",
        "setup" => "/api/v1/setup/status",
        other => {
            eprintln!("Usage: red-union [status|nodes|jobs|setup]\nUnknown command: {other}");
            std::process::exit(2);
        }
    };

    let url = format!("{}{}", base_url.trim_end_matches('/'), endpoint);
    let resp = client
        .get(&url)
        .send()
        .await
        .with_context(|| format!("failed to reach Control Plane at {url}"))?
        .error_for_status()?;

    let body: serde_json::Value = resp.json().await?;
    println!("{}", serde_json::to_string_pretty(&body)?);
    Ok(())
}
