mod server;

pub use server::{serve, AppState};

use serde::{Deserialize, Serialize};

use crate::allowlist::EventAllowlist;
use crate::store::{query_move_event_type, EventCursor, EventStore};

pub use crate::store::QueryEventsPage;

/// JSON-RPC `suix_queryEvents` request params (legacy shape; behavioral parity target).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryEventsParams {
    pub query: serde_json::Value,
    pub cursor: Option<EventCursor>,
    pub limit: Option<u32>,
    pub descending_order: Option<bool>,
}

#[derive(Debug, thiserror::Error)]
pub enum QueryEventsError {
    #[error("method/filter not supported in v1")]
    UnsupportedFilter,
    #[error(transparent)]
    Store(#[from] anyhow::Error),
}

/// Dispatch `suix_queryEvents` against the store + allowlist.
pub async fn handle_query_events(
    store: &dyn EventStore,
    allowlist: &EventAllowlist,
    params: &QueryEventsParams,
) -> Result<QueryEventsPage, QueryEventsError> {
    let limit = params.limit.unwrap_or(50).min(1000);
    let descending = params.descending_order.unwrap_or(false);
    let cursor = params.cursor.as_ref();

    if let Some(t) = params.query.get("MoveEventType").and_then(|v| v.as_str()) {
        if !allowlist.contains_type(t) {
            return Ok(QueryEventsPage::empty());
        }
        return Ok(query_move_event_type(store, t, cursor, limit, descending).await?);
    }

    if let Some(module) = params.query.get("MoveEventModule") {
        let package = module
            .get("package")
            .and_then(|v| v.as_str())
            .ok_or(QueryEventsError::UnsupportedFilter)?;
        let mod_name = module
            .get("module")
            .and_then(|v| v.as_str())
            .ok_or(QueryEventsError::UnsupportedFilter)?;
        let types = allowlist.matches_module(package, mod_name);
        if types.is_empty() {
            return Ok(QueryEventsPage::empty());
        }
        // v1: intersect allowlist ∩ module by querying each type and merging by EventID order.
        let mut merged = Vec::new();
        for t in types {
            let page = query_move_event_type(store, &t, None, 10_000, false).await?;
            merged.extend(page.data);
        }
        merged.sort_by(|a, b| a.cursor.cmp(&b.cursor));
        if descending {
            merged.reverse();
        }
        let filtered: Vec<_> = merged
            .into_iter()
            .filter(|e| match cursor {
                None => true,
                Some(c) if descending => e.cursor < *c,
                Some(c) => e.cursor > *c,
            })
            .collect();
        let has_next_page = filtered.len() > limit as usize;
        let data: Vec<_> = filtered.into_iter().take(limit as usize).collect();
        let next_cursor = if has_next_page {
            data.last().map(|e| e.cursor.clone())
        } else {
            None
        };
        return Ok(QueryEventsPage {
            data,
            next_cursor,
            has_next_page,
        });
    }

    Err(QueryEventsError::UnsupportedFilter)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MemoryEventStore;
    use serde_json::json;

    #[test]
    fn empty_page_has_no_next() {
        let p = QueryEventsPage::empty();
        assert!(!p.has_next_page);
        assert!(p.next_cursor.is_none());
        assert!(p.data.is_empty());
    }

    #[test]
    fn page_json_uses_public_field_names() {
        let json = serde_json::to_string(&QueryEventsPage::empty()).unwrap();
        assert!(json.contains("nextCursor"));
        assert!(json.contains("hasNextPage"));
    }

    #[tokio::test]
    async fn out_of_allowlist_returns_empty_page() {
        let store = MemoryEventStore::new();
        let allowlist = EventAllowlist {
            move_event_types: vec!["0x1::a::E".into()],
        };
        let page = handle_query_events(
            &store,
            &allowlist,
            &QueryEventsParams {
                query: json!({"MoveEventType": "0x1::a::Other"}),
                cursor: None,
                limit: Some(10),
                descending_order: Some(false),
            },
        )
        .await
        .unwrap();
        assert_eq!(page, QueryEventsPage::empty());
    }

    #[tokio::test]
    async fn unsupported_filter_errors() {
        let store = MemoryEventStore::new();
        let allowlist = EventAllowlist::empty();
        let err = handle_query_events(
            &store,
            &allowlist,
            &QueryEventsParams {
                query: json!({"Sender": "0x1"}),
                cursor: None,
                limit: None,
                descending_order: None,
            },
        )
        .await
        .unwrap_err();
        assert!(matches!(err, QueryEventsError::UnsupportedFilter));
    }
}
