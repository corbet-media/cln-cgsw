//! The page check of the kitchen, `cwbq`: it looks at a built folder for faults in a real browser
//! and with `leak-scan` and `gitleaks`, and holds it against a design when it is given one.
//!
//! It is called as a program and never linked, so building this repository needs no source beyond
//! what its `Cargo.lock` already names.

use serde::Deserialize;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::gate::Finding;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Passed,
    Failed,
    /// Somebody could have looked and did not: a missing tool, something that cannot be read.
    Unproven,
    /// Nobody can look yet. Said, and never a reason to stop.
    Unmeasured,
}

/// One entry of the report, as far as it is read here.
#[derive(Debug, Clone, Deserialize)]
pub struct Check {
    pub id: String,
    pub state: State,
    /// `code`, `model` or `person`.
    pub who: String,
    pub page: Option<String>,
    pub width: Option<u32>,
    pub wanted: Option<Value>,
    pub seen: Option<Value>,
    #[serde(rename = "where")]
    pub place: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Report {
    pub contract: u32,
    pub checks: Vec<Check>,
}

/// `CGSW_CWBQ`, else `cwbq` on the PATH.
pub fn program() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("CGSW_CWBQ") {
        return Some(named.into());
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join("cwbq"))
        .find(|p| p.is_file())
}

/// Runs `cwbq check` on a folder. An error means there is no verdict at all.
pub fn run(
    program: &Path,
    dir: &Path,
    patterns: Option<&Path>,
    design: Option<&Value>,
) -> Result<Report, String> {
    let mut command = Command::new(program);
    command.arg("check").arg(dir).arg("--json");
    // The host answers this address itself, so no file of the folder stands for it. Whoever
    // publishes the folder has to say the same to `cwbq` (the option is in 0.1.1).
    command.args(["--served", "/mcp"]);
    if design.is_some() {
        command.args(["--design", "-"]);
    }
    if let Some(patterns) = patterns {
        command.env("CWBQ_LEAK_PATTERNS", patterns);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{} could not be started: {e}", program.display()))?;
    if let (Some(mut stdin), Some(design)) = (child.stdin.take(), design) {
        // A program that ends before reading says why on standard error.
        let _ = stdin.write_all(design.to_string().as_bytes());
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("cwbq did not end: {e}"))?;
    // 0 passed, 1 failed, 3 unproven: each comes with a report.
    if !matches!(out.status.code(), Some(0 | 1 | 3)) {
        return Err(format!(
            "cwbq could not check the folder (exit {:?}): {}",
            out.status.code(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    let report: Report = serde_json::from_slice(&out.stdout)
        .map_err(|e| format!("the report of cwbq cannot be read: {e}"))?;
    if report.contract != 1 {
        return Err(format!(
            "the report of cwbq has contract {}, not 1",
            report.contract
        ));
    }
    Ok(report)
}

/// The rule id the gate has always used for this check of `cwbq`.
fn rule(id: &str) -> &str {
    match id {
        "cwbq.a11y" => "axe",
        "cwbq.page" => "render",
        _ => id.strip_prefix("cwbq.").unwrap_or("design"),
    }
}

fn text(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

fn failed(check: &Check) -> Finding {
    let at = match (&check.page, check.width) {
        (Some(page), Some(width)) => format!("{page} at {width}px"),
        (Some(page), None) => page.clone(),
        _ => check.place.clone().unwrap_or_else(|| "output".into()),
    };
    let mut detail = check.reason.clone().unwrap_or_default();
    if rule(&check.id) == "design" {
        detail = format!("{}: {detail}", check.id);
    }
    if let Some(wanted) = &check.wanted {
        detail.push_str(&format!("; wanted {}", text(wanted)));
    }
    if let Some(seen) = &check.seen {
        detail.push_str(&format!("; seen {}", text(seen)));
    }
    if let Some(place) = check.place.as_ref().filter(|p| **p != at) {
        detail.push_str(&format!("; where {place}"));
    }
    Finding {
        rule: rule(&check.id).into(),
        at,
        detail,
    }
}

/// The report as the gate's findings: what failed (`rule` as above), and what is open and so
/// never passes (`scanner` when a tool did not do its part, `unproven` when the page could not
/// be read; `at` is then the id of the check).
pub fn findings(report: &Report) -> Vec<Finding> {
    let mut out: Vec<Finding> = report
        .checks
        .iter()
        // `cgsw` often has no design to hand over; then there is nothing to compare with.
        .filter(|c| c.id != "cwbq.design")
        .filter_map(|c| match c.state {
            State::Passed | State::Unmeasured => None,
            State::Failed => Some(failed(c)),
            State::Unproven => Some(Finding {
                rule: if c.who == "code" {
                    "scanner"
                } else {
                    "unproven"
                }
                .into(),
                at: c.id.clone(),
                detail: c.reason.clone().unwrap_or_else(|| "nobody looked".into()),
            }),
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn report(checks: Value) -> Report {
        serde_json::from_value(json!({ "contract": 1, "checks": checks })).expect("report")
    }

    #[test]
    fn what_failed_and_what_is_open_keep_the_gates_rule_names() {
        let found = findings(&report(json!([
            { "id": "cwbq.a11y", "state": "failed", "who": "code", "page": "index.html", "width": 360,
              "reason": "axe-core finds a violation", "seen": "region" },
            { "id": "cwbq.leak", "state": "failed", "who": "code", "reason": "a private string is in the folder",
              "where": "index.html:3: host" },
            { "id": "cdsq.web.content-width", "state": "failed", "who": "code", "reason": "it is wider",
              "wanted": 720, "seen": 900 },
            { "id": "cwbq.secret", "state": "unproven", "who": "code", "reason": "gitleaks is not installed" },
            { "id": "cdsq.look.ink", "state": "unproven", "who": "model", "reason": "text lies on a picture" },
            { "id": "cdsq.web.whole.web.vitals", "state": "unmeasured", "who": "code", "reason": "not built" },
            { "id": "cwbq.overflow", "state": "passed", "who": "code" }
        ])));
        let seen: Vec<(&str, &str, &str)> = found
            .iter()
            .map(|f| (f.rule.as_str(), f.at.as_str(), f.layer()))
            .collect();
        assert_eq!(
            seen,
            [
                ("axe", "index.html at 360px", "c"),
                ("design", "output", "c"),
                ("leak", "index.html:3: host", "a"),
                ("scanner", "cwbq.secret", "a"),
                ("unproven", "cdsq.look.ink", "c"),
            ]
        );
        assert_eq!(
            found[1].detail,
            "cdsq.web.content-width: it is wider; wanted 720; seen 900"
        );
    }

    #[test]
    fn a_missing_design_does_not_count() {
        let found = findings(&report(json!([
            { "id": "cwbq.design", "state": "unproven", "who": "code", "reason": "no design was given" },
            { "id": "cwbq.link", "state": "failed", "who": "code", "page": "index.html", "seen": "/gone" }
        ])));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].detail.ends_with("seen /gone"));
    }

    #[test]
    fn a_run_without_a_report_is_no_verdict() {
        let none = run(Path::new("/nonexistent/cwbq"), Path::new("."), None, None);
        assert!(none.unwrap_err().contains("could not be started"));
        // `false` ends with 1, which means "failed" and must bring a report.
        let empty = run(Path::new("false"), Path::new("."), None, None);
        assert!(empty.unwrap_err().contains("cannot be read"));
    }
}
