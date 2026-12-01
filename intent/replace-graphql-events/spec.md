# Spec: Replace GraphQL event reads with selective custom indexer  (from intent.md 2026-12-01)

## Data shape

Core types (Rust, already scaffolded under `src/`):

- `EventAllowlist { move_event_types: Vec<String> }` — exact Move event type tags permitted for ingest. Empty allowlist ⇒ ingest nothing. Membership is exact string match on the event `type` tag for v1.
- `EventCursor { txDigest, eventSeq }` — legacy JSON-RPC `EventID`. Total order for pagination: ascending = older→newer as on public nodes using `(txDigest, eventSeq)` opaque resume; readers must pass `nextCursor` unchanged.
- `StoredEvent` — one allowlisted chain event: cursor, `type`, `packageId`, `transactionModule`, `sender`, `timestampMs?`, `bcs`, `parsedJson`, `checkpoint`.
- `QueryEventsPage { data, nextCursor, hasNextPage }` — `suix_queryEvents` result page.

Store (BUILD; PostgreSQL default for `sui-indexer-alt-framework`):

- Table `indexed_events` (name may vary) with columns matching `StoredEvent` plus surrogate key optional.
- **Required indexes for high-volume filtered+cursor reads:**
  1. `(event_type, tx_digest, event_seq)` — primary read path for `MoveEventType` + ascending cursor.
  2. `(event_type, tx_digest DESC, event_seq DESC)` or equivalent for `descending_order=true` (implementation may use backward scan on (1) if proven).
  3. Unique `(tx_digest, event_seq)` — idempotent commits / crash replay.
- Watermark / checkpoint progress table as required by the chosen framework pipeline (sequential first).
- Illegal: rows whose `event_type` is not on the allowlist at commit time; orphan pages that return non-allowlisted types for a Move-event filter.

Config:

- Allowlist loaded from config file / env (not hardcoded product events). V1 ships with a placeholder list until Boss names the real set; Proof may use a fixture allowlist.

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
   - `MoveEventType` / `MoveEventModule` outside allowlist → empty page (not an error) for v1, unless we document a JSON-RPC error; prefer empty page to match “we don’t index it”.
   - Filters beyond Move-event family (`Sender`-only, `TimeRange`-only, `All`, etc.) → explicit JSON-RPC error `method/filter not supported in v1` (not silent wrong data).

5. **Harness**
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

Ingest: `sui-indexer-alt-framework` sequential pipeline (v1). `process()` extracts events from checkpoints and drops non-allowlisted types before rows exist; `commit()` writes batches idempotently. Checkpoint source for Proof: public HTTPS testnet checkpoints and/or recorded fixtures; production sources (GCS / fullnode gRPC) are config, not a v1 API promise.

Stack (proposed):

| Layer | Choice | Why |
| --- | --- | --- |
| Language | Rust 2021 | Required by `sui-indexer-alt-framework` |
| Ingest | `sui-indexer-alt-framework` sequential pipeline | Official custom indexer path; simpler watermark story than concurrent for v1 |
| Store | PostgreSQL + Diesel (async) | Framework’s documented default; B-tree indexes fit cursor+type reads |
| Read API | JSON-RPC method `suix_queryEvents` on a small HTTP server | Drop-in for callers replacing GraphQL event reads for this slice |
| Parity oracle | Fixtures (+ optional live provider JSON-RPC) | Foundation Mainnet fullnodes no longer serve JSON-RPC |

## Non-goals

- Full-chain / all-event indexing
- GraphQL compatibility layer
- Other JSON-RPC methods beyond `suix_queryEvents` for this slice
- Production cutover / traffic switch (H4)
- Concurrent pipeline (revisit only if sequential cannot meet measured ingest lag)
- Guaranteeing live Foundation Mainnet JSON-RPC as the parity oracle (shut off; use fixtures/provider)

## Open Boss questions (do not block harness; block product sign-off of allowlist)

1. Exact Move event type allowlist for v1.
2. After slice works: GraphQL fallback vs hard-cut.

## Risk class

**high** — new architecture (greenfield indexer), new public-facing RPC-compatible API, new durable store/schema. **Gate H2 required** before BUILD.
