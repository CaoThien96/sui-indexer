# verify.md — replace-graphql-events

PROJECT_ID: sui-indexer  
RUN_ID: run-20261201-01  
NODE: VERIFY  
BOUNCE: 0  
Branch: `sui-indexer/run-20261201-01` @ `8775d71`  
PR: https://github.com/CaoThien96/sui-indexer/pull/1  
Verifier worktree: `/data/OpenBot/Shared/engineering/worktrees/sui-indexer-verify-run-20261201-01`  
Date: 2026-12-01

## Verdict: FAIL

`make check` and `make verify` are green, but acceptance against spec still fails: ClickHouse DDL/bootstrap is broken (and the CH smoke test hides it), EventSeq pagination order is lexicographic rather than public-node numeric, RPC event objects are not drop-in wire-compatible (`cursor`/`checkpoint` vs `id`), and the approved framework sequential + BYOS Indexer path is not implemented (optional unused deps only).

## Commands + output

Worktree: detached `8775d71`. Host needs `PATH=/data/local/bin:$PATH` so `make` / `zig-cc` resolve.

```text
$ make check
… clippy Finished `dev` … 0 warnings
… cargo test: 14 lib + cursor_parity + scaffold + idempotent_replay + ingest_allowlist — all ok
make check: ok (clippy -D warnings + tests passed)
```

```text
$ make verify
cargo test --test cursor_parity — ok
cargo test --test ingest_allowlist — ok (2)
cargo test --test idempotent_replay — ok
make verify: ok (cursor parity + allowlist ingest + idempotent replay)
```

Nearest flows exercised (not only unit tests):

- Live JSON-RPC on `127.0.0.1:19001` with fixture ingest (MemoryEventStore default):
  - `MoveEventType` allowlisted → page with `data`/`nextCursor`/`hasNextPage`
  - `Sender` → error `method/filter not supported in v1`
  - out-of-allowlist MoveEventType → empty page
- External probes against the crate (not Builder self-report): EventSeq order, wire JSON, ClickHouse DDL split, CH insert
- ClickHouse `26.12.1.1` reachable at `http://127.0.0.1:8123` (`SELECT 1` / `version()`)

## Findings

### Important

1. **Bugs — ClickHouse DDL bootstrap broken; smoke test false-green**  
   `src/store/schema.sql` line 2 comment contains a `;` (`…advance; event…`). `ClickHouseStore::create_tables_if_not_exists` splits on `;`, so statement 1 becomes invalid SQL (`event payload columns are never UPDATEd. CREATE TABLE…`) → HTTP 400.  
   Proven: Rust splitter STMT1_ERR=400; `CREATE_TABLES_ERR=Some("bad response: 400 Bad Request")`; before manual CREATE, `SHOW TABLES` / `DESCRIBE indexed_events` → UNKNOWN_TABLE.  
   `ddl_and_watermark_smoke` treats **any** `create_tables_if_not_exists` error as skip (`return`), so broken DDL never fails `make check`.  
   After tables were created by hand via HTTP, crate `insert_events` still failed here (`decompression error: incorrect magic number`) — CH client path not proven healthy under default `make check`.

2. **Bugs — EventSeq keyset order is lexicographic String order**  
   Public-node EventID order for `eventSeq` is numeric; store uses `String` + `Ord` / ClickHouse `ORDER BY event_seq`.  
   Proven against `MemoryEventStore` + `query_move_event_type`: inserting seq `2`,`10`,`9` yields page order `["10","2","9"]` (`EVENT_SEQ_ORDER_STATUS=lexicographic_mismatch`). Golden fixtures only use `"0"`/`"1"`, so Proof does not catch this. Breaks cursor parity for real multi-digit seq.

3. **Compliance — `suix_queryEvents` event wire shape is not drop-in**  
   Live RPC result events use nested `"cursor"` and `"checkpoint"`; no `"id"`.  
   Proven curl (fixture ingest):  
   `{"data":[{"…","checkpoint":42,"cursor":{"eventSeq":"0","txDigest":"txAAA"},…}],"hasNextPage":true,"nextCursor":{…}}`  
   Spec/intent call for public-node–compatible RPC; callers expecting `id: EventID` will not drop in.

4. **Compliance — framework sequential + BYOS Indexer not shipped**  
   Spec Interfaces: ingest via `sui-indexer-alt-framework` sequential + manual `Indexer` + ClickHouse BYOS (`Store`/`Connection`), not fixture-only.  
   Proven: no `cfg(feature = "framework")` / no `sui_indexer_alt_framework` usage under `src/`; `Cargo.toml` only optional unused deps; default path is fixture `commit_checkpoint` + local `EventStore`. Diesel appears in `Cargo.lock` only via that optional framework graph — **not** used as v1 primary store (Postgres sneak-in: not found in product `src/`).

### Nits (≤5)

1. Placeholder allowlist (`config/allowlist.example.json`) — allowed by spec until Boss names real types.  
2. Cursor parity goldens are hand-authored to match this binary, not captured from a live provider node.  
3. `MoveEventModule` loads up to 10_000 rows per allowlisted type then merges in memory — latent scale/pagination risk.  
4. ClickHouse client is HTTP-only / no rustls (documented host C-toolchain constraint) — ops limitation, not a PASS blocker by itself.  
5. GraphQL cutover remains an open Boss question (out of scope for this slice; do not treat as FIXED).

## What held

- Allowlist gate at process boundary; empty allowlist ingests nothing (`ingest_allowlist`).  
- Unsupported filters error; out-of-allowlist MoveEventType → empty page (RPC + unit tests).  
- Memory-store idempotent replay: second commit inserts 0; pages have unique EventIDs.  
- No product Postgres/Diesel path in `src/` (v1 primary remains intended ClickHouse / memory).  
- Framework pin rev present in `Cargo.toml` comments/deps (unused).

## REPEAT

None (first VERIFY on this RUN_ID).

## Smallest fix set (for Builder bounce)

1. Fix DDL apply (no `;` inside comments, or statement splitter that ignores comment `;`); make `ddl_and_watermark_smoke` **fail** when `CLICKHOUSE_URL` is set / CH responds but DDL/insert fails (no silent skip on 400). Prove insert+query+idempotent replay against real CH.  
2. Order EventSeq with numeric semantics (type + ORDER BY / keyset predicates) and add a Proof case with multi-digit seq.  
3. Serialize RPC events with public `id` (and omit or clearly non-wire internal fields) for drop-in `suix_queryEvents` shape.  
4. Wire sequential framework Indexer + BYOS traits for ClickHouse as specified, or get Architect/Boss to amend the spec before claiming PASS.

## Artifacts written by Verifier

- This file: `Shared/engineering/projects/sui-indexer/intent/replace-graphql-events/verify.md`  
- Copy: worktree `intent/replace-graphql-events/verify.md`  
- Temp probes (not product):  
  `/data/OpenBot/Shared/engineering/worktrees/_verify-probes-sui-indexer-run-20261201-01`  
  `/data/OpenBot/Shared/engineering/worktrees/_verify-probes-ch-sui-indexer`  
- Verifier worktree only (no product code edits, no commit, no merge).
