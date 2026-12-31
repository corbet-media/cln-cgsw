use super::*;

fn answers() -> Answers {
    let mut results = BTreeMap::new();
    results.insert(
        "what".to_owned(),
        BTreeMap::from([(
            String::new(),
            json!({ "content": [{ "type": "text", "text": "A module set." }] }),
        )]),
    );
    results.insert(
        "facts".to_owned(),
        BTreeMap::from([(
            "nixdemo".to_owned(),
            json!({ "content": [{ "type": "text", "text": "facts of nixdemo" }] }),
        )]),
    );
    Answers {
        server: ServerInfo {
            name: "nixdemo".into(),
            title: "nixdemo".into(),
            version: "test".into(),
        },
        instructions: "Ask what, then apply.".into(),
        tools: vec![
            json!({ "name": "what", "description": "What it is", "inputSchema": { "type": "object" } }),
        ],
        results,
    }
}

fn modern(method: &str, name: Option<&str>, body: Value) -> Request {
    let mut headers = vec![
        ("MCP-Protocol-Version".to_owned(), "2026-07-28".to_owned()),
        ("Mcp-Method".to_owned(), method.to_owned()),
    ];
    if let Some(n) = name {
        headers.push(("Mcp-Name".to_owned(), n.to_owned()));
    }
    Request {
        method: "POST".into(),
        host: "nixdemo.example.org".into(),
        headers,
        body: body.to_string(),
    }
}

fn meta() -> Value {
    json!({ "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "t", "version": "1" },
            "io.modelcontextprotocol/clientCapabilities": {} })
}

fn body(r: &Response) -> Value {
    serde_json::from_str(&r.body).unwrap()
}

#[test]
fn a_modern_client_discovers_the_server_and_its_version() {
    let r = handle(
        &modern(
            "server/discover",
            None,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": { "_meta": meta() } }),
        ),
        &answers(),
    );
    assert_eq!(r.status, 200);
    let b = body(&r);
    assert_eq!(b["result"]["supportedVersions"], json!(["2026-07-28"]));
    assert_eq!(b["result"]["resultType"], "complete");
    // Required by the 2026-07-28 DiscoverResult (found by the rmcp client experiment).
    assert_eq!(b["result"]["ttlMs"], 3_600_000);
    assert_eq!(b["result"]["cacheScope"], "public");
    assert_eq!(
        b["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "nixdemo"
    );
}

#[test]
fn a_modern_client_lists_and_calls_a_tool() {
    let a = answers();
    let r = handle(
        &modern(
            "tools/list",
            None,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": { "_meta": meta() } }),
        ),
        &a,
    );
    assert_eq!(body(&r)["result"]["tools"][0]["name"], "what");
    let r = handle(
        &modern(
            "tools/call",
            Some("what"),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "what", "arguments": {}, "_meta": meta() } }),
        ),
        &a,
    );
    assert_eq!(r.status, 200);
    assert_eq!(body(&r)["result"]["content"][0]["text"], "A module set.");
}

#[test]
fn a_tool_with_an_enum_argument_answers_per_value() {
    let r = handle(
        &modern(
            "tools/call",
            Some("facts"),
            json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "facts", "arguments": { "project": "nixdemo" }, "_meta": meta() } }),
        ),
        &answers(),
    );
    assert_eq!(body(&r)["result"]["content"][0]["text"], "facts of nixdemo");
}

#[test]
fn a_header_that_differs_from_the_body_is_refused_with_header_mismatch() {
    let r = handle(
        &modern(
            "tools/call",
            Some("other"),
            json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "what", "_meta": meta() } }),
        ),
        &answers(),
    );
    assert_eq!(r.status, 400);
    assert_eq!(body(&r)["error"]["code"], -32020);
}

#[test]
fn a_base64_encoded_name_header_is_decoded_before_comparing() {
    // "what" in base64 is d2hhdA==
    let r = handle(
        &modern(
            "tools/call",
            Some("=?base64?d2hhdA==?="),
            json!({ "jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": { "name": "what", "_meta": meta() } }),
        ),
        &answers(),
    );
    assert_eq!(r.status, 200);
}

#[test]
fn an_unknown_modern_version_is_refused_with_the_supported_list() {
    let mut req = modern(
        "tools/list",
        None,
        json!({ "jsonrpc": "2.0", "id": 7, "method": "tools/list", "params": { "_meta": { "io.modelcontextprotocol/protocolVersion": "1900-01-01" } } }),
    );
    req.headers[0].1 = "1900-01-01".into();
    let r = handle(&req, &answers());
    assert_eq!(r.status, 400);
    assert_eq!(body(&r)["error"]["code"], -32022);
    assert_eq!(body(&r)["error"]["data"]["supported"][0], "2026-07-28");
}

#[test]
fn an_unknown_modern_method_is_404_with_method_not_found() {
    let r = handle(
        &modern(
            "prompts/list",
            None,
            json!({ "jsonrpc": "2.0", "id": 8, "method": "prompts/list", "params": { "_meta": meta() } }),
        ),
        &answers(),
    );
    assert_eq!(r.status, 404);
    assert_eq!(body(&r)["error"]["code"], -32601);
}

#[test]
fn get_and_delete_are_405() {
    let mut req = modern("tools/list", None, json!({}));
    req.method = "GET".into();
    assert_eq!(handle(&req, &answers()).status, 405);
    req.method = "DELETE".into();
    assert_eq!(handle(&req, &answers()).status, 405);
}

#[test]
fn a_foreign_origin_is_403_and_the_own_host_passes() {
    let mut req = modern(
        "tools/list",
        None,
        json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/list", "params": { "_meta": meta() } }),
    );
    req.headers
        .push(("Origin".into(), "https://evil.example".into()));
    assert_eq!(handle(&req, &answers()).status, 403);
    req.headers.pop();
    req.headers
        .push(("Origin".into(), "https://nixdemo.example.org".into()));
    assert_eq!(handle(&req, &answers()).status, 200);
}

#[test]
fn a_legacy_client_initializes_without_a_session_and_then_calls() {
    let a = answers();
    let init = Request {
        method: "POST".into(),
        host: "h".into(),
        headers: vec![],
        body: json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "old", "version": "1" } } }).to_string(),
    };
    let r = handle(&init, &a);
    assert_eq!(r.status, 200);
    assert_eq!(body(&r)["result"]["protocolVersion"], "2025-06-18");
    let note = Request {
        body: json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
        ..init.clone()
    };
    assert_eq!(handle(&note, &a).status, 202);
    let call = Request {
        headers: vec![("mcp-protocol-version".into(), "2025-06-18".into())],
        body: json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "what", "arguments": {} } }).to_string(),
        ..init
    };
    assert_eq!(
        body(&handle(&call, &a))["result"]["content"][0]["text"],
        "A module set."
    );
}

#[test]
fn a_legacy_initialize_with_an_unknown_version_gets_our_newest_legacy_version() {
    let init = Request { method: "POST".into(), headers: vec![], host: "h".into(),
        body: json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2024-11-05" } }).to_string() };
    assert_eq!(
        body(&handle(&init, &answers()))["result"]["protocolVersion"],
        "2025-11-25"
    );
}

#[test]
fn garbage_is_a_parse_error() {
    let req = Request {
        method: "POST".into(),
        body: "{nope".into(),
        ..Default::default()
    };
    assert_eq!(body(&handle(&req, &answers()))["error"]["code"], -32700);
}
