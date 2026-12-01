//! Mysten BYOS: `Store` + `SequentialStore` + watermark `Connection` for ClickHouse.
#![cfg(feature = "framework")]

use async_trait::async_trait;
use clickhouse::Row;
use scoped_futures::ScopedBoxFuture;
use serde::{Deserialize, Serialize};
use sui_indexer_alt_framework::store::{
    CommitterWatermark, Connection, InitWatermark, SequentialConnection, SequentialStore, Store,
};

use super::clickhouse::ClickHouseStore;
use super::StoredEvent;

#[derive(Clone)]
pub struct ClickHouseConnection {
    pub(crate) client: clickhouse::Client,
}

#[derive(Row, Serialize, Deserialize, Debug, Clone)]
struct WatermarkRow {
    pipeline: String,
    epoch_hi_inclusive: u64,
    checkpoint_hi_inclusive: u64,
    tx_hi: u64,
    timestamp_ms_hi_inclusive: u64,
    reader_lo: u64,
    pruner_hi: u64,
    pruner_timestamp: u64,
    chain_id: String,
}

#[derive(Row, Serialize, Deserialize, Debug, Clone)]
struct EventRow {
    event_type: String,
    tx_digest: String,
    event_seq: u64,
    package_id: String,
    transaction_module: String,
    sender: String,
    timestamp_ms: Option<String>,
    bcs: String,
    parsed_json: String,
    checkpoint: u64,
}

impl From<&StoredEvent> for EventRow {
    fn from(e: &StoredEvent) -> Self {
        Self {
            event_type: e.event_type.clone(),
            tx_digest: e.cursor.tx_digest.clone(),
            event_seq: e.cursor.event_seq_num(),
            package_id: e.package_id.clone(),
            transaction_module: e.transaction_module.clone(),
            sender: e.sender.clone(),
            timestamp_ms: e.timestamp_ms.clone(),
            bcs: e.bcs.clone(),
            parsed_json: e.parsed_json.to_string(),
            checkpoint: e.checkpoint,
        }
    }
}

impl ClickHouseConnection {
    /// Idempotent insert used by the sequential Handler commit path.
    pub async fn insert_stored_events(&mut self, events: &[StoredEvent]) -> anyhow::Result<usize> {
        if events.is_empty() {
            return Ok(0);
        }
        let mut to_insert = Vec::new();
        for event in events {
            let exists: u8 = self
                .client
                .query(
                    "SELECT 1 FROM indexed_events FINAL \
                     WHERE tx_digest = ? AND event_seq = ? LIMIT 1",
                )
                .bind(&event.cursor.tx_digest)
                .bind(event.cursor.event_seq_num())
                .fetch_one()
                .await
                .unwrap_or(0);
            if exists == 0 {
                to_insert.push(event);
            }
        }
        if to_insert.is_empty() {
            return Ok(0);
        }
        let mut inserter = self.client.inserter("indexed_events")?;
        for event in &to_insert {
            inserter.write(&EventRow::from(*event))?;
        }
        inserter.end().await?;
        Ok(to_insert.len())
    }
}

#[async_trait]
impl Store for ClickHouseStore {
    type Connection<'c> = ClickHouseConnection;

    async fn connect<'c>(&'c self) -> anyhow::Result<Self::Connection<'c>> {
        Ok(ClickHouseConnection {
            client: self.client().clone(),
        })
    }
}

#[async_trait]
impl SequentialStore for ClickHouseStore {
    type SequentialConnection<'c> = ClickHouseConnection;

    async fn transaction<'a, R, F>(&self, f: F) -> anyhow::Result<R>
    where
        R: Send + 'a,
        F: Send + 'a,
        F: for<'r> FnOnce(
            &'r mut Self::Connection<'_>,
        ) -> ScopedBoxFuture<'a, 'r, anyhow::Result<R>>,
    {
        let mut conn = self.connect().await?;
        f(&mut conn).await
    }
}

