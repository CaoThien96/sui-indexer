//! Cursor parity: our pages match golden EventID fixtures for the same event set.
use std::fs;
use std::path::PathBuf;

use serde::Deserialize;
use sui_indexer::allowlist::EventAllowlist;
use sui_indexer::ingest::{commit_checkpoint, CheckpointFixture};
use sui_indexer::rpc::{handle_query_events, QueryEventsParams};
use sui_indexer::store::{EventCursor, MemoryEventStore};

#[derive(Debug, Deserialize)]
struct GoldenPage {
    #[serde(rename = "MoveEventType")]
    move_event_type: String,
    limit: u32,
    descending_order: bool,
    cursor: Option<EventCursor>,
    expected: ExpectedPage,
}

#[derive(Debug, Deserialize)]
struct ExpectedPage {
    data: Vec<EventCursor>,
    #[serde(rename = "nextCursor")]
    next_cursor: Option<EventCursor>,
    #[serde(rename = "hasNextPage")]
    has_next_page: bool,
}

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[tokio::test]
async fn pages_match_golden_event_ids() {
    let allowlist = EventAllowlist {
        move_event_types: vec!["0xfixture::demo::DemoEvent".into()],
    };
    let store = MemoryEventStore::new();
    let fixture: CheckpointFixture = serde_json::from_str(
        &fs::read_to_string(fixtures_dir().join("checkpoints/mixed_allowlist.json")).unwrap(),
    )
    .unwrap();
    commit_checkpoint(&store, &allowlist, &fixture)
        .await
        .unwrap();

    for name in ["demo_type_page1.json", "demo_type_page2.json"] {
        let golden: GoldenPage = serde_json::from_str(
            &fs::read_to_string(fixtures_dir().join("query_events").join(name)).unwrap(),
        )
        .unwrap();
        let page = handle_query_events(
            &store,
            &allowlist,
            &QueryEventsParams {
                query: serde_json::json!({ "MoveEventType": golden.move_event_type }),
                cursor: golden.cursor.clone(),
                limit: Some(golden.limit),
                descending_order: Some(golden.descending_order),
            },
        )
        .await
        .unwrap();

        let got: Vec<EventCursor> = page.data.iter().map(|e| e.cursor.clone()).collect();
        assert_eq!(got, golden.expected.data, "event IDs mismatch in {name}");
        assert_eq!(
            page.next_cursor, golden.expected.next_cursor,
            "nextCursor mismatch in {name}"
        );
        assert_eq!(
            page.has_next_page, golden.expected.has_next_page,
            "hasNextPage mismatch in {name}"
        );
    }
}
