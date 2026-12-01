# Plan: Replace GraphQL event reads with selective custom indexer  (from spec.md 2026-12-01)

Updated: 2026-12-01 — store switched to ClickHouse after append-only re-compare.

## Files that change

Harness (already present):

- `AGENTS.md`, `REVIEW.md`, `Makefile`, `README.md`, `.gitignore`, `.env.example`
- `Cargo.toml`, `Cargo.lock`, `src/**`, `tests/cursor_parity_scaffold.rs`
- `intent/replace-graphql-events/{intent,spec,plan}.md`

BUILD (after H2):

- `Cargo.toml` — `sui-indexer-alt-framework` (pin git rev), `clickhouse` crate, `tokio`, `clap`, `anyhow`, `axum` or `jsonrpsee`, `dotenvy`, …
- `src/store/clickhouse.rs` (or similar) — BYOS `Store`/`Connection`/`TransactionalStore` for watermarks + event inserts (pattern: Mysten `clickhouse-sui-indexer`)
- `src/store/schema.sql` or startup DDL — `indexed_events` + `watermarks` (MergeTree / ReplacingMergeTree, `ORDER BY` from spec)
- `src/ingest/*` — Processor/Handler, allowlist gate at process boundary
- `src/store/query.rs` — `query_move_event_type` keyset pagination
- `src/rpc/*` — JSON-RPC server + `suix_queryEvents` dispatch
- `config/allowlist.example.json` — placeholder types
- `docker-compose.yml` (optional) — local ClickHouse for Proof
- `tests/fixtures/query_events/*.json` — golden pages for parity
- `tests/cursor_parity.rs` — compare our pages to fixtures
- `tests/ingest_allowlist.rs` — checkpoint fixture with mixed types
- `tests/idempotent_replay.rs` — same EventID twice ⇒ one logical row / no duplicate pages
- CI workflow (optional follow-up with Release & Ops): run `make check` (+ ClickHouse service)

## Order of work

Small verifiable units; each ends green (`make check` at least).

1. **HARNESS** (done): scaffold + `make check` green; docs committed.
2. **DESIGN store amend** (this pass): ClickHouse chosen; spec/plan updated; H2 still required.
3. **H2** Boss approves this spec/plan (high risk).
4. **Deps + ClickHouse DDL + BYOS skeleton** — framework + `clickhouse` client; create tables; watermark smoke; `cargo clippy` green against local CH.
5. **Allowlist config load** — file/env → `EventAllowlist`; tests for exact match / empty.
6. **Sequential ingest pipeline** — process checkpoints; commit only allowlisted events; idempotent on `(tx_digest, event_seq)`; integration test with recorded checkpoint snippet.
7. **Store query API** — `query_move_event_type(type, cursor, limit, desc)` using ORDER BY keyset; unit tests on ordering + no duplicates.
8. **JSON-RPC `suix_queryEvents`** — wire params/result; unsupported filters error; out-of-allowlist empty page.
9. **Cursor parity fixtures** — capture or hand-author EventID pages; `make verify` runs parity + idempotent replay tests.
10. **README/AGENTS update** — real `make verify` healthy output; document ClickHouse URL + checkpoint URL.

Subtract before add: no Postgres Diesel path in v1; no concurrent pipeline; no GraphQL; no extra RPC methods.

## Parallel slices

After unit 4 (BYOS + DDL):

- Slice A (ingest + allowlist): units 5–6 — touches `src/ingest`, watermark commits, allowlist config.
- Slice B (query + RPC): units 7–8 — touches `src/store/query`, `src/rpc`.

Merge serial before unit 9 (parity needs both). Keep `indexed_events` DDL owned by one slice to avoid ORDER BY drift.

## Risks

| Risk | Mitigation |
| --- | --- |
| BYOS + ClickHouse more work than `IndexerCluster` | Copy Mysten `clickhouse-sui-indexer` watermarks/store; keep sequential pipeline |
| ReplacingMergeTree delayed dedupe vs strict UNIQUE | Commit-path dedupe and/or query-time distinct; Proof test bans duplicate EventIDs in pages |
| Foundation Mainnet JSON-RPC gone → no live oracle | Fixtures + optional provider JSON-RPC |
| Framework tracks moving `testnet` branch | Pin git rev in Cargo.toml |
| Cursor sort of string `txDigest` vs node order | Golden fixtures; property test resume-after-nextCursor |
| Boss allowlist unknown | Placeholder config; Proof uses fixture allowlist |
| H2 still open | Eng Lead holds BUILD until Boss approves |

## Proof

```sh
make check
# Healthy: clippy clean; all tests passed; line `make check: ok (...)`

make verify
# After BUILD: cursor parity + allowlist ingest + idempotent replay pass
# Until then: scaffold `cursor_parity_scaffold` only
```

Parity / store evidence (BUILD must add):

```sh
cargo test --test cursor_parity -- --nocapture
cargo test --test idempotent_replay -- --nocapture
# Expect: pages match golden EventIDs; replay inserts do not duplicate page rows
```

Local ClickHouse must be up for integration tests (document in AGENTS; docker-compose acceptable).

Done for this Architect amend: comparison + ClickHouse recommendation committed; H2 still required.
