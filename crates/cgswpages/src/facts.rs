//! Derived facts: read by machine from the forge and the repository, never typed by anyone.
//!
//! [`fetch`] reads the forge API (network, only in `cgsw facts`); everything else is a pure
//! function over what was fetched, so tests need no network.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Error;

pub const FORGE_API: &str = "https://forge.corbet.ch/api/v1";
pub const CANONICAL: &str = "https://git.corbet.ch";
/// Copies on these forges are public; any other push mirror (a private address) is never shown.
pub const PUBLIC_MIRRORS: &[(&str, &str)] = &[
    ("gitlab.com", "GitLab"),
    ("bitbucket.org", "Bitbucket"),
    ("github.com", "GitHub"),
];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Link {
    pub name: String,
    pub url: String,
}

/// One step an agent can run to apply the project; served only with a passing proof.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Step {
    pub title: String,
    /// What to run or to write; `kind` says which.
    pub code: String,
    /// `run` (a command CI executes) or `config` (a snippet CI cannot run on its own).
    pub kind: String,
    /// What CI runs to prove the step (for an install, a build without installing anything).
    pub proof: String,
}

/// Everything derived about one project.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Facts {
    pub name: String,
    pub repo: String,
    pub org: String,
    pub family: String,
    pub family_title: String,
    pub description: String,
    pub version: String,
    pub released: Option<String>,
    pub licence: String,
    pub language: String,
    pub platforms: Vec<String>,
    pub provides: Vec<String>,
    pub updated: String,
    pub commit: String,
    pub source: String,
    pub mirrors: Vec<Link>,
    pub family_url: String,
    pub steps: Vec<Step>,
    pub readme: String,
}

/// The raw inputs [`derive`] needs, as fetched.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Raw {
    pub repo: Value,
    pub org: Value,
    pub releases: Vec<Value>,
    pub mirrors: Vec<Value>,
    pub files: Vec<String>,
    pub commit: String,
    pub readme: String,
    pub flake: String,
    pub cargo: String,
}

/// Name rule: the site suffix of a repository is not part of the project's name.
pub fn project_name(repo: &str) -> String {
    repo.strip_suffix("-corbet-ch").unwrap_or(repo).to_owned()
}

/// Licence rule: the Cargo `license` field, else LICENSE-MIT plus LICENSE-APACHE, else "see LICENSE".
pub fn licence(cargo: &str, files: &[String]) -> String {
    for line in cargo.lines() {
        if let Some(v) = line.trim().strip_prefix("license") {
            let v = v.trim_start();
            if let Some(v) = v.strip_prefix('=') {
                return v.trim().trim_matches('"').to_owned();
            }
        }
    }
    let has = |f: &str| files.iter().any(|x| x == f);
    if has("LICENSE-MIT") && has("LICENSE-APACHE") {
        "MIT OR Apache-2.0".into()
    } else {
        "see LICENSE".into()
    }
}

