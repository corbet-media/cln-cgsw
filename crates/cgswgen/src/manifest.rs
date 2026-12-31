//! Host-agnostic serving manifest (`manifest` output role) for `web.page`.
//!
//! Describes everything a serving host needs—files with content digests, media types, cache TTLs,
//! HTTP response headers, redirects, and prebuilt MCP answers—without naming any host, provider,
//! or account.

use std::collections::{BTreeMap, BTreeSet};

use cgs::noun::Digest;
use cgswedge::mcp::Answers;
use serde::{Deserialize, Serialize};

use crate::brief::RedirectSpec;

/// Default single-page CSP keeping the standalone HTML self-contained (inline style & data URIs only).
pub const DEFAULT_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// Forbidden hosting provider / infrastructure account markers in serving manifest paths, redirects,
/// headers, or metadata.
const FORBIDDEN_INFRA_TOKENS: [&str; 10] = [
    "cloudflare",
    "pages.dev",
    "workers.dev",
    "netlify",
    "vercel",
    "amazonaws.com",
    "accountid",
    "account_id",
    "r2.dev",
    "s3.",
];

/// One file in the serving manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ManifestFile {
    pub path: String,
    pub digest: String,
    pub media_type: String,
    pub max_age_seconds: u64,
    pub headers: BTreeMap<String, String>,
}

/// Complete host-agnostic serving manifest emitted under the `manifest` output role.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WebManifest {
    pub files: Vec<ManifestFile>,
    pub redirects: Vec<RedirectSpec>,
    pub answers: Answers,
}

/// Formats lowercase `sha256:<hex>` using `cgs::noun::Digest::of`.
pub fn sha256_digest(bytes: &[u8]) -> String {
    Digest::of(bytes).as_str().to_owned()
}

/// Standard headers for an emitted file based on its media type.
pub fn default_headers_for(
    media_type: &str,
    max_age_seconds: u64,
    csp: &str,
) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    headers.insert("X-Content-Type-Options".to_owned(), "nosniff".to_owned());
    headers.insert(
        "Referrer-Policy".to_owned(),
        "strict-origin-when-cross-origin".to_owned(),
    );
    headers.insert(
        "Cache-Control".to_owned(),
        format!("public, max-age={max_age_seconds}"),
    );
    if media_type.starts_with("text/html") {
        headers.insert("Content-Security-Policy".to_owned(), csp.to_owned());
        headers.insert("X-Frame-Options".to_owned(), "DENY".to_owned());
    }
    headers
}

/// Constructs a host-agnostic [`WebManifest`] from ordered `(path, bytes, media_type)` entries.
pub fn build_manifest(
    entries: &[(&str, &[u8], &str)],
    max_age_seconds: u64,
    redirects: &[RedirectSpec],
    answers: &Answers,
    csp: Option<&str>,
) -> WebManifest {
    let csp_val = csp.unwrap_or(DEFAULT_CSP);
    let files = entries
        .iter()
        .map(|(path, bytes, media_type)| ManifestFile {
            path: (*path).to_owned(),
            digest: sha256_digest(bytes),
            media_type: (*media_type).to_owned(),
            max_age_seconds,
            headers: default_headers_for(media_type, max_age_seconds, csp_val),
        })
        .collect();
    WebManifest {
        files,
        redirects: redirects.to_vec(),
        answers: answers.clone(),
    }
}

pub(crate) fn contains_infra_token(s: &str) -> Option<&'static str> {
    let lower = s.to_ascii_lowercase();
    FORBIDDEN_INFRA_TOKENS
        .iter()
        .copied()
        .find(|tok| lower.contains(tok))
}

