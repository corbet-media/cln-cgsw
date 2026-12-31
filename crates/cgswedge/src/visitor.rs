//! Who asked for what, without cookies and without personal data.
//!
//! The serving Worker turns each request into one [`CounterEvent`]: the project, the output form,
//! the class of the visitor (from the user agent, which is then dropped), and for MCP the tool.
//! No address, no user-agent string and no identifier leaves the edge. Events are summed into
//! OTLP counters ([`otlp_sums`]) whose names the collector has registered.

use serde::Serialize;
use std::collections::BTreeMap;

/// The class of a visitor, read from the user agent alone. User agents can be spoofed: the
/// classes measure interest, not identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum VisitorClass {
    /// A named AI crawler that collects for training or an index.
    Aicrawler,
    /// An AI assistant fetching on behalf of a user right now.
    Aiagent,
    Search,
    /// A client speaking MCP (any POST to `/mcp`).
    Mcp,
    Person,
    Other,
}

const AI_CRAWLERS: &[&str] = &[
    "gptbot",
    "claudebot",
    "ccbot",
    "perplexitybot",
    "bytespider",
    "amazonbot",
    "meta-externalagent",
    "applebot-extended",
    "google-extended",
    "anthropic-ai",
    "cohere-ai",
    "diffbot",
    "omgili",
];
const AI_AGENTS: &[&str] = &[
    "chatgpt-user",
    "oai-searchbot",
    "claude-user",
    "claude-searchbot",
    "perplexity-user",
    "mistralai-user",
    "duckassistbot",
];
const SEARCH: &[&str] = &[
    "googlebot",
    "bingbot",
    "duckduckbot",
    "yandexbot",
    "baiduspider",
    "applebot",
    "slurp",
    "qwantbot",
    "seznambot",
];

/// Classifies one request. `mcp` is true for requests to the MCP endpoint.
pub fn classify(user_agent: &str, mcp: bool) -> VisitorClass {
    let ua = user_agent.to_ascii_lowercase();
    let has = |list: &[&str]| list.iter().any(|n| ua.contains(n));
    if has(AI_AGENTS) {
        VisitorClass::Aiagent
    } else if has(AI_CRAWLERS) {
        VisitorClass::Aicrawler
    } else if mcp {
        VisitorClass::Mcp
    } else if has(SEARCH) {
        VisitorClass::Search
    } else if ua.contains("mozilla/")
        && !ua.contains("bot")
        && !ua.contains("crawl")
        && !ua.contains("spider")
    {
        VisitorClass::Person
    } else {
        VisitorClass::Other
    }
}

/// The output form a request asked for, from its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Output {
    Html,
    Md,
    Json,
    Llms,
    Mcp,
    /// The preview card (`/card.png`).
    Card,
    Asset,
}

pub fn output_of(path: &str) -> Output {
    if path == "/mcp" || path.starts_with("/mcp/") {
        Output::Mcp
    } else if path == "/card.png" {
        Output::Card
    } else if path.ends_with("llms.txt") || path.ends_with("llms-full.txt") {
        Output::Llms
    } else if path.ends_with(".md") {
        Output::Md
    } else if path.ends_with(".json") {
        Output::Json
    } else if path.ends_with('/') || path.ends_with(".html") {
        Output::Html
    } else {
        Output::Asset
    }
}

/// One counted request. This is the whole data shape: nothing else is kept.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct CounterEvent {
    pub project: String,
    pub output: Output,
    pub visitor: VisitorClass,
    /// The MCP tool called, for `tools/call` only.
    pub tool: Option<String>,
}

/// The metric names (each must be registered with the collector before anything is sent to it).
pub const METRIC_REQUESTS: &str = "pages.requests";
pub const METRIC_MCP_CALLS: &str = "pages.mcp.calls";
/// Refusals of the gate per layer and reason, counted per build, not per request.
pub const METRIC_GATE_REFUSALS: &str = "pages.gate.refusals";

/// The OTLP/JSON body for ONE request: a delta of one over a one millisecond window starting at
/// `now_ms`. The Worker sends it from `waitUntil`; it holds the event's fields and nothing else.
pub fn otlp_request(event: &CounterEvent, now_ms: u64) -> String {
    let start = now_ms.saturating_mul(1_000_000);
    otlp_sums(std::slice::from_ref(event), start, start + 1_000_000).to_string()
}

