use std::collections::HashMap;
use std::sync::RwLock;

use async_trait::async_trait;

use super::{EventCursor, EventStore, StoredEvent};

/// In-process append-only store with commit-path dedupe on EventID.
/// Used for Proof tests and as the default when ClickHouse is unavailable.
#[derive(Debug, Default)]
pub struct MemoryEventStore {
    events: RwLock<HashMap<(String, String), StoredEvent>>,
    watermarks: RwLock<HashMap<String, u64>>,
}

impl MemoryEventStore {
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl EventStore for MemoryEventStore {
    async fn insert_events(&self, events: &[StoredEvent]) -> anyhow::Result<usize> {
        let mut map = self.events.write().expect("memory store lock");
        let mut inserted = 0usize;
        for event in events {
            let key = (
                event.cursor.tx_digest.clone(),
                event.cursor.event_seq.clone(),
            );
            if map.contains_key(&key) {
                continue;
            }
            map.insert(key, event.clone());
            inserted += 1;
        }
        Ok(inserted)
    }

    async fn get_by_type(
        &self,
        event_type: &str,
        cursor: Option<&EventCursor>,
        limit: usize,
        descending: bool,
    ) -> anyhow::Result<Vec<StoredEvent>> {
        let map = self.events.read().expect("memory store lock");
        let mut matched: Vec<StoredEvent> = map
            .values()
            .filter(|e| e.event_type == event_type)
            .cloned()
            .collect();

        // Ord on EventCursor uses numeric eventSeq.
        matched.sort_by(|a, b| a.cursor.cmp(&b.cursor));
        if descending {
            matched.reverse();
        }

        let filtered: Vec<StoredEvent> = matched
            .into_iter()
            .filter(|e| match cursor {
                None => true,
                Some(c) if descending => e.cursor < *c,
                Some(c) => e.cursor > *c,
            })
            .take(limit)
            .collect();

        Ok(filtered)
    }

    async fn count_by_type(&self, event_type: &str) -> anyhow::Result<usize> {
        let map = self.events.read().expect("memory store lock");
        Ok(map.values().filter(|e| e.event_type == event_type).count())
    }

    async fn set_watermark(
        &self,
        pipeline: &str,
        checkpoint_hi_inclusive: u64,
    ) -> anyhow::Result<()> {
        let mut wm = self.watermarks.write().expect("memory store lock");
        let entry = wm.entry(pipeline.to_string()).or_insert(0);
        if checkpoint_hi_inclusive > *entry {
            *entry = checkpoint_hi_inclusive;
        }
        Ok(())
    }

    async fn get_watermark(&self, pipeline: &str) -> anyhow::Result<Option<u64>> {
        let wm = self.watermarks.read().expect("memory store lock");
        Ok(wm.get(pipeline).copied())
    }
}
