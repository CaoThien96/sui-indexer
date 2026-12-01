-- ClickHouse DDL for selective Move-event indexer (append-only events)
-- Watermark fields may advance - event payload columns are never UPDATEd

CREATE TABLE IF NOT EXISTS watermarks
(
    pipeline String,
    epoch_hi_inclusive UInt64,
    checkpoint_hi_inclusive UInt64,
    tx_hi UInt64,
    timestamp_ms_hi_inclusive UInt64,
    reader_lo UInt64,
    pruner_hi UInt64,
    pruner_timestamp UInt64,
    chain_id String DEFAULT ''
)
ENGINE = ReplacingMergeTree(pruner_timestamp)
ORDER BY pipeline;

CREATE TABLE IF NOT EXISTS indexed_events
(
    event_type String,
    tx_digest String,
    event_seq UInt64,
    package_id String,
    transaction_module String,
    sender String,
    timestamp_ms Nullable(String),
    bcs String,
    parsed_json String,
    checkpoint UInt64
)
ENGINE = ReplacingMergeTree(checkpoint)
ORDER BY (event_type, tx_digest, event_seq);

ALTER TABLE watermarks ADD COLUMN IF NOT EXISTS chain_id String DEFAULT '';
