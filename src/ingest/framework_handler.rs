//! Sequential pipeline Handler: checkpoint → allowlisted StoredEvent rows.
#![cfg(feature = "framework")]

use std::sync::Arc;

use async_trait::async_trait;
use sui_indexer_alt_framework::pipeline::sequential::Handler;
use sui_indexer_alt_framework::pipeline::Processor;
use sui_indexer_alt_framework::store::Store;
use sui_indexer_alt_framework::types::effects::TransactionEffectsAPI;
use sui_indexer_alt_framework::types::full_checkpoint_content::Checkpoint;

use crate::allowlist::EventAllowlist;
use crate::ingest::event_parser::EventJsonParser;
use crate::ingest::{should_ingest, PIPELINE_NAME};
use crate::store::framework_byos::ClickHouseConnection;
use crate::store::{ClickHouseStore, EventCursor, StoredEvent};

/// Mysten sequential handler for designated Move events only.
#[derive(Clone)]
pub struct AllowlistedEventsHandler {
    allowlist: EventAllowlist,
    parser: Arc<EventJsonParser>,
}

impl AllowlistedEventsHandler {
    pub fn new(allowlist: EventAllowlist, parser: Arc<EventJsonParser>) -> Self {
        Self { allowlist, parser }
    }
}

#[async_trait]
impl Processor for AllowlistedEventsHandler {
    const NAME: &'static str = PIPELINE_NAME;
    type Value = StoredEvent;

    async fn process(&self, checkpoint: &Arc<Checkpoint>) -> anyhow::Result<Vec<Self::Value>> {
        let cp = checkpoint.summary.sequence_number;
        let ts = checkpoint.summary.timestamp_ms.to_string();
        let mut out = Vec::new();

        for tx in &checkpoint.transactions {
            let digest = tx.effects.transaction_digest().base58_encode();
            let Some(events) = tx.events.as_ref() else {
                continue;
            };
            for (seq, event) in events.data.iter().enumerate() {
                let event_type = event.type_.to_canonical_string(/* with_prefix */ true);
                if !should_ingest(&self.allowlist, &event_type) {
                    continue;
                }
                let parsed_json = self
                    .parser
                    .parsed_json_from_parts(&event.type_, &event.contents)
                    .await?;
                out.push(StoredEvent {
                    cursor: EventCursor {
                        tx_digest: digest.clone(),
                        event_seq: seq.to_string(),
                    },
                    event_type,
                    package_id: event.package_id.to_canonical_string(/* with_prefix */ true),
                    transaction_module: event.transaction_module.to_string(),
                    sender: event.sender.to_string(),
                    timestamp_ms: Some(ts.clone()),
                    bcs: hex::encode(&event.contents),
                    parsed_json,
                    checkpoint: cp,
                });
            }
        }
        Ok(out)
    }
}

#[async_trait]
impl Handler for AllowlistedEventsHandler {
    type Store = ClickHouseStore;
    type Batch = Vec<StoredEvent>;

    fn batch(&self, batch: &mut Self::Batch, values: std::vec::IntoIter<Self::Value>) {
        batch.extend(values);
    }

    async fn commit<'a>(
        &self,
        batch: &Self::Batch,
        conn: &mut <Self::Store as Store>::Connection<'a>,
    ) -> anyhow::Result<usize> {
        let conn: &mut ClickHouseConnection = conn;
        conn.insert_stored_events(batch).await
    }
}
