//! The MCP endpoint over prebuilt answers, for both protocol eras on one endpoint.
//!
//! Modern (revision 2026-07-28 and later): stateless; every request carries its version in
//! `params._meta`, mirrored in the `MCP-Protocol-Version`, `Mcp-Method` and `Mcp-Name` headers,
//! which must match the body. Legacy (2025-11-25 and earlier): an `initialize` handshake, then
//! plain requests; no session is ever minted. Every answer is read from [`Answers`], which the
//! build writes; nothing is computed per request beyond choosing the prebuilt result.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The modern revisions this server speaks, newest first.
pub const MODERN: &[&str] = &["2026-07-28"];
/// The legacy revisions this server answers after `initialize`, newest first.
pub const LEGACY: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26"];

const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// How long a client may cache discovery and the tool list: the answers change only with a build.
const TTL_MS: u64 = 3_600_000;

/// Everything the endpoint can say, prebuilt by the generator.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Answers {
    pub server: ServerInfo,
    pub instructions: String,
    /// Tool definitions as `tools/list` returns them.
    pub tools: Vec<Value>,
    /// `results[tool][argument]`: the `tools/call` result. The argument key is the value of the
    /// tool's single enum argument, or `""` for a tool without arguments.
    pub results: BTreeMap<String, BTreeMap<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServerInfo {
    pub name: String,
    pub title: String,
    pub version: String,
}

/// An HTTP request as the endpoint needs it. Header names are matched case-insensitively.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub method: String,
    pub host: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub status: u16,
    /// Empty for 202 and 405.
    pub body: String,
    pub allow: Option<&'static str>,
}

impl Response {
    fn json(status: u16, value: Value) -> Self {
        Self {
            status,
            body: value.to_string(),
            allow: None,
        }
    }
    fn empty(status: u16) -> Self {
        Self {
            status,
            body: String::new(),
            allow: None,
        }
    }
}

fn error(id: &Value, code: i64, message: &str, data: Option<Value>) -> Value {
    let mut err = json!({ "code": code, "message": message });
    if let Some(d) = data {
        err["data"] = d;
    }
    let mut out = json!({ "jsonrpc": "2.0", "error": err });
    if !id.is_null() {
        out["id"] = id.clone();
    }
    out
}

fn result(id: &Value, value: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": value })
}

/// Decodes the `=?base64?...?=` sentinel form of `Mcp-Name`; plain values pass unchanged.
fn decode_header_value(v: &str) -> Option<String> {
    match v
        .strip_prefix("=?base64?")
        .and_then(|r| r.strip_suffix("?="))
    {
        Some(b64) => base64_decode(b64).and_then(|b| String::from_utf8(b).ok()),
        None => Some(v.to_owned()),
    }
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = s.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut acc = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            acc |= val(c)? << (18 - 6 * i);
        }
        let n = chunk.len();
        if n < 2 {
            return None;
        }
        out.push((acc >> 16) as u8);
        if n > 2 {
            out.push((acc >> 8) as u8);
        }
        if n > 3 {
            out.push(acc as u8);
        }
    }
    Some(out)
}

/// An `Origin` is acceptable when absent or when it names the host the request was sent to.
fn origin_ok(req: &Request) -> bool {
    match req.header("origin") {
        None => true,
        Some(o) => {
            let host = o.split("://").nth(1).unwrap_or("").trim_end_matches('/');
            !req.host.is_empty() && host.eq_ignore_ascii_case(&req.host)
        }
    }
}

/// Answers one HTTP request to the MCP endpoint.
pub fn handle(req: &Request, answers: &Answers) -> Response {
    if !origin_ok(req) {
        return Response::json(403, error(&Value::Null, -32600, "Origin not allowed", None));
    }
    if !req.method.eq_ignore_ascii_case("POST") {
        // GET (a legacy stream) and DELETE (a legacy session end) are not offered.
        return Response {
            status: 405,
            body: String::new(),
            allow: Some("POST"),
        };
    }
    let msg: Value = match serde_json::from_str(&req.body) {
        Ok(v) => v,
        Err(_) => return Response::json(400, error(&Value::Null, -32700, "Parse error", None)),
    };
    let Some(obj) = msg.as_object() else {
        return Response::json(400, error(&Value::Null, -32600, "Invalid request", None));
    };
    if obj.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Response::json(400, error(&Value::Null, -32600, "Invalid request", None));
    }
    let Some(method) = obj.get("method").and_then(Value::as_str) else {
        // A JSON-RPC response from a client: never expected.
        return Response::json(400, error(&Value::Null, -32600, "Invalid request", None));
    };
    let id = obj.get("id").cloned();
    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));
    let body_version = params
        .get("_meta")
        .and_then(|m| m.get(META_VERSION))
        .and_then(Value::as_str)
        .map(str::to_owned);

    if method == "initialize" || body_version.is_none() {
        return legacy(req, method, id, &params, answers);
    }
    modern(
        req,
        method,
        id,
        &params,
        body_version.unwrap_or_default(),
        answers,
    )
}

