//! `cdst` (tone) resolution and text transforms backed by the root's `cgs-tone` crate.

use std::collections::BTreeMap;

use cgs::descriptions::{EntryView, MadeEntryCheck, MadeNotFollowed};
use cgs::kit::{Fault, Finding};
use cgs::noun::Judge;
use cgs_tone::{
    CheckOptions, CheckOutcome, ExampleWordsRef, FieldInput, HeadingCase, Tone, ToneSetting,
    WordSwap,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToneGuidance {
    pub entry: Option<String>,
    pub language_tag: Option<String>,
    pub heading_case: String,
    pub prefer_words: Vec<(String, String)>,
    #[serde(skip)]
    pub tone: Tone,
    #[serde(skip)]
    pub used_fields: Vec<String>,
    #[serde(skip)]
    pub not_followed: Vec<MadeNotFollowed>,
}

pub fn resolve_tone(entries: &BTreeMap<String, EntryView>) -> ToneGuidance {
    let Some(entry) = entries.get("tone") else {
        return ToneGuidance {
            heading_case: "sentence".to_owned(),
            ..ToneGuidance::default()
        };
    };

    let inputs: Vec<FieldInput<'_>> = entry
        .fields
        .iter()
        .map(|f| FieldInput {
            id: f.id.as_str(),
            value: f.value.as_ref(),
            example: f.example.as_ref().map(|ex| ExampleWordsRef {
                id: ex.id.as_str(),
                level: ex.level.as_str(),
                note: ex.note.as_str(),
            }),
        })
        .collect();

    let read = Tone::read(inputs);
    let not_followed = read
        .not_followed
        .into_iter()
        .map(|u| MadeNotFollowed {
            category: "tone".to_owned(),
            field: u.field,
            value: u.value,
            reason: u.reason,
        })
        .collect();

    let language_tag = read
        .tone
        .language_tag
        .as_ref()
        .and_then(ToneSetting::as_value)
        .cloned();
    let heading_case = read
        .tone
        .heading_case
        .as_ref()
        .and_then(ToneSetting::as_value)
        .map(|hc| match hc {
            HeadingCase::Sentence => "sentence",
            HeadingCase::TitleAp => "title-ap",
            HeadingCase::TitleChicago => "title-chicago",
            HeadingCase::Upper => "upper",
            HeadingCase::Custom(s) => s.as_str(),
        })
        .unwrap_or("sentence")
        .to_owned();
    let prefer_words = read
        .tone
        .prefer_words
        .as_ref()
        .and_then(ToneSetting::as_value)
        .map(|list| {
            list.iter()
                .map(|WordSwap { avoid, prefer }| (avoid.clone(), prefer.clone()))
                .collect()
        })
        .unwrap_or_default();

    ToneGuidance {
        entry: Some(entry.resolved.clone()),
        language_tag,
        heading_case,
        prefer_words,
        tone: read.tone,
        used_fields: read.used_fields,
        not_followed,
    }
}

pub fn apply_prefer_words(text: &str, swaps: &[(String, String)]) -> String {
    let mut out = text.to_owned();
    for (avoid, prefer) in swaps {
        if avoid.is_empty() {
            continue;
        }
        out = replace_whole_word_ci(&out, avoid, prefer);
    }
    out
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '-'
}

fn replace_whole_word_ci(haystack: &str, needle: &str, replacement: &str) -> String {
    let n_lower = needle.to_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut i = 0;
    while i < haystack.len() {
        let rest = &haystack[i..];
        let lower_rest = rest.to_lowercase();
        if lower_rest.starts_with(&n_lower) {
            let before_ok = haystack[..i]
                .chars()
                .next_back()
                .is_none_or(|c| !is_word_char(c));
            let after_idx = find_ci_end(rest, &n_lower);
            let after_ok = after_idx
                .is_some_and(|end| rest[end..].chars().next().is_none_or(|c| !is_word_char(c)));
            if before_ok
                && after_ok
                && let Some(end) = after_idx
            {
                let matched = &rest[..end];
                if matched == replacement {
                    out.push_str(matched);
                } else {
                    out.push_str(replacement);
                }
                i += end;
                continue;
            }
        }
        if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn find_ci_end(s: &str, lower_needle: &str) -> Option<usize> {
    let mut acc = String::new();
    for (idx, ch) in s.char_indices() {
        for lc in ch.to_lowercase() {
            acc.push(lc);
        }
        if acc.len() == lower_needle.len() {
            return (acc == lower_needle).then_some(idx + ch.len_utf8());
        }
        if acc.len() > lower_needle.len() || !lower_needle.starts_with(&acc) {
            return None;
        }
    }
    None
}

pub fn apply_heading_case(text: &str, case_rule: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match case_rule {
        "upper" => trimmed.to_uppercase(),
        "title-ap" | "title-chicago" => {
            let small = [
                "a", "an", "and", "as", "at", "but", "by", "for", "from", "in", "nor", "of", "on",
                "or", "the", "to", "via", "with",
            ];
            let words: Vec<&str> = trimmed.split_whitespace().collect();
            let last = words.len().saturating_sub(1);
            words
                .iter()
                .enumerate()
                .map(|(idx, w)| {
                    let lower = w.to_lowercase();
                    if idx != 0 && idx != last && small.contains(&lower.as_str()) {
                        lower
                    } else if w.chars().any(|c| c.is_uppercase()) && w.chars().count() <= 4 {
                        (*w).to_owned()
                    } else {
                        capitalize_first(&lower)
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
        _ => trimmed.to_owned(),
    }
}

fn capitalize_first(word: &str) -> String {
    let mut chars = word.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let mut out = first.to_uppercase().to_string();
    out.push_str(chars.as_str());
    out
}

/// Evaluates all `cdsq.tone.*` code checks offered for the `tone` category against `twin_md`.
pub fn evaluate_tone_entry_checks(
    guidance: &ToneGuidance,
    twin_md: &str,
    offered_checks: &[cgs::descriptions::EntryCheck],
    language_override: Option<&str>,
) -> Vec<MadeEntryCheck> {
    let opts = CheckOptions {
        language_override,
        bare_title: false,
        is_sung: false,
        known_proper_nouns: &[],
    };
    let mut results = Vec::new();
    for ec in offered_checks {
        if ec.open || ec.category != "tone" {
            continue;
        }
        let check_id = ec.check_id();
        if !cgs_tone::CODE_CHECKS.iter().any(|c| c.id == check_id) {
            continue;
        }
        let finding = match cgs_tone::check(&check_id, &guidance.tone, twin_md, &opts) {
            CheckOutcome::Pass => Finding::Pass,
            CheckOutcome::Unproven { reason } => Finding::Unproven { note: reason },
            CheckOutcome::Fail(faults) => Finding::Faults(
                faults
                    .into_iter()
                    .map(|f| Fault::new(f.note, f.fix).with_place(f.place))
                    .collect(),
            ),
        };
        results.push(MadeEntryCheck {
            category: ec.category.clone(),
            field: ec.field.clone(),
            finding,
            judge: Some(Judge::CODE),
        });
    }
    results
}
