use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Move event types the indexer is allowed to ingest.
/// Ingest never indexes outside this set ("index everything then filter" is forbidden).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventAllowlist {
    /// Fully-qualified Move event type tags, e.g. `0xpkg::module::EventName`.
    pub move_event_types: Vec<String>,
}

impl EventAllowlist {
    pub fn empty() -> Self {
        Self {
            move_event_types: Vec::new(),
        }
    }

    pub fn contains_type(&self, event_type: &str) -> bool {
        self.move_event_types.iter().any(|t| t == event_type)
    }

    /// True when `event_type` is under `package::module::…` and on the allowlist.
    pub fn matches_module(&self, package: &str, module: &str) -> Vec<String> {
        let prefix = format!("{package}::{module}::");
        self.move_event_types
            .iter()
            .filter(|t| t.starts_with(&prefix))
            .cloned()
            .collect()
    }

    pub fn load_from_path(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let raw = fs::read_to_string(path)?;
        let parsed: EventAllowlist = serde_json::from_str(&raw)?;
        Ok(parsed)
    }

    pub fn load_from_env_or_path(path: Option<&Path>) -> anyhow::Result<Self> {
        if let Ok(json) = std::env::var("EVENT_ALLOWLIST_JSON") {
            return Ok(serde_json::from_str(&json)?);
        }
        if let Some(path) = path {
            return Self::load_from_path(path);
        }
        Ok(Self::empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn empty_allowlist_rejects_all() {
        let a = EventAllowlist::empty();
        assert!(!a.contains_type("0x1::m::E"));
    }

    #[test]
    fn allowlist_matches_exact_type() {
        let a = EventAllowlist {
            move_event_types: vec!["0xabc::mod::Evt".into()],
        };
        assert!(a.contains_type("0xabc::mod::Evt"));
        assert!(!a.contains_type("0xabc::mod::Other"));
    }

    #[test]
    fn load_from_file_roundtrip() {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        write!(
            f,
            r#"{{"move_event_types":["0x1::a::E","0x1::a::F"]}}"#
        )
        .unwrap();
        let a = EventAllowlist::load_from_path(f.path()).unwrap();
        assert_eq!(a.move_event_types.len(), 2);
        assert!(a.contains_type("0x1::a::E"));
    }

    #[test]
    fn empty_file_list_ingests_nothing() {
        let a: EventAllowlist =
            serde_json::from_str(r#"{"move_event_types":[]}"#).unwrap();
        assert!(a.move_event_types.is_empty());
        assert!(!a.contains_type("0x1::a::E"));
    }
}