/// Validates a host-agnostic redirect destination for both brief intake and manifest checks.
pub fn validate_redirect_target(field_label: &str, raw_to: &str) -> Vec<String> {
    let mut faults = Vec::new();
    let trimmed_to = raw_to.trim();
    if trimmed_to.is_empty() {
        faults.push(format!("{field_label}: must not be blank"));
        return faults;
    }
    let lower_to = trimmed_to.to_ascii_lowercase();
    if lower_to.starts_with("http://")
        || lower_to.starts_with("https://")
        || lower_to.starts_with("//")
    {
        faults.push(format!(
            "{field_label} {raw_to:?}: must be host-relative, not an absolute URL"
        ));
    } else if !trimmed_to.starts_with('/') && !trimmed_to.starts_with('#') {
        faults.push(format!(
            "{field_label} {raw_to:?}: must start with '/' or '#'"
        ));
    }
    if lower_to.starts_with("javascript:")
        || lower_to.starts_with("data:")
        || lower_to.starts_with("vbscript:")
    {
        faults.push(format!("{field_label} {raw_to:?}: forbidden URI scheme"));
    }
    if let Some(tok) = contains_infra_token(trimmed_to) {
        faults.push(format!(
            "{field_label}: must stay host-agnostic (found {tok:?})"
        ));
    }
    faults
}

/// Validates that a CTA href does not use active/data URI schemes on a `zero-js` page.
pub fn is_safe_cta_href(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return false;
    }
    if let Some(colon) = lower.find(':') {
        let before = &lower[..colon];
        if !before.contains(['/', '?', '#']) && !matches!(before, "http" | "https" | "mailto") {
            return false;
        }
    }
    true
}

/// Checks manifest structural validity, SHA-256 format, headers, and absence of host/provider/account details.
pub fn check_manifest(manifest: &WebManifest) -> Vec<String> {
    let mut faults = Vec::new();

    if manifest.files.is_empty() {
        faults.push("manifest.files must not be empty".to_owned());
    }

    let mut seen_paths = BTreeSet::new();
    for (idx, file) in manifest.files.iter().enumerate() {
        if file.path.trim().is_empty()
            || file.path.starts_with('/')
            || file.path.contains('\\')
            || file
                .path
                .split('/')
                .any(|seg| seg.is_empty() || seg == ".." || seg == ".")
        {
            faults.push(format!(
                "manifest.files[{idx}].path {:?} is invalid",
                file.path
            ));
        } else if !seen_paths.insert(file.path.clone()) {
            faults.push(format!(
                "manifest.files[{idx}].path {:?} is duplicated",
                file.path
            ));
        }

        if Digest::parse(&file.digest).is_err() {
            faults.push(format!(
                "manifest.files[{idx}].digest {:?} must be lowercase sha256:<64 hex>",
                file.digest
            ));
        }
        if file.media_type.trim().is_empty() || !file.media_type.contains('/') {
            faults.push(format!(
                "manifest.files[{idx}].mediaType {:?} is invalid",
                file.media_type
            ));
        }
        if !file
            .headers
            .get("X-Content-Type-Options")
            .is_some_and(|v| v == "nosniff")
        {
            faults.push(format!(
                "manifest.files[{idx}].headers missing X-Content-Type-Options: nosniff"
            ));
        }
        if !file.headers.contains_key("Referrer-Policy") {
            faults.push(format!(
                "manifest.files[{idx}].headers missing Referrer-Policy"
            ));
        }
        if file.media_type.starts_with("text/html")
            && !file.headers.contains_key("Content-Security-Policy")
        {
            faults.push(format!(
                "manifest.files[{idx}].headers missing Content-Security-Policy on HTML file"
            ));
        }
        for (hk, hv) in &file.headers {
            if let Some(tok) = contains_infra_token(hk).or_else(|| contains_infra_token(hv)) {
                faults.push(format!(
                    "manifest.files[{idx}].headers must stay host-agnostic (found {tok:?})"
                ));
            }
        }
    }

    for (idx, red) in manifest.redirects.iter().enumerate() {
        if !red.from.starts_with('/') {
            faults.push(format!(
                "manifest.redirects[{idx}].from must start with '/'"
            ));
        }
        faults.extend(validate_redirect_target(
            &format!("manifest.redirects[{idx}].to"),
            &red.to,
        ));
        if !matches!(red.status, 301 | 302 | 307 | 308) {
            faults.push(format!(
                "manifest.redirects[{idx}].status {} is not a redirect code",
                red.status
            ));
        }
    }

    if let Some(tok) = contains_infra_token(&manifest.answers.server.name)
        .or_else(|| contains_infra_token(&manifest.answers.server.title))
    {
        faults.push(format!(
            "manifest.answers.server must stay host-agnostic (found {tok:?})"
        ));
    }

    faults
}