/// The systems a flake evaluates for.
pub fn platforms(flake: &str) -> Vec<String> {
    let re = regex::Regex::new(r#""((?:x86_64|aarch64)-(?:linux|darwin))""#)
        .unwrap_or_else(|_| unreachable_regex());
    let mut v: Vec<String> = re.captures_iter(flake).map(|c| c[1].to_owned()).collect();
    v.sort();
    v.dedup();
    v
}

fn unreachable_regex() -> regex::Regex {
    // The patterns in this module are literals and compile; this only satisfies the type.
    regex::Regex::new("$^").expect("empty regex compiles")
}

/// The top-level entries of the flake's `nixosModules = { ... };` block (its own indent closes it).
pub fn nixos_modules(flake: &str) -> Vec<String> {
    let lines: Vec<&str> = flake.lines().collect();
    let Some(start) = lines
        .iter()
        .position(|l| l.trim_start().starts_with("nixosModules = {"))
    else {
        return if flake.contains("nixosModules.default") {
            vec!["default".into()]
        } else {
            vec![]
        };
    };
    let indent = lines[start].len() - lines[start].trim_start().len();
    let close = format!("{}}};", " ".repeat(indent));
    let mut entries = Vec::new();
    let mut top: Option<usize> = None;
    for l in &lines[start + 1..] {
        if l.starts_with(&close) {
            break;
        }
        let t = l.trim_start();
        if t.starts_with('#') || t.is_empty() {
            continue;
        }
        let ind = l.len() - t.len();
        if let Some(name) = t.split('=').next().map(str::trim) {
            if t.contains('=')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !name.is_empty()
            {
                if top.is_none() {
                    top = Some(ind);
                }
                if top == Some(ind) {
                    entries.push(name.to_owned());
                }
            }
        }
    }
    entries
}

/// Packages a flake declares with `inherit a b c;` inside `packages = ...`.
pub fn packages(flake: &str) -> Vec<String> {
    let re = regex::Regex::new(r"(?s)packages\s*=.*?inherit ([a-z0-9 -]+);")
        .unwrap_or_else(|_| unreachable_regex());
    re.captures(flake)
        .map(|c| c[1].split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// Mirror rule: only copies on an allow-listed public forge, as https links.
pub fn public_mirrors(mirrors: &[Value]) -> Vec<Link> {
    let re = regex::Regex::new(r"^(?:https|ssh)://([^/]+)/(.+?)(?:\.git)?$")
        .unwrap_or_else(|_| unreachable_regex());
    let mut out: Vec<Link> = mirrors
        .iter()
        .filter_map(|m| m.get("remote_address").and_then(Value::as_str))
        .filter_map(|a| {
            let c = re.captures(a)?;
            let (_, label) = PUBLIC_MIRRORS.iter().find(|(h, _)| *h == &c[1])?;
            Some(Link {
                name: (*label).into(),
                url: format!("https://{}/{}", &c[1], &c[2]),
            })
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Step rule per project shape. A flake with packages: run its help. A module set: list what it offers,
/// and the flake input to import it.
pub fn steps(name: &str, flakeref: &str, pkgs: &[String], modules: &[String]) -> Vec<Step> {
    let mut v = Vec::new();
    if !pkgs.is_empty() {
        let run = format!("nix run {flakeref} -- --help");
        v.push(Step {
            title: "Run it".into(),
            proof: run.clone(),
            code: run,
            kind: "run".into(),
        });
        v.push(Step {
            title: "Install it".into(),
            code: format!("nix profile install {flakeref}"),
            kind: "run".into(),
            proof: format!("nix build --no-link {flakeref}"),
        });
    }
    if !modules.is_empty() {
        let show = format!("nix flake show {flakeref}");
        v.push(Step {
            title: "See what it offers".into(),
            proof: show.clone(),
            code: show,
            kind: "run".into(),
        });
        v.push(Step {
            title: "Import a module".into(),
            code: format!(
                "inputs.{name}.url = \"{flakeref}\";\nimports = [ inputs.{name}.nixosModules.{} ];",
                modules[0]
            ),
            kind: "config".into(),
            proof: String::new(),
        });
    }
    v
}

/// Turns what was fetched into the facts, by the rules above.
pub fn derive(raw: &Raw) -> Result<Facts, Error> {
    let s = |v: &Value, k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let repo = s(&raw.repo, "name");
    let org = s(&raw.repo["owner"], "username");
    if repo.is_empty() || org.is_empty() {
        return Err(Error::new(
            "facts",
            "the forge answer names no repository or owner".into(),
        ));
    }
    let name = project_name(&repo);
    let family = org.strip_prefix("corbet-").unwrap_or(&org).to_owned();
    let source = format!("{CANONICAL}/{org}/{repo}");
    let flakeref = format!("git+{source}.git");
    let release = raw
        .releases
        .iter()
        .find(|r| s(r, "tag_name").starts_with('v'));
    let cargo_version = raw.cargo.lines().find_map(|l| {
        l.trim()
            .strip_prefix("version = ")
            .map(|v| v.trim_matches('"').to_owned())
    });
    let version = match (release, cargo_version) {
        (Some(r), _) => s(r, "tag_name"),
        (None, Some(v)) => format!("v{v}"),
        (None, None) => "unreleased".into(),
    };
    let pkgs = packages(&raw.flake);
    let modules = nixos_modules(&raw.flake);
    let mut provides: Vec<String> = pkgs.iter().map(|p| format!("package {p}")).collect();
    provides.extend(modules.iter().map(|m| format!("NixOS module {m}")));
    Ok(Facts {
        family_title: {
            let t = s(&raw.org, "full_name");
            if t.is_empty() {
                org.clone()
            } else {
                t
            }
        },
        description: s(&raw.repo, "description"),
        released: release.map(|r| s(r, "published_at").chars().take(10).collect()),
        licence: licence(&raw.cargo, &raw.files),
        language: s(&raw.repo, "language"),
        platforms: platforms(&raw.flake),
        updated: s(&raw.repo, "updated_at").chars().take(10).collect(),
        commit: raw.commit.clone(),
        mirrors: public_mirrors(&raw.mirrors),
        family_url: format!("{CANONICAL}/{org}"),
        steps: steps(&name, &flakeref, &pkgs, &modules),
        readme: raw.readme.clone(),
        provides,
        version,
        source,
        family,
        name,
        repo,
        org,
    })
}

/// Reads the forge for one repository. `token` is a Forgejo API token (read scope).
pub fn fetch(full: &str, token: &str) -> Result<Raw, Error> {
    let agent = ureq::Agent::new_with_defaults();
    let get = |path: &str| -> Result<String, Error> {
        agent
            .get(&format!("{FORGE_API}{path}"))
            .header("Authorization", &format!("token {token}"))
            .header("User-Agent", "cgsw")
            .call()
            .map_err(|e| Error::new("fetch", format!("{path}: {e}")))?
            .body_mut()
            .read_to_string()
            .map_err(|e| Error::new("fetch", format!("{path}: {e}")))
    };
    let json = |path: &str| -> Result<Value, Error> {
        serde_json::from_str(&get(path)?).map_err(|e| Error::new("fetch", format!("{path}: {e}")))
    };
    let raw_file = |f: &str| get(&format!("/repos/{full}/raw/{f}")).unwrap_or_default();
    let repo = json(&format!("/repos/{full}"))?;
    let org_name = repo["owner"]["username"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let branch = repo["default_branch"].as_str().unwrap_or("main").to_owned();
    let files = json(&format!("/repos/{full}/contents"))?
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| f["path"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    Ok(Raw {
        org: json(&format!("/orgs/{org_name}"))?,
        releases: json(&format!("/repos/{full}/releases?limit=20"))?
            .as_array()
            .cloned()
            .unwrap_or_default(),
        mirrors: json(&format!("/repos/{full}/push_mirrors"))?
            .as_array()
            .cloned()
            .unwrap_or_default(),
        commit: json(&format!("/repos/{full}/branches/{branch}"))?["commit"]["id"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        readme: raw_file("README.md"),
        flake: raw_file("flake.nix"),
        cargo: raw_file("Cargo.toml"),
        files,
        repo,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLAKE: &str = r#"
      systems = [ "x86_64-linux" "aarch64-linux" ];
      nixosModules = {
        tiny-vm = ./modules/tiny-vm.nix;
        # a comment
        boot-hybrid = {
          imports = [ ./a.nix ];
        };
        standard = ./modules/standard.nix;
      };
"#;

    #[test]
    fn module_names_are_the_blocks_own_entries_not_nested_attributes() {
        assert_eq!(
            nixos_modules(FLAKE),
            vec!["tiny-vm", "boot-hybrid", "standard"]
        );
    }

    #[test]
    fn platforms_are_the_flakes_systems_sorted() {
        assert_eq!(platforms(FLAKE), vec!["aarch64-linux", "x86_64-linux"]);
    }

    #[test]
    fn a_private_push_mirror_is_never_a_public_link() {
        let m = vec![
            serde_json::json!({ "remote_address": "ssh://gitlab.com/corbet-demo/x.git" }),
            serde_json::json!({ "remote_address": "ssh://10.0.0.9/corbet-demo/x.git" }),
            serde_json::json!({ "remote_address": "https://bitbucket.org/corbet-demo/x.git" }),
        ];
        let v = public_mirrors(&m);
        assert_eq!(v.len(), 2);
        assert!(v
            .iter()
            .all(|l| l.url.starts_with("https://") && !l.url.contains("10.0.")));
    }

    #[test]
    fn licence_prefers_cargo_then_the_dual_licence_files() {
        assert_eq!(
            licence("license = \"LGPL-3.0-only\"\n", &[]),
            "LGPL-3.0-only"
        );
        assert_eq!(
            licence("", &["LICENSE-MIT".into(), "LICENSE-APACHE".into()]),
            "MIT OR Apache-2.0"
        );
    }

    #[test]
    fn a_module_set_gets_a_show_step_and_an_import_snippet() {
        let s = steps(
            "nixdemo",
            "git+https://git.corbet.ch/corbet-demo/nixdemo-corbet-ch.git",
            &[],
            &["tiny-vm".into()],
        );
        assert_eq!(
            s[0].code,
            "nix flake show git+https://git.corbet.ch/corbet-demo/nixdemo-corbet-ch.git"
        );
        assert!(s[1].code.contains("nixosModules.tiny-vm"));
        assert_eq!(s[1].kind, "config");
    }
}
