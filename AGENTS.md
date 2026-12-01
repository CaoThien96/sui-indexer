# sui-indexer

Selective Sui custom indexer: designated Move events only, `suix_queryEvents` cursor parity vs public-node semantics, ClickHouse (BYOS) store for high-volume filtered+cursor reads.

## Commands
- `make check` — clippy (`-D warnings`) + `cargo test`. Healthy: clippy clean, `test result: ok`, then `make check: ok (...)`.
- `make verify` — Proof: `cursor_parity` + `ingest_allowlist` + `idempotent_replay`. Healthy: all three pass, then `make verify: ok (...)`.
- `make dev` — JSON-RPC server (memory store unless `CLICKHOUSE_URL` is set).

Host without `cc`: install a C linker, or put `zig-cc` on `PATH` (Makefile picks it up for `aarch64-unknown-linux-gnu`).

## Local ClickHouse
- `docker compose up -d` (see `docker-compose.yml`), or a standalone `clickhouse server` on `:8123`.
- Set `CLICKHOUSE_URL=http://127.0.0.1:8123` (required for CH Proof; if set but unreachable, tests fail).
- DDL: `src/store/schema.sql` (`event_seq` is `UInt64`; comments must not contain `;` — splitter strips `--` lines first).
- `make verify` runs `ddl_insert_query_idempotent_against_real_ch` when CH answers `SELECT 1` on `:8123` or `CLICKHOUSE_URL`.

## Framework pin
- `sui-indexer-alt-framework` git rev `e36218779b8cae73cd5cd3bb07d7eef899385fa1` (feature `framework`).
- Sequential Indexer + ClickHouse BYOS: `src/store/framework_byos.rs`, `src/ingest/framework_handler.rs`, `--framework-ingest` on the binary.
- Compile on OpenBot: `source /data/OpenBot/Shared/engineering/toolchains/gnu-aarch64/activate.sh` then `cargo check --features framework` (do **not** use `make` — Makefile forces zig-cc).
- Default `make check` / `make verify` stay on zig (Proof #1–#3). See `TOOLCHAIN_FRAMEWORK.md`.

## Conventions
- Index **only** allowlisted Move event types at ingest time. Never ingest-all-then-filter.
- Wire JSON for `suix_queryEvents` uses public-node field names (`txDigest`, `eventSeq`, `nextCursor`, `hasNextPage`).
- No workaround comments; encode constraints as types/tests/lint.
- Do not edit existing failing tests to make a bug “pass”; fix the code.
- Git author for this repo: `CaoThien <caothien029@gmail.com>` (local `git config`, not global).

## Architecture
- `src/allowlist.rs` — designated Move event types (config/env).
- `src/ingest/` — checkpoint fixture → filtered events; optional framework pipeline behind `framework`.
- `src/store/` — `EventStore` trait; `MemoryEventStore` + `ClickHouseStore` (ReplacingMergeTree, ORDER BY type+cursor).
- `src/rpc/` — JSON-RPC `suix_queryEvents` (axum).
- `intent/replace-graphql-events/` — intent, spec, plan, proof commands.
- Dependency direction: `rpc` and `ingest` may use `store` + `allowlist`; `store` must not depend on `rpc` or ingest framework types.

## Things agents get wrong
- Treating GraphQL as the long-term read API → out of scope; product read path is `suix_queryEvents` (JSON-RPC shape) over our store.
- Assuming Foundation Mainnet JSON-RPC still serves `suix_queryEvents` → it does not; parity is against the documented EventID cursor contract + fixtures/provider nodes that still expose it.
- Pulling every chain event “for later” → rejected by allowlist gate tests.
- Weakening Proof tests or skipping `make check` before handoff → Verifier FAIL.
- Floating framework on `branch = testnet` → always pin a git `rev`.

## Verifying your work
Run `make check` and `make verify` before reporting done; paste the command output. Never edit existing tests during a bug fix.
