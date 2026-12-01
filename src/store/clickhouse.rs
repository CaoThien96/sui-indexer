//! ClickHouse BYOS store (Mysten clickhouse-sui-indexer pattern: client + DDL + watermarks).

use async_trait::async_trait;
use clickhouse::{Client, Row};
use serde::{Deserialize, Serialize};
use url::Url;

use super::{EventCursor, EventStore, StoredEvent};

pub const SCHEMA_SQL: &str = include_str!("schema.sql");

#[derive(Clone)]
pub struct ClickHouseStore {
    client: Client,
}

#[derive(Row, Serialize, Deserialize, Debug, Clone)]
struct EventRow {
    event_type: String,
    tx_digest: String,
    event_seq: String,
    package_id: String,
    transaction_module: String,
    sender: String,
    timestamp_ms: Option<String>,
    bcs: String,
    parsed_json: String,
    checkpoint: u64,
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
}

impl ClickHouseStore {
    pub fn new(url: &Url) -> Self {
        let client = Client::default().with_url(url.as_str());
        Self { client }
    }

    pub fn from_url_str(url: &str) -> anyhow::Result<Self> {
        let url = Url::parse(url)?;
        Ok(Self::new(&url))
    }

    pub async fn create_tables_if_not_exists(&self) -> anyhow::Result<()> {
        for stmt in SCHEMA_SQL
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with("--"))
        {
            // Strip leading SQL comment lines inside a statement block.
            let cleaned: String = stmt
                .lines()
                .filter(|l| !l.trim_start().starts_with("--"))
                .collect::<Vec<_>>()
                .join("\n");
            let cleaned = cleaned.trim();
            if cleaned.is_empty() {
                continue;
            }
            self.client.query(cleaned).execute().await?;
        }
        Ok(())
    }

    pub fn client(&self) -> &Client {
        &self.client
    }
}

impl From<&StoredEvent> for EventRow {
    fn from(e: &StoredEvent) -> Self {
        Self {
            event_type: e.event_type.clone(),
            tx_digest: e.cursor.tx_digest.clone(),
            event_seq: e.cursor.event_seq.clone(),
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

impl TryFrom<EventRow> for StoredEvent {
    type Error = anyhow::Error;

    fn try_from(r: EventRow) -> Result<Self, Self::Error> {
        let parsed_json = serde_json::from_str(&r.parsed_json).unwrap_or(serde_json::Value::Null);
        Ok(Self {
            cursor: EventCursor {
                tx_digest: r.tx_digest,
                event_seq: r.event_seq,
            },
            event_type: r.event_type,
            package_id: r.package_id,
            transaction_module: r.transaction_module,
            sender: r.sender,
            timestamp_ms: r.timestamp_ms,
            bcs: r.bcs,
            parsed_json,
            checkpoint: r.checkpoint,
        })
    }
}

#[async_trait]
impl EventStore for ClickHouseStore {
    async fn insert_events(&self, events: &[StoredEvent]) -> anyhow::Result<usize> {
        if events.is_empty() {
            return Ok(0);
        }

        // Commit-path dedupe: skip EventIDs already present (ReplacingMergeTree is eventual).
        let mut to_insert = Vec::new();
        for event in events {
            let exists: u8 = self
                .client
                .query(
                    "SELECT 1 FROM indexed_events FINAL \
                     WHERE tx_digest = ? AND event_seq = ? LIMIT 1",
                )
                .bind(&event.cursor.tx_digest)
                .bind(&event.cursor.event_seq)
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

    async fn get_by_type(
        &self,
        event_type: &str,
        cursor: Option<&EventCursor>,
        limit: usize,
        descending: bool,
    ) -> anyhow::Result<Vec<StoredEvent>> {
        let order = if descending {
            "ORDER BY tx_digest DESC, event_seq DESC"
        } else {
            "ORDER BY tx_digest ASC, event_seq ASC"
        };

        let sql = match (cursor, descending) {
            (None, _) => format!(
                "SELECT event_type, tx_digest, event_seq, package_id, transaction_module, \
                 sender, timestamp_ms, bcs, parsed_json, checkpoint \
                 FROM indexed_events FINAL \
                 WHERE event_type = ? {order} LIMIT ?"
            ),
            (Some(_), false) => format!(
                "SELECT event_type, tx_digest, event_seq, package_id, transaction_module, \
                 sender, timestamp_ms, bcs, parsed_json, checkpoint \
                 FROM indexed_events FINAL \
                 WHERE event_type = ? \
                   AND (tx_digest > ? OR (tx_digest = ? AND event_seq > ?)) \
                 {order} LIMIT ?"
            ),
            (Some(_), true) => format!(
                "SELECT event_type, tx_digest, event_seq, package_id, transaction_module, \
                 sender, timestamp_ms, bcs, parsed_json, checkpoint \
                 FROM indexed_events FINAL \
                 WHERE event_type = ? \
                   AND (tx_digest < ? OR (tx_digest = ? AND event_seq < ?)) \
                 {order} LIMIT ?"
            ),
        };

        let mut query = self.client.query(&sql).bind(event_type);
        if let Some(c) = cursor {
            query = query
                .bind(&c.tx_digest)
                .bind(&c.tx_digest)
                .bind(&c.event_seq);
        }
        query = query.bind(limit as u64);

        let rows = query.fetch_all::<EventRow>().await?;
        rows.into_iter().map(StoredEvent::try_from).collect()
    }

    async fn count_by_type(&self, event_type: &str) -> anyhow::Result<usize> {
        let count: u64 = self
            .client
            .query("SELECT count() FROM indexed_events FINAL WHERE event_type = ?")
            .bind(event_type)
            .fetch_one()
            .await?;
        Ok(count as usize)
    }

    async fn set_watermark(
        &self,
        pipeline: &str,
        checkpoint_hi_inclusive: u64,
    ) -> anyhow::Result<()> {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let mut inserter = self.client.inserter("watermarks")?;
        inserter.write(&WatermarkRow {
            pipeline: pipeline.to_string(),
            epoch_hi_inclusive: 0,
            checkpoint_hi_inclusive,
            tx_hi: 0,
            timestamp_ms_hi_inclusive: 0,
            reader_lo: checkpoint_hi_inclusive.saturating_add(1),
            pruner_hi: 0,
            pruner_timestamp: now_ms,
        })?;
        inserter.end().await?;
        Ok(())
    }

    async fn get_watermark(&self, pipeline: &str) -> anyhow::Result<Option<u64>> {
        let row: Option<u64> = self
            .client
            .query(
                "SELECT checkpoint_hi_inclusive FROM watermarks FINAL \
                 WHERE pipeline = ? LIMIT 1",
            )
            .bind(pipeline)
            .fetch_optional()
            .await?;
        Ok(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn ddl_and_watermark_smoke() {
        let url = std::env::var("CLICKHOUSE_URL").unwrap_or_else(|_| "http://127.0.0.1:8123".into());
        let Ok(store) = ClickHouseStore::from_url_str(&url) else {
            return;
        };
        if store.create_tables_if_not_exists().await.is_err() {
            // ClickHouse not reachable in this environment.
            return;
        }
        store.set_watermark("events", 42).await.unwrap();
        let wm = store.get_watermark("events").await.unwrap();
        assert_eq!(wm, Some(42));
    }
}
