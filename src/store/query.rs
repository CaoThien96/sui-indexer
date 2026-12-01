use serde::{Deserialize, Serialize};

use crate::store::{EventCursor, EventStore, StoredEvent};

/// Public-node wire event for `suix_queryEvents` (`id` EventID; no internal checkpoint).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WireEvent {
    pub id: EventCursor,
    #[serde(rename = "packageId")]
    pub package_id: String,
    #[serde(rename = "transactionModule")]
    pub transaction_module: String,
    pub sender: String,
    #[serde(rename = "type")]
    pub event_type: String,
    #[serde(rename = "parsedJson")]
    pub parsed_json: serde_json::Value,
    pub bcs: String,
    #[serde(rename = "timestampMs", skip_serializing_if = "Option::is_none")]
    pub timestamp_ms: Option<String>,
}

impl From<&StoredEvent> for WireEvent {
    fn from(e: &StoredEvent) -> Self {
        Self {
            id: e.cursor.clone(),
            package_id: e.package_id.clone(),
            transaction_module: e.transaction_module.clone(),
            sender: e.sender.clone(),
            event_type: e.event_type.clone(),
            parsed_json: e.parsed_json.clone(),
            bcs: e.bcs.clone(),
            timestamp_ms: e.timestamp_ms.clone(),
        }
    }
}

/// JSON-RPC `suix_queryEvents` page result.
#[derive(Debug, Clone, PartialEq)]
pub struct QueryEventsPage {
    pub data: Vec<StoredEvent>,
    pub next_cursor: Option<EventCursor>,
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

impl Serialize for QueryEventsPage {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut state = serializer.serialize_struct("QueryEventsPage", 3)?;
        let wire: Vec<WireEvent> = self.data.iter().map(WireEvent::from).collect();
        state.serialize_field("data", &wire)?;
        state.serialize_field("nextCursor", &self.next_cursor)?;
        state.serialize_field("hasNextPage", &self.has_next_page)?;
        state.end()
    }
}

impl<'de> Deserialize<'de> for QueryEventsPage {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Raw {
            data: Vec<StoredEvent>,
            #[serde(rename = "nextCursor")]
            next_cursor: Option<EventCursor>,
            #[serde(rename = "hasNextPage")]
            has_next_page: bool,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            data: raw.data,
            next_cursor: raw.next_cursor,
            has_next_page: raw.has_next_page,
        })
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
                ev(t, "txB", "0", 2),
            ])
            .await
            .unwrap();

        let page = query_move_event_type(&store, t, None, 2, false)
            .await
            .unwrap();
        assert_eq!(page.data.len(), 2);
        assert!(page.has_next_page);

        let page2 = query_move_event_type(&store, t, page.next_cursor.as_ref(), 2, false)
            .await
            .unwrap();
        assert_eq!(page2.data.len(), 1);
        assert!(!page2.has_next_page);
    }

    #[tokio::test]
    async fn numeric_event_seq_order_not_lexicographic() {
        let store = MemoryEventStore::new();
        let t = "0x1::m::E";
        store
            .insert_events(&[ev(t, "txA", "2", 1), ev(t, "txA", "10", 1), ev(t, "txA", "9", 1)])
            .await
            .unwrap();
        let page = query_move_event_type(&store, t, None, 10, false)
            .await
            .unwrap();
        let seqs: Vec<_> = page
            .data
            .iter()
            .map(|e| e.cursor.event_seq.as_str())
            .collect();
        assert_eq!(seqs, vec!["2", "9", "10"]);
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

    #[test]
    fn page_wire_uses_id_and_hides_checkpoint() {
        let page = QueryEventsPage {
            data: vec![ev("0x1::m::E", "txA", "0", 42)],
            next_cursor: Some(EventCursor {
                tx_digest: "txA".into(),
                event_seq: "0".into(),
            }),
            has_next_page: true,
        };
        let json = serde_json::to_value(&page).unwrap();
        let first = &json["data"][0];
        assert!(first.get("id").is_some());
        assert!(first.get("cursor").is_none());
        assert!(first.get("checkpoint").is_none());
        assert_eq!(first["id"]["txDigest"], "txA");
        assert_eq!(json["hasNextPage"], true);
        assert_eq!(json["nextCursor"]["eventSeq"], "0");
    }
}
