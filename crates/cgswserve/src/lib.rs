//! The pages Worker. Static assets hold one folder per host (`<host>/index.html`, ...); this
//! Worker picks the folder by the Host header, answers `POST /mcp` with cgswedge over the host's
//! prebuilt `mcp/answers.json`, and turns each request into one counter event: logged, and sent as
//! one small OTLP body in `waitUntil` when the Worker has an `OTLP_URL` (https only) and an
//! `OTLP_TOKEN` secret. Without both nothing is sent. The event holds the project, the output
//! form, the visitor class and the MCP tool; no address and no user agent leave the Worker.

use cgswedge::{mcp, visitor};
use worker::*;

#[event(fetch)]
async fn fetch(mut req: Request, env: Env, ctx: Context) -> Result<Response> {
    let url = req.url()?;
    // `<host>.localhost` reaches the same site in a local preview; Cloudflare never routes such a name here.
    let raw_host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let host = raw_host.strip_suffix(".localhost").unwrap_or(&raw_host).to_owned();
    let path = url.path().to_owned();
    let assets = env.assets("ASSETS")?;
    let ua = req.headers().get("user-agent")?.unwrap_or_default();
    let is_mcp = path == "/mcp";
    let mut tool = None;
    let resp = if is_mcp {
        let mut a = assets.fetch(format!("https://assets.invalid/{host}/mcp/answers.json"), None).await?;
        if a.status_code() != 200 {
            return Response::error("no such site", 404);
        }
        let answers: mcp::Answers = serde_json::from_str(&a.text().await?).map_err(|e| Error::RustError(e.to_string()))?;
        let headers: Vec<(String, String)> = req.headers().entries().collect();
        let method = req.method().to_string();
        let body = if method == "POST" { req.text().await? } else { String::new() };
        tool = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .filter(|v| v["method"] == "tools/call")
            .and_then(|v| v["params"]["name"].as_str().map(str::to_owned));
        let r = mcp::handle(&mcp::Request { method, host: host.clone(), headers, body }, &answers);
        let has_body = !r.body.is_empty();
        let mut out = if has_body { Response::ok(r.body)? } else { Response::empty()? }.with_status(r.status);
        if has_body {
            out.headers_mut().set("content-type", "application/json")?;
        }
        if let Some(allow) = r.allow {
            out.headers_mut().set("allow", allow)?;
        }
        out
    } else {
        let file = if path.ends_with('/') { format!("{path}index.html") } else { path.clone() };
        let r = assets.fetch(format!("https://assets.invalid/{host}{file}"), None).await?;
        r
    };
    let event = visitor::CounterEvent {
        project: host.split('.').next().unwrap_or_default().to_owned(),
        output: visitor::output_of(&path),
        visitor: visitor::classify(&ua, is_mcp),
        tool,
    };
    console_log!("{}", serde_json::to_string(&event).unwrap_or_default());
    let url = env.var("OTLP_URL").ok().map(|v| v.to_string());
    let token = env.secret("OTLP_TOKEN").ok().map(|v| v.to_string());
    if let (Some(url), Some(token)) = (visitor::otlp_target(url.as_deref()).map(str::to_owned), token.filter(|t| !t.is_empty())) {
        let body = visitor::otlp_request(&event, Date::now().as_millis());
        ctx.wait_until(async move {
            let headers = Headers::new();
            if headers.set("content-type", "application/json").is_err() || headers.set("authorization", &format!("Bearer {token}")).is_err() {
                return;
            }
            let mut init = RequestInit::new();
            init.with_method(Method::Post).with_headers(headers).with_body(Some(body.into()));
            if let Ok(request) = Request::new_with_init(&url, &init) {
                // A failed send loses one count; it never changes the answer the visitor got.
                let _ = Fetch::Request(request).send().await;
            }
        });
    }
    Ok(resp)
}
