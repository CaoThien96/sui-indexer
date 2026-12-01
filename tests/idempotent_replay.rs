//! Idempotent replay: same EventID twice ⇒ one logical row / no duplicate pages.
use std::fs;
use std::path::PathBuf;

use sui_indexer::allowlist::EventAllowlist;
use sui_indexer::ingest::{commit_checkpoint, CheckpointFixture};
use sui_indexer::rpc::{handle_query_events, QueryEventsParams};
use sui_indexer::store::{EventStore, MemoryEventStore};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[tokio::test]
async fn replay_does_not_duplicate_page_rows() {
    let allowlist = EventAllowlist {
        move_event_types: vec!["0xfixture::demo::DemoEvent".into()],
    };
    let store = MemoryEventStore::new();
    let fixture: CheckpointFixture = serde_json::from_str(
        &fs::read_to_string(fixtures_dir().join("checkpoints/mixed_allowlist.json")).unwrap(),
    )
    .unwrap();

    let first = commit_checkpoint(&store, &allowlist, &fixture)
        .await
        .unwrap();
    let second = commit_checkpoint(&store, &allowlist, &fixture)
        .await
        .unwrap();
    assert_eq!(first, 3);
    assert_eq!(second, 0, "replay must insert zero new rows");
    assert_eq!(
        store
            .count_by_type("0xfixture::demo::DemoEvent")
            .await
            .unwrap(),
        3
    );

    let page = handle_query_events(
        &store,
        &allowlist,
        &QueryEventsParams {
            query: serde_json::json!({"MoveEventType": "0xfixture::demo::DemoEvent"}),
            cursor: None,
            limit: Some(50),
            descending_order: Some(false),
        },
    )
    .await
    .unwrap();

    let mut ids: Vec<_> = page
        .data
        .iter()
        .map(|e| (e.cursor.tx_digest.clone(), e.cursor.event_seq.clone()))
        .collect();
    let before = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(before, ids.len(), "page must not contain duplicate EventIDs");
}
