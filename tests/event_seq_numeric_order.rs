//! Proof: EventSeq pagination is numeric, not lexicographic (seq 2,10,9).
use sui_indexer::store::{
    query_move_event_type, EventCursor, EventStore, MemoryEventStore, StoredEvent,
};

fn ev(seq: &str) -> StoredEvent {
    StoredEvent {
        cursor: EventCursor {
            tx_digest: "txA".into(),
            event_seq: seq.into(),
        },
        event_type: "0xfixture::demo::DemoEvent".into(),
        package_id: "0xfixture".into(),
        transaction_module: "demo".into(),
        sender: "0xs".into(),
        timestamp_ms: Some("1".into()),
        bcs: "00".into(),
        parsed_json: serde_json::json!({}),
        checkpoint: 1,
    }
}

#[tokio::test]
async fn multi_digit_event_seq_orders_numerically() {
    let store = MemoryEventStore::new();
    store
        .insert_events(&[ev("2"), ev("10"), ev("9")])
        .await
        .unwrap();
    let page = query_move_event_type(&store, "0xfixture::demo::DemoEvent", None, 10, false)
        .await
        .unwrap();
    let seqs: Vec<_> = page
        .data
        .iter()
        .map(|e| e.cursor.event_seq.as_str())
        .collect();
    assert_eq!(
        seqs,
        vec!["2", "9", "10"],
        "lexicographic order would be 10,2,9"
    );
}
