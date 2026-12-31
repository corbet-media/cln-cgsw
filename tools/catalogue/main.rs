#![forbid(unsafe_code)]

//! Default `catalogue` tool binary (`cgsw-catalogue`) implementing the root subprocess port:
//! - `facts`
//! - `build --plan <plan.json> --out <dir>`

use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};

use cgs::{Refusal, Result};
use cgswgen::assets;
use cgswgen::design_files;
use cgswgen::plan::WebPagePlan;
use cgswgen::render;
use serde_json::json;

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn cmd_facts() -> i32 {
    let sections: Vec<String> = assets::catalogue_section_names().into_iter().collect();
    let payload = json!({
        "name": "catalogue",
        "version": env!("CARGO_PKG_VERSION"),
        "provides": ["facts", "build"],
        "formats": ["text/html", "text/markdown", "image/png", "application/json"],
        "sections": sections,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&payload).unwrap_or_default()
    );
    0
}

fn flag_value(args: &[String], flag: &str) -> Result<String> {
    let pos = args
        .iter()
        .position(|a| a == flag)
        .ok_or_else(|| Refusal::invalid(format!("missing flag {flag}")))?;
    args.get(pos + 1)
        .cloned()
        .ok_or_else(|| Refusal::invalid(format!("missing value for {flag}")))
}

fn reject_symlink(path: &Path) -> Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => Err(Refusal::conflict(format!(
            "{}: symbolic link is not allowed",
            path.display()
        ))),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Refusal::unavailable(format!("{}: {e}", path.display()))),
    }
}

fn ensure_dir_no_symlink(dir: &Path) -> Result<()> {
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        reject_symlink(parent)?;
    }
    reject_symlink(dir)?;
    std::fs::create_dir_all(dir)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", dir.display())))
}

fn write_atomic(dir: &Path, rel: &str, bytes: &[u8]) -> Result<()> {
    if rel.is_empty()
        || rel.starts_with('/')
        || rel.contains('\\')
        || rel
            .split('/')
            .any(|s| s.is_empty() || s == ".." || s == ".")
    {
        return Err(Refusal::invalid(format!("invalid output path {rel:?}")));
    }
    let target = dir.join(rel);
    if let Some(parent) = target.parent() {
        ensure_dir_no_symlink(parent)?;
    }
    reject_symlink(&target)?;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = target.with_file_name(format!(".tmp.{}.{}.part", std::process::id(), seq));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", tmp.display())))?;
    f.write_all(bytes)
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", tmp.display())))?;
    f.sync_all()
        .map_err(|e| Refusal::unavailable(format!("{}: {e}", tmp.display())))?;
    drop(f);
    std::fs::rename(&tmp, &target).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        Refusal::unavailable(format!("{}: {e}", target.display()))
    })
}

fn cmd_build(args: &[String]) -> Result<i32> {
    let plan_path_str = flag_value(args, "--plan")?;
    let out_dir_str = flag_value(args, "--out")?;
    let plan_path = Path::new(&plan_path_str);
    reject_symlink(plan_path)?;
    let plan_meta = std::fs::symlink_metadata(plan_path)
        .map_err(|e| Refusal::unavailable(format!("{plan_path_str}: {e}")))?;
    if !plan_meta.file_type().is_file() {
        return Err(Refusal::invalid(format!(
            "{plan_path_str}: must be a regular file"
        )));
    }
    let plan_bytes = std::fs::read(plan_path)
        .map_err(|e| Refusal::unavailable(format!("{plan_path_str}: {e}")))?;
    let mut plan: WebPagePlan = serde_json::from_slice(&plan_bytes)
        .map_err(|e| Refusal::invalid(format!("invalid WebPagePlan JSON: {e}")))?;
    // The fonts and logo the plan names lie beside it.
    let beside = plan_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    design_files::read(&mut plan, beside)?;

    let rendered = render::render_plan(&plan)?;
    let out = Path::new(&out_dir_str);
    ensure_dir_no_symlink(out)?;

    write_atomic(out, "index.html", &rendered.page)?;
    write_atomic(out, "twin.md", &rendered.twin)?;
    write_atomic(out, "card.png", &rendered.card)?;
    write_atomic(out, "answers.json", &rendered.answers)?;
    write_atomic(out, "manifest.json", &rendered.manifest)?;
    for face in &rendered.faces {
        write_atomic(out, &face.path, &face.bytes)?;
    }

    let result_json = json!({
        "tool": "catalogue",
        "version": env!("CARGO_PKG_VERSION"),
        "primary": "index.html",
        "files": {
            "page": "index.html",
            "twin": "twin.md",
            "card": "card.png",
            "answers": "answers.json",
            "manifest": "manifest.json"
        },
        "marks": plan.marks,
        "uncut": rendered.uncut
    });
    let mut result_bytes = serde_json::to_vec_pretty(&result_json)
        .map_err(|e| Refusal::unavailable(format!("serialize result.json: {e}")))?;
    result_bytes.push(b'\n');
    write_atomic(out, "result.json", &result_bytes)?;
    Ok(0)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("facts") => Ok(cmd_facts()),
        Some("build") => cmd_build(&args),
        _ => Err(Refusal::invalid(
            "usage: cgsw-catalogue facts | cgsw-catalogue build --plan <file> --out <dir>",
        )),
    };
    match res {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("cgsw-catalogue: {e}");
            ExitCode::from(2)
        }
    }
}
