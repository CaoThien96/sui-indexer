//! Event persistence and MoveEventType keyset queries.
//! Dependency rule: store must not depend on rpc or ingest-framework types.

mod clickhouse;
#[cfg(feature = "framework")]
pub mod framework_byos;
mod memory;
mod query;

pub use clickhouse::{ClickHouseStore, SCHEMA_SQL};
pub use memory::MemoryEventStore;
pub use query::{query_move_event_type, QueryEventsPage, WireEvent};

use std::cmp::Ordering;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Public-node compatible event cursor (`EventID`): pagination key for `suix_queryEvents`.
/// Wire uses string `eventSeq`; ordering is numeric (not lexicographic).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EventCursor {
    #[serde(rename = "txDigest")]
    pub tx_digest: String,
    #[serde(rename = "eventSeq")]
    pub event_seq: String,
}

impl EventCursor {
    pub fn event_seq_num(&self) -> u64 {
        self.event_seq.parse::<u64>().unwrap_or(0)
    }
}

impl PartialOrd for EventCursor {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EventCursor {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.tx_digest.cmp(&other.tx_digest) {
            Ordering::Equal => self.event_seq_num().cmp(&other.event_seq_num()),
            ord => ord,
        }
    }
}

/// Minimal persisted event row for allowlisted Move events.
/// Immutable after insert; crash replay may re-insert the same EventID idempotently.
/// RPC wire uses [`WireEvent`] (`id` not `cursor`; `checkpoint` not on the wire).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
    #[serde(rename = "id")]
    pub cursor: EventCursor,
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(rename = "packageId")]
    pub package_id: String,
    #[serde(rename = "transactionModule")]
    pub transaction_module: String,
    pub sender: String,
    #[serde(rename = "timestampMs")]
    pub timestamp_ms: Option<String>,
    pub bcs: String,
    #[serde(rename = "parsedJson")]
    pub parsed_json: serde_json::Value,
    /// Ingest metadata; omitted from public `suix_queryEvents` wire via [`WireEvent`].
    #[serde(default, skip_serializing)]
    pub checkpoint: u64,
}

/// Append-only event store used by ingest and RPC.
#[async_trait]
pub trait EventStore: Send + Sync {
    async fn insert_events(&self, events: &[StoredEvent]) -> anyhow::Result<usize>;
    async fn get_by_type(
        &self,
        event_type: &str,
        cursor: Option<&EventCursor>,
        limit: usize,
        descending: bool,
    ) -> anyhow::Result<Vec<StoredEvent>>;
    async fn count_by_type(&self, event_type: &str) -> anyhow::Result<usize>;
    async fn set_watermark(&self, pipeline: &str, checkpoint_hi_inclusive: u64)
        -> anyhow::Result<()>;
    async fn get_watermark(&self, pipeline: &str) -> anyhow::Result<Option<u64>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_ord_uses_numeric_event_seq() {
        let a = EventCursor {
            tx_digest: "txA".into(),
            event_seq: "2".into(),
        };
        let b = EventCursor {
            tx_digest: "txA".into(),
            event_seq: "10".into(),
        };
        let c = EventCursor {
            tx_digest: "txA".into(),
            event_seq: "9".into(),
        };
        assert!(a < c);
        assert!(c < b);
        assert!(a < b);
    }

    #[test]
    fn stored_event_json_uses_id_not_cursor() {
        let e = StoredEvent {
            cursor: EventCursor {
                tx_digest: "tx".into(),
                event_seq: "0".into(),
            },
            event_type: "0x1::m::E".into(),
            package_id: "0x1".into(),
            transaction_module: "m".into(),
            sender: "0x2".into(),
            timestamp_ms: None,
            bcs: "00".into(),
            parsed_json: serde_json::json!({}),
            checkpoint: 99,
        };
        let json = serde_json::to_string(&e).unwrap();
        assert!(json.contains("\"id\""));
        assert!(!json.contains("\"cursor\""));
        assert!(!json.contains("checkpoint"));
    }
}
