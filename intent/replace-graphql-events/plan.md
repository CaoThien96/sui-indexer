# Plan: Replace GraphQL event reads with selective custom indexer  (from spec.md 2026-12-01)

## Files that change

Harness (this commit / already present):

- `AGENTS.md`, `REVIEW.md`, `Makefile`, `README.md`, `.gitignore`, `.env.example`
- `Cargo.toml`, `Cargo.lock`, `src/**`, `tests/cursor_parity_scaffold.rs`
- `intent/replace-graphql-events/{intent,spec,plan}.md`

BUILD (after H2):

- `Cargo.toml` — add `sui-indexer-alt-framework` (MystenLabs/sui testnet branch or pinned rev), `tokio`, `diesel`/`diesel-async`, `clap`, `anyhow`, `axum` or `jsonrpsee`, `dotenvy`, …
- `migrations/*` — `indexed_events` + watermarks + indexes from spec
- `src/ingest/*` — Processor/Handler, allowlist gate at process boundary
- `src/store/*` — Diesel models, commit path, query-by-type+cursor
- `src/rpc/*` — JSON-RPC server + `suix_queryEvents` dispatch
- `config/allowlist.example.json` — placeholder types
- `tests/fixtures/query_events/*.json` — golden pages for parity
- `tests/cursor_parity.rs` — compare our pages to fixtures
- `tests/ingest_allowlist.rs` — checkpoint fixture with mixed types
- CI workflow (optional follow-up with Release & Ops): run `make check`

## Order of work

Small verifiable units; each ends green (`make check` at least).

1. **HARNESS** (done by Architect): scaffold + `make check` green; docs committed.
2. **H2** Boss approves this spec/plan (high risk).
3. **Deps + DB migrations** — framework + Postgres migrations with indexes; `cargo check` / clippy green; migrate against local Postgres.
4. **Allowlist config load** — file/env → `EventAllowlist`; tests for exact match / empty.
5. **Sequential ingest pipeline** — process checkpoints; commit only allowlisted events; idempotent unique (tx_digest, event_seq); integration test with recorded checkpoint snippet.
6. **Store query API** — `query_move_event_type(type, cursor, limit, desc)` using indexes; unit tests on ordering.
7. **JSON-RPC `suix_queryEvents`** — wire params/result; unsupported filters error; out-of-allowlist empty page.
8. **Cursor parity fixtures** — capture or hand-author EventID pages; `make verify` runs parity tests.
9. **README/AGENTS update** — real `make verify` healthy output; document local Postgres + checkpoint URL.

Subtract before add: do not introduce concurrent pipeline, GraphQL, or extra RPC methods in this slice.

## Parallel slices

After unit 3 (migrations + deps):

- Slice A (ingest + allowlist): units 4–5 — touches `src/ingest`, migrations watermarks, allowlist config.
- Slice B (query + RPC): units 6–7 — touches `src/store` query, `src/rpc`, fixtures later.

Merge serial before unit 8 (parity needs both ingest and RPC). Use separate worktrees only if both slices stay rebase-friendly on `src/store` schema.

## Risks

| Risk | Mitigation |
| --- | --- |
| Foundation Mainnet JSON-RPC gone → no live “public node” oracle | Fixtures + optional third-party/testnet JSON-RPC; document oracle in Proof |
| `sui-indexer-alt-framework` tracks moving `testnet` branch | Pin git rev in Cargo.toml; note upgrade path in AGENTS |
| Cursor semantics subtleties (eventSeq string vs int, page inclusive) | Golden fixtures from real responses; property tests on resume-after-nextCursor |
| High-volume reads slow without right indexes | Indexes in migration unit; add a microbench later only if Proof shows lag |
| Boss allowlist unknown | Placeholder config; Proof uses fixture allowlist; product acceptance waits on Boss list |
| H2 delay | Eng Lead holds BUILD until Boss approves |

## Proof

Exact commands Verifier should rerun (after BUILD; harness today is scaffold-green):

```sh
make check
# Healthy: clippy clean; all tests passed; line `make check: ok (...)`

make verify
# After BUILD, healthy: cursor parity + allowlist ingest tests pass
# Until then: scaffold `cursor_parity_scaffold` only
```

Parity evidence (BUILD must add):

```sh
# Example — final names land with fixtures:
cargo test --test cursor_parity -- --nocapture
# Expect: for each fixture case, our nextCursor/hasNextPage/data.ids equal golden
```

Optional live compare (when a JSON-RPC endpoint still serves the method):

```sh
# Document endpoint in verify output; do not require Foundation Mainnet
```

Done for this Architect pass: harness artifacts + this plan/spec committed; H2 flagged.
