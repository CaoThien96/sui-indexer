use serde::{Deserialize, Serialize};

use crate::store::{EventCursor, StoredEvent};

/// JSON-RPC `suix_queryEvents` request params (legacy shape; behavioral parity target).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryEventsParams {
    pub query: serde_json::Value,
    pub cursor: Option<EventCursor>,
    pub limit: Option<u32>,
    pub descending_order: Option<bool>,
}

/// JSON-RPC `suix_queryEvents` page result.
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