/// The relay address as the Worker may use it: only `https`, because the request carries a bearer
/// token. Anything else (unset, empty, plain `http`) means nothing is sent.
pub fn otlp_target(url: Option<&str>) -> Option<&str> {
    url.map(str::trim)
        .filter(|u| u.starts_with("https://") && u.len() > "https://".len())
}

/// The gate's refusals of one build as an OTLP/JSON delta counter: `(layer, reason)` to count.
pub fn otlp_refusals(
    counts: &BTreeMap<(String, String), u64>,
    start_ns: u64,
    end_ns: u64,
) -> serde_json::Value {
    let attr = |k: &str, v: &str| serde_json::json!({ "key": k, "value": { "stringValue": v } });
    let points: Vec<_> = counts
        .iter()
        .map(|((layer, reason), n)| serde_json::json!({
            "attributes": [attr("gate.layer", layer), attr("gate.reason", reason)],
            "startTimeUnixNano": start_ns.to_string(), "timeUnixNano": end_ns.to_string(), "asInt": n.to_string() }))
        .collect();
    serde_json::json!({ "resourceMetrics": [{
        "resource": { "attributes": [attr("service.name", "pages")] },
        "scopeMetrics": [{ "scope": { "name": "cgsw" }, "metrics": [{
            "name": METRIC_GATE_REFUSALS, "unit": "{refusal}",
            "sum": { "aggregationTemporality": 1, "isMonotonic": true, "dataPoints": points } }] }] }] })
}

