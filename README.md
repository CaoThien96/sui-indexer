# sui-indexer

Selective Sui custom indexer for designated Move events, with a `suix_queryEvents`-compatible JSON-RPC read API and a ClickHouse (BYOS) store for high-volume cursor queries.

## Quick start

```sh
cp .env.example .env
# optional: docker compose up -d   # ClickHouse on :8123
make check
make verify
make dev
# JSON-RPC: POST http://127.0.0.1:9001/  method suix_queryEvents
```

## Config

| Env / flag | Purpose |
| --- | --- |
| `ALLOWLIST_PATH` / `--allowlist` | JSON list of Move event type tags |
| `CLICKHOUSE_URL` | HTTP URL; omit to use in-memory store |
| `RPC_LISTEN` | JSON-RPC bind address (default `127.0.0.1:9001`) |
| `SUI_CHECKPOINT_URL` | Checkpoint source for live ingest (framework feature) |
| `--ingest-fixture` | Load a checkpoint fixture once at startup |

Placeholder allowlist: `config/allowlist.example.json`.

## Proof

```sh
make verify
# cargo test --test cursor_parity
# cargo test --test ingest_allowlist
# cargo test --test idempotent_replay
```

See `AGENTS.md` and `intent/replace-graphql-events/`.
