//! Sequential checkpoint ingest: allowlist gate at process boundary, then commit.
//! Framework-backed Indexer wiring lives behind the optional `framework` feature.

#[cfg(feature = "framework")]
pub mod event_parser;
#[cfg(feature = "framework")]
pub mod framework_handler;

use serde::{Deserialize, Serialize};

use crate::allowlist::EventAllowlist;
use crate::store::{EventCursor, EventStore, StoredEvent};

pub const PIPELINE_NAME: &str = "allowlisted_events";

/// Returns true only when the Move event type is on the allowlist.
pub fn should_ingest(allowlist: &EventAllowlist, event_type: &str) -> bool {
    allowlist.contains_type(event_type)
}

/// One event extracted from a checkpoint fixture / framework Checkpoint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CheckpointEvent {
    pub tx_digest: String,
    pub event_seq: String,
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
}

/// Recorded checkpoint snippet used by Proof and local sequential ingest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CheckpointFixture {
    pub checkpoint: u64,
    pub events: Vec<CheckpointEvent>,
}

/// Filter a checkpoint's events through the allowlist (process boundary).
pub fn process_checkpoint(
    allowlist: &EventAllowlist,
    fixture: &CheckpointFixture,
) -> Vec<StoredEvent> {
    fixture
        .events
        .iter()
        .filter(|e| should_ingest(allowlist, &e.event_type))
        .map(|e| StoredEvent {
            cursor: EventCursor {
                tx_digest: e.tx_digest.clone(),
                event_seq: e.event_seq.clone(),
            },
            event_type: e.event_type.clone(),
            package_id: e.package_id.clone(),
            transaction_module: e.transaction_module.clone(),
            sender: e.sender.clone(),
            timestamp_ms: e.timestamp_ms.clone(),
            bcs: e.bcs.clone(),
            parsed_json: e.parsed_json.clone(),
            checkpoint: fixture.checkpoint,
        })
        .collect()
}

/// Sequential commit: insert allowlisted rows idempotently, then advance watermark.
pub async fn commit_checkpoint(
    store: &dyn EventStore,
    allowlist: &EventAllowlist,
    fixture: &CheckpointFixture,
) -> anyhow::Result<usize> {
    let rows = process_checkpoint(allowlist, fixture);
    let inserted = store.insert_events(&rows).await?;
    store
        .set_watermark(PIPELINE_NAME, fixture.checkpoint)
        .await?;
    Ok(inserted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryEventStore;
    use serde_json::json;

    fn sample_fixture() -> CheckpointFixture {
        CheckpointFixture {
            checkpoint: 100,
            events: vec![
                CheckpointEvent {
                    tx_digest: "tx1".into(),
                    event_seq: "0".into(),
                    event_type: "0x1::a::Keep".into(),
                    package_id: "0x1".into(),
                    transaction_module: "a".into(),
                    sender: "0xs".into(),
                    timestamp_ms: Some("1".into()),
                    bcs: "00".into(),
                    parsed_json: json!({"x": 1}),
                },
                CheckpointEvent {
                    tx_digest: "tx1".into(),
                    event_seq: "1".into(),
                    event_type: "0x1::a::Drop".into(),
                    package_id: "0x1".into(),
                    transaction_module: "a".into(),
                    sender: "0xs".into(),
                    timestamp_ms: Some("1".into()),
                    bcs: "01".into(),
                    parsed_json: json!({}),
                },
            ],
        }
    }

    #[test]
    fn ingest_gate_uses_allowlist() {
        let a = EventAllowlist {
            move_event_types: vec!["0x1::a::E".into()],
        };
        assert!(should_ingest(&a, "0x1::a::E"));
        assert!(!should_ingest(&a, "0x1::a::Other"));
    }

    #[tokio::test]
    async fn commit_keeps_only_allowlisted() {
        let allowlist = EventAllowlist {
            move_event_types: vec!["0x1::a::Keep".into()],
        };
        let store = MemoryEventStore::new();
        let n = commit_checkpoint(&store, &allowlist, &sample_fixture())
            .await
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(store.count_by_type("0x1::a::Keep").await.unwrap(), 1);
        assert_eq!(store.count_by_type("0x1::a::Drop").await.unwrap(), 0);
        assert_eq!(store.get_watermark(PIPELINE_NAME).await.unwrap(), Some(100));
    }
}