/// Sums events into OTLP/JSON delta counters (one `resourceMetrics` request body).
pub fn otlp_sums(events: &[CounterEvent], start_ns: u64, end_ns: u64) -> serde_json::Value {
    let mut requests: BTreeMap<(String, Output, VisitorClass), u64> = BTreeMap::new();
    let mut calls: BTreeMap<(String, String, VisitorClass), u64> = BTreeMap::new();
    for e in events {
        *requests
            .entry((e.project.clone(), e.output, e.visitor))
            .or_default() += 1;
        if let Some(t) = &e.tool {
            *calls
                .entry((e.project.clone(), t.clone(), e.visitor))
                .or_default() += 1;
        }
    }
    let attr = |k: &str, v: String| serde_json::json!({ "key": k, "value": { "stringValue": v } });
    fn label<T: Serialize>(v: &T) -> String {
        serde_json::to_value(v)
            .ok()
            .and_then(|x| x.as_str().map(str::to_owned))
            .unwrap_or_default()
    }
    let point = |attrs: Vec<serde_json::Value>, n: u64| {
        serde_json::json!({
        "attributes": attrs, "startTimeUnixNano": start_ns.to_string(), "timeUnixNano": end_ns.to_string(), "asInt": n.to_string() })
    };
    let req_points: Vec<_> = requests
        .into_iter()
        .map(|((p, o, v), n)| {
            point(
                vec![
                    attr("page.project", p),
                    attr("page.output", label(&o)),
                    attr("visitor.class", label(&v)),
                ],
                n,
            )
        })
        .collect();
    let call_points: Vec<_> = calls
        .into_iter()
        .map(|((p, t, v), n)| {
            point(
                vec![
                    attr("page.project", p),
                    attr("mcp.tool", t),
                    attr("visitor.class", label(&v)),
                ],
                n,
            )
        })
        .collect();
    let sum = |name: &str, points: Vec<serde_json::Value>| {
        serde_json::json!({
        "name": name, "unit": "{request}",
        "sum": { "aggregationTemporality": 1, "isMonotonic": true, "dataPoints": points } })
    };
    serde_json::json!({ "resourceMetrics": [{
        "resource": { "attributes": [attr("service.name", "pages".into())] },
        "scopeMetrics": [{ "scope": { "name": "cgswedge" },
            "metrics": [sum(METRIC_REQUESTS, req_points), sum(METRIC_MCP_CALLS, call_points)] }] }] })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_ai_crawlers_agents_search_engines_and_people_are_told_apart() {
        assert_eq!(
            classify(
                "Mozilla/5.0 AppleWebKit/537.36 (KHTML, like Gecko; compatible; GPTBot/1.2)",
                false
            ),
            VisitorClass::Aicrawler
        );
        assert_eq!(
            classify("Mozilla/5.0 (compatible; ChatGPT-User/1.0)", false),
            VisitorClass::Aiagent
        );
        assert_eq!(classify("Claude-User/1.0", false), VisitorClass::Aiagent);
        assert_eq!(
            classify("Mozilla/5.0 (compatible; Googlebot/2.1)", false),
            VisitorClass::Search
        );
        assert_eq!(
            classify(
                "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
                false
            ),
            VisitorClass::Person
        );
        assert_eq!(classify("claude-code/2.1", true), VisitorClass::Mcp);
        assert_eq!(classify("curl/8.9", false), VisitorClass::Other);
    }

    #[test]
    fn the_output_form_comes_from_the_path() {
        assert_eq!(output_of("/"), Output::Html);
        assert_eq!(output_of("/index.md"), Output::Md);
        assert_eq!(output_of("/project.json"), Output::Json);
        assert_eq!(output_of("/llms.txt"), Output::Llms);
        assert_eq!(output_of("/card.png"), Output::Card);
        assert_eq!(output_of("/mcp"), Output::Mcp);
        assert_eq!(output_of("/assets/base.css"), Output::Asset);
    }

    #[test]
    fn one_request_is_one_small_body_without_user_agent_or_address() {
        let e = CounterEvent {
            project: "nixdemo".into(),
            output: Output::Md,
            visitor: VisitorClass::Aiagent,
            tool: None,
        };
        let v: serde_json::Value =
            serde_json::from_str(&otlp_request(&e, 1_700_000_000_000)).expect("json");
        let p = &v["resourceMetrics"][0]["scopeMetrics"][0]["metrics"][0]["sum"]["dataPoints"][0];
        assert_eq!(
            (
                p["asInt"].as_str(),
                p["startTimeUnixNano"].as_str(),
                p["timeUnixNano"].as_str()
            ),
            (
                Some("1"),
                Some("1700000000000000000"),
                Some("1700000000001000000")
            )
        );
        let text = v.to_string();
        for word in ["agent", "address", "user-agent", "ip"] {
            assert!(!text.contains(&format!("\"{word}\"")), "{word}");
        }
        assert!(text.contains("\"visitor.class\"") && text.contains("\"aiagent\""));
    }

    #[test]
    fn the_relay_is_used_only_over_https() {
        assert_eq!(
            otlp_target(Some("https://relay.example/v1/metrics")),
            Some("https://relay.example/v1/metrics")
        );
        assert_eq!(
            otlp_target(Some(" https://relay.example ")),
            Some("https://relay.example")
        );
        for bad in [
            None,
            Some(""),
            Some("http://relay.example"),
            Some("https://"),
            Some("relay.example"),
        ] {
            assert_eq!(otlp_target(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn gate_refusals_become_one_counter_with_layer_and_reason() {
        let counts = BTreeMap::from([
            (("c".to_owned(), "axe".to_owned()), 3),
            (("a".to_owned(), "leak".to_owned()), 1),
        ]);
        let body = otlp_refusals(&counts, 1, 2);
        let m = &body["resourceMetrics"][0]["scopeMetrics"][0]["metrics"][0];
        assert_eq!(m["name"], METRIC_GATE_REFUSALS);
        let points = m["sum"]["dataPoints"].as_array().expect("points");
        assert_eq!(points.len(), 2);
        assert_eq!(points[0]["attributes"][0]["value"]["stringValue"], "a");
        assert_eq!(points[1]["asInt"], "3");
        assert_eq!(
            otlp_refusals(&BTreeMap::new(), 1, 2)["resourceMetrics"][0]["scopeMetrics"][0]
                ["metrics"][0]["sum"]["dataPoints"]
                .as_array()
                .map(Vec::len),
            Some(0)
        );
    }

    #[test]
    fn events_sum_into_two_otlp_counters_without_any_personal_field() {
        let e = |tool: Option<&str>| CounterEvent {
            project: "nixdemo".into(),
            output: Output::Mcp,
            visitor: VisitorClass::Mcp,
            tool: tool.map(Into::into),
        };
        let body = otlp_sums(&[e(Some("what")), e(Some("what")), e(None)], 1, 2);
        let metrics = &body["resourceMetrics"][0]["scopeMetrics"][0]["metrics"];
        assert_eq!(metrics[0]["name"], METRIC_REQUESTS);
        assert_eq!(metrics[0]["sum"]["dataPoints"][0]["asInt"], "3");
        assert_eq!(metrics[1]["sum"]["dataPoints"][0]["asInt"], "2");
        let text = body.to_string();
        assert!(!text.contains("user") && !text.contains("ip"));
    }
}
