use serde::{Deserialize, Serialize};

use crate::store::{EventCursor, EventStore, StoredEvent};

/// JSON-RPC `suix_queryEvents` page result (owned by store so rpc can re-export).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueryEventsPage {
    pub data: Vec<StoredEvent>,
    #[serde(rename = "nextCursor")]
    pub next_cursor: Option<EventCursor>,
    #[serde(rename = "hasNextPage")]
    pub has_next_page: bool,
}

impl QueryEventsPage {
    pub fn empty() -> Self {
        Self {
            data: Vec::new(),
            next_cursor: None,
            has_next_page: false,
        }
    }
}

/// Keyset page for one Move event type. Never returns duplicate EventIDs.
pub async fn query_move_event_type(
    store: &dyn EventStore,
    event_type: &str,
    cursor: Option<&EventCursor>,
    limit: u32,
    descending: bool,
) -> anyhow::Result<QueryEventsPage> {
    let limit = limit.max(1) as usize;
    // Fetch one extra to decide hasNextPage without a second round-trip.
    let mut rows = store
        .get_by_type(event_type, cursor, limit + 1, descending)
        .await?;

    let has_next_page = rows.len() > limit;
    if has_next_page {
        rows.truncate(limit);
    }

    let next_cursor = if has_next_page {
        rows.last().map(|e| e.cursor.clone())
    } else {
        None
    };

    Ok(QueryEventsPage {
        data: rows,
        next_cursor,
        has_next_page,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{EventCursor, MemoryEventStore, StoredEvent};
    use serde_json::json;

    fn ev(type_: &str, digest: &str, seq: &str, checkpoint: u64) -> StoredEvent {
        StoredEvent {
            cursor: EventCursor {
                tx_digest: digest.into(),
                event_seq: seq.into(),
            },
            event_type: type_.into(),
            package_id: "0x1".into(),
            transaction_module: "m".into(),
            sender: "0x2".into(),
            timestamp_ms: Some("1".into()),
            bcs: "00".into(),
            parsed_json: json!({}),
            checkpoint,
        }
    }

    #[tokio::test]
    async fn ascending_keyset_no_duplicates() {
        let store = MemoryEventStore::new();
        let t = "0x1::m::E";
        store
            .insert_events(&[
                ev(t, "txA", "0", 1),
                ev(t, "txA", "1", 1),
                ev(t, "txB", "0", 2),
                ev(t, "txB", "0", 2), // idempotent replay
            ])
            .await
            .unwrap();

        let page = query_move_event_type(&store, t, None, 2, false)
            .await
            .unwrap();
        assert_eq!(page.data.len(), 2);
        assert!(page.has_next_page);
        assert_eq!(
            page.next_cursor.as_ref().unwrap().tx_digest,
            page.data[1].cursor.tx_digest
        );

        let page2 = query_move_event_type(&store, t, page.next_cursor.as_ref(), 2, false)
            .await
            .unwrap();
        assert_eq!(page2.data.len(), 1);
        assert!(!page2.has_next_page);

        let all_ids: Vec<_> = page
            .data
            .iter()
            .chain(page2.data.iter())
            .map(|e| (e.cursor.tx_digest.clone(), e.cursor.event_seq.clone()))
            .collect();
        let mut uniq = all_ids.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(all_ids.len(), uniq.len());
    }

    #[tokio::test]
    async fn descending_orders_newest_first() {
        let store = MemoryEventStore::new();
        let t = "0x1::m::E";
        store
            .insert_events(&[ev(t, "txA", "0", 1), ev(t, "txB", "0", 2)])
            .await
            .unwrap();
        let page = query_move_event_type(&store, t, None, 10, true)
            .await
            .unwrap();
        assert_eq!(page.data[0].cursor.tx_digest, "txB");
        assert_eq!(page.data[1].cursor.tx_digest, "txA");
    }
}
