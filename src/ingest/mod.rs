//! Checkpoint ingest pipeline hooks.
//! BUILD wires `sui-indexer-alt-framework` Processor/Handler here; harness only owns the filter gate.

use crate::allowlist::EventAllowlist;

/// Returns true only when the Move event type is on the allowlist.
pub fn should_ingest(allowlist: &EventAllowlist, event_type: &str) -> bool {
    allowlist.contains_type(event_type)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allowlist::EventAllowlist;

    #[test]
    fn ingest_gate_uses_allowlist() {
        let a = EventAllowlist {
            move_event_types: vec!["0x1::a::E".into()],
        };
        assert!(should_ingest(&a, "0x1::a::E"));
        assert!(!should_ingest(&a, "0x1::a::Other"));
    }
}
