# Spec: Replace GraphQL event reads with selective custom indexer  (from intent.md 2026-12-01)

Updated: 2026-12-01 — store re-compare after Boss: event rows are append-only / never updated.

## Data shape

Core types (Rust, already scaffolded under `src/`):

- `EventAllowlist { move_event_types: Vec<String> }` — exact Move event type tags permitted for ingest. Empty allowlist ⇒ ingest nothing. Membership is exact string match on the event `type` tag for v1.
- `EventCursor { txDigest, eventSeq }` — legacy JSON-RPC `EventID`. Total order for pagination: ascending = older→newer as on public nodes using `(txDigest, eventSeq)` opaque resume; readers must pass `nextCursor` unchanged.
- `StoredEvent` — one allowlisted chain event: cursor, `type`, `packageId`, `transactionModule`, `sender`, `timestampMs?`, `bcs`, `parsedJson`, `checkpoint`. **Immutable after insert** (Boss: event data never needs update). Crash replay may re-insert the same EventID; that is idempotent ingest, not an in-place payload update.
- `QueryEventsPage { data, nextCursor, hasNextPage }` — `suix_queryEvents` result page.

### Store recommendation (after re-compare)

**Winner: ClickHouse** (MergeTree / ReplacingMergeTree) via framework **BYOS** (`Store` + `Connection`), modeled on MystenLabs `examples/rust/clickhouse-sui-indexer`.

Boss fact treated as hard input: `StoredEvent` rows are append-only. Watermarks/checkpoints may still advance (framework watermark APIs); do not invent update requirements for event payloads.

#### Comparison

| Criterion | PostgreSQL + Diesel (`IndexerCluster` default) | ClickHouse (BYOS; official Sui example) | RocksDB (BYOS, embedded) |
| --- | --- | --- | --- |
| Append-only / immutable events | Works (INSERT + UNIQUE); engine is general-purpose OLTP, not specialized for immutable logs | **Best fit** — columnar MergeTree designed for append-heavy immutable facts | Append OK; you own compaction and secondary indexes |
| `MoveEventType` + EventID cursor pages | Excellent B-tree keyset pagination; easiest strict page parity | Strong: `ORDER BY (event_type, tx_digest, event_seq)` + keyset `WHERE` / `LIMIT`; must fix digest/seq types and sort to match fixtures | Possible with custom indexes; large DIY surface for RPC pagination |
| High-volume filtered reads | Fine until table+index pressure; vertical scale / partitioning needed later | **Best fit** for “very large” selective scans on few columns | Weak for multi-reader analytical volume without extra layers |
| Framework ops / complexity | Lowest: `IndexerCluster`, Diesel migrations, docs path | Medium: manual `Indexer` + BYOS watermarks; **bounded by official ClickHouse example** | Highest: no first-party event/RPC example; watermark + query engine all custom |
| Cost of leaving framework default | N/A (is the default) | Pay BYOS once; reuse Mysten sample patterns for watermarks/commits | Pay full storage stack; little reuse |
| Idempotent ingest `(txDigest, eventSeq)` | Native `UNIQUE` + `ON CONFLICT DO NOTHING` | `ReplacingMergeTree` (or insert-time dedupe) on `(tx_digest, event_seq)`; reads for Proof use deduped view / `FINAL` or app-level distinct so pages never show duplicates | Manual unique key in app or CF |

**Rejected for v1:** SQLite (not serious at very large volume); MongoDB/CouchDB (weaker ordered EventID cursor story than CH/PG for this API).

**Why ClickHouse over Postgres now:** earlier Postgres pick was mostly “framework default,” not workload fit. Workload is selective immutable events + fast filtered+cursor reads at large volume — that matches ClickHouse. Leaving the default is justified because Mysten already documents BYOS and ships a ClickHouse indexer example.

**What would make Postgres win instead:** Boss prioritizes fastest `IndexerCluster` path over volume; or Proof shows ClickHouse dedupe/read-visibility breaks EventID page parity and cannot be fixed cheaply; or team refuses a second ops binary for v1.

**What would make RocksDB win:** single-process embedded deploy with modest volume and no separate DB — not the stated “very large volume” goal.

#### ClickHouse physical design (BUILD)

- Database: one ClickHouse database (local Docker OK for Proof).
- Table `indexed_events` (name may vary):
  - Columns aligned to `StoredEvent` (snake_case in SQL; serde renames on the wire).
  - Engine: `ReplacingMergeTree` (version column = `checkpoint` or ingest timestamp) **or** `MergeTree` plus commit-path dedupe — choose in BUILD; Proof forbids duplicate EventIDs in any returned page.
  - `ORDER BY (event_type, tx_digest, event_seq)` — primary read path for `MoveEventType` + ascending cursor.
  - Descending pages: same order key with reverse keyset predicates (or a documented secondary projection if needed after measure).