fn modern(
    req: &Request,
    method: &str,
    id: Option<Value>,
    params: &Value,
    version: String,
    answers: &Answers,
) -> Response {
    let rid = id.clone().unwrap_or(Value::Null);
    let mismatch = |what: &str| {
        Response::json(
            400,
            error(&rid, -32020, &format!("Header mismatch: {what}"), None),
        )
    };
    match req.header("mcp-protocol-version") {
        Some(h) if h == version => {}
        _ => return mismatch("MCP-Protocol-Version does not match the body"),
    }
    if !MODERN.contains(&version.as_str()) {
        let supported: Vec<&str> = MODERN.iter().chain(LEGACY.iter()).copied().collect();
        return Response::json(
            400,
            error(
                &rid,
                -32022,
                "Unsupported protocol version",
                Some(json!({ "supported": supported, "requested": version })),
            ),
        );
    }
    let Some(id) = id else {
        // Notifications: this revision defines none over HTTP; accept and ignore.
        return Response::empty(202);
    };
    if req.header("mcp-method") != Some(method) {
        return mismatch("Mcp-Method does not match the body");
    }
    if method == "tools/call" {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match req.header("mcp-name").and_then(decode_header_value) {
            Some(h) if h == name => {}
            _ => return mismatch("Mcp-Name does not match the body"),
        }
    }
    let complete = |mut v: Value| {
        v["resultType"] = json!("complete");
        v
    };
    match method {
        "server/discover" => Response::json(
            200,
            result(
                &id,
                complete(json!({
                    "supportedVersions": MODERN,
                    "capabilities": { "tools": {} },
                    "_meta": { "io.modelcontextprotocol/serverInfo": answers.server },
                    "instructions": answers.instructions,
                    "ttlMs": TTL_MS,
                    "cacheScope": "public",
                })),
            ),
        ),
        "tools/list" => Response::json(
            200,
            result(
                &id,
                complete(
                    json!({ "tools": answers.tools, "ttlMs": TTL_MS, "cacheScope": "public" }),
                ),
            ),
        ),
        "tools/call" => match call(params, answers) {
            Ok(v) => Response::json(200, result(&id, complete(v))),
            Err(e) => Response::json(200, error(&id, -32602, &e, None)),
        },
        "ping" => Response::json(200, result(&id, complete(json!({})))),
        _ => Response::json(404, error(&id, -32601, "Method not found", None)),
    }
}

fn legacy(
    req: &Request,
    method: &str,
    id: Option<Value>,
    params: &Value,
    answers: &Answers,
) -> Response {
    // A legacy client names its version in the header after `initialize`; before 2025-06-18 there
    // was no header, which the transport allows us to read as 2025-03-26.
    if method != "initialize" {
        if let Some(h) = req.header("mcp-protocol-version") {
            if !LEGACY.contains(&h) {
                let supported: Vec<&str> = MODERN.iter().chain(LEGACY.iter()).copied().collect();
                let rid = id.unwrap_or(Value::Null);
                return Response::json(
                    400,
                    error(
                        &rid,
                        -32022,
                        "Unsupported protocol version",
                        Some(json!({ "supported": supported, "requested": h })),
                    ),
                );
            }
        }
    }
    let Some(id) = id else {
        return Response::empty(202); // notifications/initialized and friends
    };
    match method {
        "initialize" => {
            let asked = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("");
            let chosen = if LEGACY.contains(&asked) {
                asked
            } else {
                LEGACY[0]
            };
            Response::json(
                200,
                result(
                    &id,
                    json!({
                        "protocolVersion": chosen,
                        "capabilities": { "tools": { "listChanged": false } },
                        "serverInfo": answers.server,
                        "instructions": answers.instructions,
                    }),
                ),
            )
        }
        "tools/list" => Response::json(200, result(&id, json!({ "tools": answers.tools }))),
        "tools/call" => match call(params, answers) {
            Ok(v) => Response::json(200, result(&id, v)),
            Err(e) => Response::json(200, error(&id, -32602, &e, None)),
        },
        "ping" => Response::json(200, result(&id, json!({}))),
        _ => Response::json(200, error(&id, -32601, "Method not found", None)),
    }
}

/// Picks the prebuilt result of a tool call. A tool takes no argument or one enum argument.
fn call(params: &Value, answers: &Answers) -> Result<Value, String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or("tools/call needs a name")?;
    let by_arg = answers
        .results
        .get(name)
        .ok_or_else(|| format!("Unknown tool: {name}"))?;
    let args = params
        .get("arguments")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_else(Map::new);
    let key = match args.values().next() {
        None => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(_) => return Err("arguments must be strings".into()),
    };
    if args.len() > 1 {
        return Err("at most one argument".into());
    }
    by_arg.get(&key).cloned().ok_or_else(|| {
        format!(
            "No answer for {name}({key}); allowed: {:?}",
            by_arg.keys().collect::<Vec<_>>()
        )
    })
}

#[cfg(test)]
mod tests;
