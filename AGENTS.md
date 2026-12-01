# sui-indexer

Selective Sui custom indexer: designated Move events only, `suix_queryEvents` cursor parity vs public-node semantics, store tuned for high-volume filtered+cursor reads.

## Commands
- `make check` — clippy (`-D warnings`) + `cargo test`. Healthy: clippy clean, `test result: ok`, then `make check: ok (...)`.
- `make verify` — scaffold proof today (`cursor_parity_scaffold`); after BUILD, runs cursor-parity fixtures from `intent/replace-graphql-events/plan.md` Proof. Healthy: listed tests pass.
- `make dev` — runs the binary (scaffold prints allowlist size until ingest/RPC are wired).

Host without `cc`: install a C linker, or put `zig-cc` on `PATH` (Makefile picks it up for `aarch64-unknown-linux-gnu`).

## Conventions
- Index **only** allowlisted Move event types at ingest time. Never ingest-all-then-filter.
- Wire JSON for `suix_queryEvents` uses public-node field names (`txDigest`, `eventSeq`, `nextCursor`, `hasNextPage`).
- No workaround comments; encode constraints as types/tests/lint.
- Do not edit existing failing tests to make a bug “pass”; fix the code.
- Git author for this repo: `CaoThien <caothien029@gmail.com>` (local `git config`, not global).

## Architecture
- `src/allowlist.rs` — designated Move event types (config-backed in BUILD).
- `src/ingest/` — checkpoint → filtered events (`sui-indexer-alt-framework` pipeline owned by BUILD).
- `src/store/` — persisted events + `EventCursor` (ClickHouse MergeTree/ReplacingMergeTree + BYOS in BUILD).
- `src/rpc/` — JSON-RPC `suix_queryEvents` surface (parity with legacy EventID cursor contract).
- `intent/replace-graphql-events/` — intent, spec, plan, proof commands.
- Dependency direction: `rpc` and `ingest` may use `store` + `allowlist`; `store` must not depend on `rpc` or ingest framework types.

## Things agents get wrong
- Treating GraphQL as the long-term read API → out of scope; product read path is `suix_queryEvents` (JSON-RPC shape) over our store.
- Assuming Foundation Mainnet JSON-RPC still serves `suix_queryEvents` → it does not; parity is against the documented EventID cursor contract + fixtures/provider nodes that still expose it.
- Pulling every chain event “for later” → rejected by allowlist gate tests.
- Weakening Proof tests or skipping `make check` before handoff → Verifier FAIL.

## Verifying your work
Run `make check` (and `make verify` when exercising Proof) before reporting done; paste the command output. Never edit existing tests during a bug fix.
