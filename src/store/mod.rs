//! Event persistence and MoveEventType keyset queries.
//! Dependency rule: store must not depend on rpc or ingest-framework types.

mod clickhouse;
mod memory;
mod query;

pub use clickhouse::{ClickHouseStore, SCHEMA_SQL};
pub use memory::MemoryEventStore;
pub use query::{query_move_event_type, QueryEventsPage};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Public-node compatible event cursor (`EventID`): pagination key for `suix_queryEvents`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EventCursor {
    #[serde(rename = "txDigest")]
    pub tx_digest: String,
    #[serde(rename = "eventSeq")]
    pub event_seq: String,
}

/// Minimal persisted event row for allowlisted Move events.
/// Immutable after insert; crash replay may re-insert the same EventID idempotently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StoredEvent {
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
    async fn set_watermark(&self, pipeline: &str, checkpoint_hi_inclusive: u64) -> anyhow::Result<()>;
    async fn get_watermark(&self, pipeline: &str) -> anyhow::Result<Option<u64>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_ord_matches_tuple_order() {
        let a = EventCursor {
            tx_digest: "a".into(),
            event_seq: "1".into(),
        };
        let b = EventCursor {
            tx_digest: "a".into(),
            event_seq: "2".into(),
        };
        let c = EventCursor {
            tx_digest: "b".into(),
            event_seq: "0".into(),
        };
        assert!(a < b);
        assert!(b < c);
    }
}
