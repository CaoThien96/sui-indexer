//! Allowlist ingest: mixed checkpoint commits only designated types.
use std::fs;
use std::path::PathBuf;

use sui_indexer::allowlist::EventAllowlist;
use sui_indexer::ingest::{commit_checkpoint, CheckpointFixture};
use sui_indexer::store::{EventStore, MemoryEventStore};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[tokio::test]
async fn mixed_checkpoint_keeps_only_allowlisted_types() {
    let allowlist = EventAllowlist {
        move_event_types: vec!["0xfixture::demo::DemoEvent".into()],
    };
    let store = MemoryEventStore::new();
    let fixture: CheckpointFixture = serde_json::from_str(
        &fs::read_to_string(fixtures_dir().join("checkpoints/mixed_allowlist.json")).unwrap(),
    )
    .unwrap();

    let inserted = commit_checkpoint(&store, &allowlist, &fixture)
        .await
        .unwrap();
    assert_eq!(inserted, 3);
    assert_eq!(
        store
            .count_by_type("0xfixture::demo::DemoEvent")
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        store.count_by_type("0xother::x::Ignored").await.unwrap(),
        0,
        "non-allowlisted type must never be committed"
    );
}

#[tokio::test]
async fn empty_allowlist_ingests_nothing() {
    let allowlist = EventAllowlist::empty();
    let store = MemoryEventStore::new();
    let fixture: CheckpointFixture = serde_json::from_str(
        &fs::read_to_string(fixtures_dir().join("checkpoints/mixed_allowlist.json")).unwrap(),
    )
    .unwrap();
    let inserted = commit_checkpoint(&store, &allowlist, &fixture)
        .await
        .unwrap();
    assert_eq!(inserted, 0);
}
