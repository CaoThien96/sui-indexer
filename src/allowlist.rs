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
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
