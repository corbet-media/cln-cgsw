//! The one experiment before serving MCP from prebuilt answers: does the official MCP Rust SDK
//! (rmcp), as a client, work against our endpoint in both protocol eras?
//!
//!   mcpclient URL modern|legacy|auto      list the tools, call each one, print what came back
//!
//! Exit 0 when every tool answered with text in the chosen mode.

use rmcp::model::{CallToolRequestParams, ClientConfig, ProtocolVersion};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{ClientLifecycleMode, ClientServiceExt};

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let (url, mode) = (args.get(1).cloned().unwrap_or_default(), args.get(2).cloned().unwrap_or_else(|| "modern".into()));
    let lifecycle = match mode.as_str() {
        "legacy" => ClientLifecycleMode::Initialize,
        "auto" => ClientLifecycleMode::Auto { preferred_versions: vec![ProtocolVersion::V_2026_07_28], legacy_version: None },
        _ => ClientLifecycleMode::Discover { preferred_versions: vec![ProtocolVersion::V_2026_07_28] },
    };
    let transport = StreamableHttpClientTransport::from_config(StreamableHttpClientTransportConfig::with_uri(url.clone()));
    let client = match ClientConfig::default().serve_with_lifecycle(transport, lifecycle).await {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{mode}: start failed: {e}");
            return std::process::ExitCode::from(1);
        }
    };
    println!("{mode}: server {:?}", client.peer_info().and_then(|i| i.server_info.as_ref().map(|s| s.name.clone())));
    let tools = match client.list_all_tools().await {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{mode}: tools/list failed: {e}");
            return std::process::ExitCode::from(1);
        }
    };
    let mut ok = !tools.is_empty();
    for t in &tools {
        let mut params = CallToolRequestParams::new(t.name.to_string());
        let needs_project = t.input_schema.get("properties").and_then(|p| p.get("project")).and_then(|p| p.get("enum")).and_then(|e| e.get(0)).cloned();
        if let Some(first) = needs_project {
            params = params.with_arguments(serde_json::json!({ "project": first }).as_object().cloned().unwrap_or_default());
        }
        match client.call_tool(params).await {
            Ok(r) => {
                let text = r.content.first().and_then(|c| c.as_text()).map(|t| t.text.clone()).unwrap_or_default();
                println!("{mode}: {} -> {} chars: {}", t.name, text.len(), text.lines().next().unwrap_or(""));
                ok &= !text.is_empty();
            }
            Err(e) => {
                println!("{mode}: {} failed: {e}", t.name);
                ok = false;
            }
        }
    }
    let _ = client.cancel().await;
    if ok { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::from(1) }
}
