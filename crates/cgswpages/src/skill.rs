//! The skill for the low model, generated per meta-design: fixed steps, the rules table from the
//! fields the meta's sections need, and pointers to the design's context and exemplar. It carries
//! no tone or example of its own.

use crate::gate::{form_fields, FORBID};
use crate::model::{Catalogue, Field, Meta, Source};

fn rule_text(f: &Field) -> String {
    if let Some(n) = f.items {
        let parts: Vec<String> = f
            .item
            .iter()
            .map(|(k, r)| {
                let mut s = format!("`{k}` {}-{}", r.min.unwrap_or(0), r.max.unwrap_or(0));
                if r.verbatim.is_some() {
                    s.push_str(", copied VERBATIM from README.md (words of one sentence, no markdown symbols)");
                }
                s
            })
            .collect();
        return format!(
            "a list of exactly {n} items, each with {}",
            parts.join("; ")
        );
    }
    if !f.options.is_empty() {
        return format!(
            "exactly one of: {}",
            f.options
                .iter()
                .map(|o| format!("`{o}`"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let mut s = format!(
        "{} to {} characters",
        f.min.unwrap_or(0),
        f.max.unwrap_or(0)
    );
    if f.no_name {
        s.push_str("; do not name the project");
    }
    if f.code_verbatim {
        s.push_str("; every `code` span must occur verbatim in README.md or derived.json");
    }
    s
}

/// The skill text for one meta-design. `check` is the command line that judges a page file.
pub fn skill(
    cat: &Catalogue,
    meta: &Meta,
    tone_forbid: &[String],
    context_path: &str,
    exemplar_path: &str,
    check: &str,
) -> String {
    let mut rows = String::new();
    for name in form_fields(cat, meta) {
        if let Some(f) = cat.fields.get(&name) {
            let who = if f.source == Source::Decide {
                "decide"
            } else {
                "write"
            };
            let only = if f.mcp_only {
                " (only for AI agents, not shown on the page)"
            } else {
                ""
            };
            rows.push_str(&format!(
                "| `{name}` | {who} | {} | {}{only} |\n",
                rule_text(f),
                f.help
            ));
        }
    }
    format!(
        "---\nname: {meta}fill\ndescription: Fill or update the page file of one project for the {meta} pages. You write ONE file, page.yaml; facts are read by machine.\n---\n\n\
# Fill a page of the {meta} pages\n\n\
You write only `page.yaml`. The facts are in `derived.json` (read by machine; never change or contradict them).\n\n\
## Create\n\n\
1. Read `{context_path}` (what these pages are for, the reader, the tone).\n\
2. Read `{exemplar_path}` (a finished page file that hits the spot) and its note.\n\
3. Read `README.md` completely, then `derived.json`.\n\
4. Write `page.yaml` with exactly these fields, in block YAML (one `key: value` per line; lists with `- ` and indented keys):\n\n\
| Field | You | Rule | What |\n|---|---|---|---|\n{rows}\n\
5. Every statement must be stated in `README.md` or `derived.json`. No numbers, versions, links or project names from anywhere else. \
No forbidden words ({forbid}). No exclamation marks, no emoji. English.\n\
6. Run `{check}`.\n\
7. If it prints lines starting `REFUSED:`, fix only what they name and run it again. At most five rounds; if it still refuses, stop and report the last lines.\n\
8. When it prints `OK`, stop. Report how many times you ran the check and every `REFUSED` line you saw.\n\n\
## Update\n\n\
You get the current `page.yaml` and a DIFF of the project.\n\n\
1. Read the DIFF, `README.md`, `derived.json`, `page.yaml`.\n\
2. Change only the fields the DIFF makes false or incomplete; leave every other field exactly as it is.\n\
3. If an `evidence` phrase no longer occurs in `README.md`, rewrite that item.\n\
4. Run the check as in steps 6 to 8.\n",
        meta = meta.name,
        forbid = FORBID.iter().map(|s| s.to_string()).chain(tone_forbid.iter().cloned()).collect::<Vec<_>>().join(", ")
    )
}
