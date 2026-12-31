//! The pages platform of `cgsw`.
//!
//! A page is a prefab house: the catalogue (`cgsw`) defines the sections, a meta-design (`cdsw`)
//! picks the sections for a group of pages and bounds how much the pages may differ, the content
//! repository (`cwb*`) holds the few texts and decisions per page, and the facts are read by
//! machine. [`build::build_page`] puts them together, varies the look by the page's name,
//! renders the page, its Markdown twin, the machine form and the MCP answers, and passes them
//! through the [`gate`], failing closed: the form and the output files (layer a), the built folder
//! as `cwbq` sees it ([`cwbq`], layers a and c) and the texts judged by a classifier
//! ([`classify`], layer b).

pub mod build;
pub mod card;
pub mod classify;
pub mod cwbq;
pub mod facts;
pub mod gate;
pub mod model;
pub mod skill;
pub mod vary;

/// An error with a stable rule id, so callers and tests can tell kinds apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub rule: String,
    pub detail: String,
}

impl Error {
    pub fn new(rule: &str, detail: String) -> Self {
        Self {
            rule: rule.into(),
            detail,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.rule, self.detail)
    }
}

impl std::error::Error for Error {}