- Table `watermarks` — as in Mysten ClickHouse example (pipeline progress). Watermark fields may be updated; **event rows are not**.
- Illegal: committing `event_type ∉ allowlist`; serving duplicate `(tx_digest, event_seq)` in RPC pages; in-place UPDATEs of event payload columns.

Config:

- Allowlist loaded from config file / env (not hardcoded product events). V1 ships with a placeholder list until Boss names the real set; Proof may use a fixture allowlist.
- `CLICKHOUSE_URL` (and optional user/password) in `.env` — never commit secrets.

## Behavior

Acceptance (observable):

1. **Selective ingest**
   - Given allowlist `L` and a checkpoint containing events both in and out of `L`
   - When the indexer processes that checkpoint
   - Then only events with `type ∈ L` exist in the store; a unit/integration test fails if any `type ∉ L` is committed.

2. **`suix_queryEvents` Move-event filter**
   - Given stored events for types in `L`
   - When JSON-RPC `suix_queryEvents` is called with query `{ "MoveEventType": "<t>" }` where `t ∈ L`, optional `cursor`, `limit`, `descending_order`
   - Then the response matches the legacy page shape (`data`, `nextCursor`, `hasNextPage`) and contains only events of type `t`.

3. **Cursor parity**
   - Given a golden fixture set (captured from a public/provider node that still serves `suix_queryEvents`, or recorded EventID pages with known order)
   - When our indexer serves the same MoveEventType filter, limit, and descending flag over an equivalent event set
   - Then page boundaries and `nextCursor` values match the fixture (same EventIDs in the same order; `hasNextPage` agrees). Divergence must be listed in this spec before merge — none expected for v1.

4. **Unsupported / out-of-allowlist queries**
   - `MoveEventType` / `MoveEventModule` outside allowlist → empty page (not an error) for v1; prefer empty page to match “we don’t index it”.
   - Filters beyond Move-event family (`Sender`-only, `TimeRange`-only, `All`, etc.) → explicit JSON-RPC error `method/filter not supported in v1` (not silent wrong data).

5. **Append-only events**
   - Given an already-stored EventID
   - When ingest sees the same event again (replay)
   - Then store remains idempotent (one logical event); payload is not rewritten via UPDATE.

6. **Harness**
   - `make check` is green on the branch.

## Interfaces

Caller usage first:

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "suix_queryEvents",
  "params": [
    { "MoveEventType": "0xpkg::module::EventName" },
    null,
    50,
    false
  ]
}
```

Resume:

```json
"params": [
  { "MoveEventType": "0xpkg::module::EventName" },
  { "txDigest": "<from nextCursor>", "eventSeq": "<from nextCursor>" },
  50,
  false
]
```

Also support `{ "MoveEventModule": { "package": "0x...", "module": "..." } }` for types under that module that are on the allowlist (intersect allowlist ∩ module).

Ingest: `sui-indexer-alt-framework` **sequential** pipeline (v1) with **manual `Indexer` + ClickHouse BYOS** (not `IndexerCluster`). `process()` extracts events and drops non-allowlisted types before rows exist; `commit()` batch-inserts idempotently. Checkpoint source for Proof: public HTTPS testnet checkpoints and/or recorded fixtures; production sources (GCS / fullnode gRPC) are config, not a v1 API promise.

Reference implementation to copy patterns from: `https://github.com/MystenLabs/sui/tree/main/examples/rust/clickhouse-sui-indexer` (Store/Connection/watermarks).

Stack (proposed):

| Layer | Choice | Why |
| --- | --- | --- |
| Language | Rust 2021 | Required by `sui-indexer-alt-framework` |
| Ingest | `sui-indexer-alt-framework` sequential + manual `Indexer` | Official path; BYOS required for non-Postgres |
| Store | **ClickHouse** (MergeTree / ReplacingMergeTree) | Append-only events + high-volume filtered+cursor reads; official Sui example |
| Read API | JSON-RPC method `suix_queryEvents` on a small HTTP server | Drop-in for callers replacing GraphQL event reads for this slice |
| Parity oracle | Fixtures (+ optional live provider JSON-RPC) | Foundation Mainnet fullnodes no longer serve JSON-RPC |

## Non-goals

- Full-chain / all-event indexing
- GraphQL compatibility layer
- Other JSON-RPC methods beyond `suix_queryEvents` for this slice
- Production cutover / traffic switch (H4)
- Concurrent pipeline (revisit only if sequential cannot meet measured ingest lag)
- Guaranteeing live Foundation Mainnet JSON-RPC as the parity oracle (shut off; use fixtures/provider)
- In-place updates of `StoredEvent` payloads
- RocksDB/SQLite as the v1 primary store

## Open Boss questions (do not block harness; block product sign-off of allowlist)

1. Exact Move event type allowlist for v1.
2. After slice works: GraphQL fallback vs hard-cut.

## Risk class

**high** — new architecture (greenfield indexer), new public-facing RPC-compatible API, new durable store (ClickHouse BYOS). **Gate H2 still required** before BUILD.