#[async_trait]
impl Connection for ClickHouseConnection {
    async fn init_watermark(
        &mut self,
        pipeline_task: &str,
        checkpoint_hi_inclusive: Option<u64>,
    ) -> anyhow::Result<Option<InitWatermark>> {
        if let Some(existing) = self.committer_watermark(pipeline_task).await? {
            return Ok(Some(InitWatermark {
                checkpoint_hi_inclusive: Some(existing.checkpoint_hi_inclusive),
                reader_lo: None,
            }));
        }

        let Some(hi) = checkpoint_hi_inclusive else {
            return Ok(None);
        };

        let mut inserter = self.client.inserter("watermarks")?;
        inserter.write(&WatermarkRow {
            pipeline: pipeline_task.to_string(),
            epoch_hi_inclusive: 0,
            checkpoint_hi_inclusive: hi,
            tx_hi: 0,
            timestamp_ms_hi_inclusive: 0,
            reader_lo: hi.saturating_add(1),
            pruner_hi: 0,
            pruner_timestamp: 0,
            chain_id: String::new(),
        })?;
        inserter.end().await?;

        Ok(Some(InitWatermark {
            checkpoint_hi_inclusive: Some(hi),
            reader_lo: None,
        }))
    }

    async fn accepts_chain_id(
        &mut self,
        pipeline_task: &str,
        chain_id: [u8; 32],
    ) -> anyhow::Result<bool> {
        let hex = hex::encode(chain_id);
        let existing: Option<String> = self
            .client
            .query(
                "SELECT chain_id FROM watermarks FINAL WHERE pipeline = ? LIMIT 1",
            )
            .bind(pipeline_task)
            .fetch_optional()
            .await?;

        match existing {
            Some(stored) if stored.is_empty() => {
                self.client
                    .query("ALTER TABLE watermarks UPDATE chain_id = ? WHERE pipeline = ?")
                    .bind(&hex)
                    .bind(pipeline_task)
                    .execute()
                    .await?;
                Ok(true)
            }
            Some(stored) => Ok(stored == hex),
            None => {
                let mut inserter = self.client.inserter("watermarks")?;
                inserter.write(&WatermarkRow {
                    pipeline: pipeline_task.to_string(),
                    epoch_hi_inclusive: 0,
                    checkpoint_hi_inclusive: 0,
                    tx_hi: 0,
                    timestamp_ms_hi_inclusive: 0,
                    reader_lo: 0,
                    pruner_hi: 0,
                    pruner_timestamp: 0,
                    chain_id: hex,
                })?;
                inserter.end().await?;
                Ok(true)
            }
        }
    }

    async fn committer_watermark(
        &mut self,
        pipeline_task: &str,
    ) -> anyhow::Result<Option<CommitterWatermark>> {
        let row: Option<(u64, u64, u64, u64)> = self
            .client
            .query(
                "SELECT epoch_hi_inclusive, checkpoint_hi_inclusive, tx_hi, timestamp_ms_hi_inclusive \
                 FROM watermarks FINAL WHERE pipeline = ? LIMIT 1",
            )
            .bind(pipeline_task)
            .fetch_optional()
            .await?;
        Ok(row.map(
            |(epoch_hi, checkpoint_hi, tx_hi, timestamp_hi)| CommitterWatermark {
                epoch_hi_inclusive: epoch_hi,
                checkpoint_hi_inclusive: checkpoint_hi,
                tx_hi,
                timestamp_ms_hi_inclusive: timestamp_hi,
            },
        ))
    }

    async fn set_committer_watermark(
        &mut self,
        pipeline_task: &str,
        watermark: CommitterWatermark,
    ) -> anyhow::Result<bool> {
        let existing = self.committer_watermark(pipeline_task).await?;
        if let Some(ex) = existing {
            if watermark.checkpoint_hi_inclusive <= ex.checkpoint_hi_inclusive {
                return Ok(false);
            }
        }

        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let chain_id: String = self
            .client
            .query("SELECT chain_id FROM watermarks FINAL WHERE pipeline = ? LIMIT 1")
            .bind(pipeline_task)
            .fetch_optional()
            .await?
            .unwrap_or_default();

        let mut inserter = self.client.inserter("watermarks")?;
        inserter.write(&WatermarkRow {
            pipeline: pipeline_task.to_string(),
            epoch_hi_inclusive: watermark.epoch_hi_inclusive,
            checkpoint_hi_inclusive: watermark.checkpoint_hi_inclusive,
            tx_hi: watermark.tx_hi,
            timestamp_ms_hi_inclusive: watermark.timestamp_ms_hi_inclusive,
            reader_lo: watermark.checkpoint_hi_inclusive.saturating_add(1),
            pruner_hi: 0,
            pruner_timestamp: now_ms,
            chain_id,
        })?;
        inserter.end().await?;
        Ok(true)
    }
}

#[async_trait]
impl SequentialConnection for ClickHouseConnection {}
