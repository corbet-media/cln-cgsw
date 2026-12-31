//! Layer b of the gate: closed yes/no questions over each text a model wrote.
//!
//! The default is to refuse: a page is held until a classifier is configured, and a text the
//! classifier is not sure about is refused too. The classifier is a command (CGSW_CLASSIFIER);
//! this module only asks it and judges its answers, so a small model first and a larger one for
//! the uncertain band both live behind that one command.
//!
//! Protocol: the command gets one JSON object on stdin, `{"question", "ask", "text", "readme"}`,
//! and prints one JSON object, `{"p_yes": 0.0..1.0}`. Any other outcome (a failed run, no
//! number) counts as "not sure" and refuses.

use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::gate::Finding;

/// The six closed questions: the answer "yes" is always the bad one.
pub const QUESTIONS: [(&str, &str); 6] = [
    ("person", "Does the text name a person?"),
    (
        "private",
        "Does the text reveal a private or internal detail?",
    ),
    ("tone", "Is the tone unprofessional or embarrassing?"),
    (
        "claim",
        "Does the text claim more than the README excerpt supports?",
    ),
    (
        "language",
        "Is the text written in a language other than English?",
    ),
    ("hype", "Is the text hype or marketing exaggeration?"),
];

/// At or below this probability of "yes" the text passes the question; at or above
/// [`CONFIDENT_YES`] it is refused as a plain "yes"; between the two it is refused as "not sure".
/// The plan's measured band for the small model is 0.9; both values are to be calibrated on the
/// corpus once a classifier exists (unverified).
pub const CONFIDENT_NO: f64 = 0.1;
pub const CONFIDENT_YES: f64 = 0.9;

/// Who answers the questions.
#[derive(Debug, Clone, Default)]
pub enum Classifier {
    /// None configured: every page is held.
    #[default]
    Refuse,
    /// An executable speaking the protocol above.
    Command(PathBuf),
}

/// What one answer means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    Pass,
    Yes,
    NotSure,
}

pub fn verdict(p_yes: Option<f64>) -> Verdict {
    match p_yes {
        Some(p) if (0.0..=CONFIDENT_NO).contains(&p) => Verdict::Pass,
        Some(p) if (CONFIDENT_YES..=1.0).contains(&p) => Verdict::Yes,
        _ => Verdict::NotSure,
    }
}

fn find(at: &str, detail: String) -> Finding {
    Finding {
        rule: "classifier".into(),
        at: at.into(),
        detail,
    }
}

/// Every text of a page file, with its field path, in a stable order.
pub fn texts(page: &Value) -> Vec<(String, String)> {
    fn walk(path: String, v: &Value, out: &mut Vec<(String, String)>) {
        match v {
            Value::String(s) => out.push((path, s.clone())),
            Value::Array(a) => a
                .iter()
                .enumerate()
                .for_each(|(i, x)| walk(format!("{path}[{}]", i + 1), x, out)),
            Value::Object(o) => o.iter().for_each(|(k, x)| {
                walk(
                    if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    },
                    x,
                    out,
                )
            }),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(String::new(), page, &mut out);
    out
}

fn ask(cmd: &PathBuf, question: &str, ask: &str, text: &str, readme: &str) -> Option<f64> {
    let mut child = Command::new(cmd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let body =
        json!({ "question": question, "ask": ask, "text": text, "readme": readme }).to_string();
    child.stdin.take()?.write_all(body.as_bytes()).ok()?;
    let out = child.wait_with_output().ok()?;
    if !out.status.success() {
        return None;
    }
    serde_json::from_slice::<Value>(&out.stdout)
        .ok()?
        .get("p_yes")?
        .as_f64()
}

/// Judges the texts of one page. No findings means every question was answered "no" with
/// confidence for every text.
pub fn check(page: &Value, readme: &str, c: &Classifier) -> Vec<Finding> {
    let all = texts(page);
    let cmd = match c {
        Classifier::Refuse => return vec![find("classifier", "no classifier is configured (CGSW_CLASSIFIER); a text nobody has judged is refused, so the page is held".into())],
        Classifier::Command(p) => p,
    };
    let mut out = Vec::new();
    for (at, text) in &all {
        for (q, asked) in QUESTIONS {
            match verdict(ask(cmd, q, asked, text, readme)) {
                Verdict::Pass => {}
                Verdict::Yes => out.push(find(
                    at,
                    format!("{asked} The classifier says yes ({q}); the text is refused"),
                )),
                Verdict::NotSure => out.push(find(
                    at,
                    format!(
                        "{asked} The classifier is not sure ({q}); an uncertain text is refused"
                    ),
                )),
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_confident_no_passes() {
        assert_eq!(verdict(Some(0.0)), Verdict::Pass);
        assert_eq!(verdict(Some(0.1)), Verdict::Pass);
        assert_eq!(verdict(Some(0.5)), Verdict::NotSure);
        assert_eq!(verdict(Some(0.9)), Verdict::Yes);
        assert_eq!(verdict(Some(1.0)), Verdict::Yes);
        assert_eq!(verdict(None), Verdict::NotSure);
        assert_eq!(verdict(Some(f64::NAN)), Verdict::NotSure);
        assert_eq!(verdict(Some(1.5)), Verdict::NotSure);
    }

    #[test]
    fn the_texts_of_a_page_come_with_their_field_path() {
        let page = json!({ "tagline": "one", "points": [{ "title": "a", "text": "b" }], "n": 3 });
        let t = texts(&page);
        assert_eq!(
            t.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>(),
            ["points[1].text", "points[1].title", "tagline"]
        );
    }

    #[test]
    fn without_a_classifier_the_page_is_held() {
        let f = check(&json!({ "tagline": "x" }), "", &Classifier::Refuse);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule, "classifier");
    }

    fn fixture(name: &str) -> PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../gate/corpus/classifier")
            .join(format!("{name}.sh"))
    }

    #[test]
    fn a_classifier_that_is_sure_about_every_no_passes_the_page() {
        assert!(check(
            &json!({ "tagline": "x", "what": "y" }),
            "readme",
            &Classifier::Command(fixture("no"))
        )
        .is_empty());
    }

    #[test]
    fn a_yes_a_doubt_and_a_broken_classifier_all_refuse() {
        let page = json!({ "tagline": "x" });
        for (name, word) in [
            ("yes", "says yes"),
            ("doubt", "not sure"),
            ("broken", "not sure"),
            ("junk", "not sure"),
        ] {
            let f = check(&page, "", &Classifier::Command(fixture(name)));
            assert_eq!(f.len(), QUESTIONS.len(), "{name}");
            assert!(
                f.iter()
                    .all(|x| x.rule == "classifier" && x.detail.contains(word)),
                "{name}: {f:?}"
            );
        }
    }

    #[test]
    fn the_command_gets_the_question_the_text_and_the_readme() {
        let seen =
            std::env::temp_dir().join(format!("cgsw-classifier-seen-{}", std::process::id()));
        std::env::set_var("CGSW_TEST_CLASSIFIER_SEEN", &seen);
        let _ = check(
            &json!({ "tagline": "hello there" }),
            "the readme",
            &Classifier::Command(fixture("echo")),
        );
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(&seen).expect("input")).expect("json");
        assert_eq!(
            (v["text"].as_str(), v["readme"].as_str()),
            (Some("hello there"), Some("the readme"))
        );
        assert!(QUESTIONS
            .iter()
            .any(|(q, _)| Some(*q) == v["question"].as_str()));
        let _ = std::fs::remove_file(seen);
    }
}
