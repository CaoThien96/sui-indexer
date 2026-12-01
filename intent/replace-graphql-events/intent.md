# Intent: Replace GraphQL event queries with custom Sui indexers

PROJECT_ID: sui-indexer  ·  Origin: Boss request  ·  Date: 2026-12-01
Updated: 2026-12-01 — Boss sharpened outcome (selective events + suix_queryEvents parity + fast store)

## Problem
Today, reading Sui activity depends on GraphQL event queries. That path is the wrong long-term interface for the product: Boss wants a dedicated custom indexer on Sui, with a public-RPC-compatible event query surface, instead of living on ad-hoc GraphQL event polling/queries.

## Proposed outcome
A working custom indexer (greenfield in `CaoThien96/sui-indexer`) that:

1. **Selective ingest** — indexes **only Boss-designated Move event types** (not all chain events).
2. **RPC parity** — exposes an RPC method `suix_queryEvents` that filters by Move event and uses **cursor semantics identical** to the public Sui fullnode `suix_queryEvents`.
3. **Scale-ready store** — persists events so queries stay fast at **very large** event volume (schema/indexes chosen for that read path).

First slice is proven against real checkpoint/event data (testnet or local): designated events land in the store; `suix_queryEvents` matches public-node cursor/pagination behavior for those filters; project `check` is green and rerunnable.

## In my own words (Eng Lead)
Ship the smallest selective Sui indexer whose event-read API is drop-in-compatible with `suix_queryEvents` (Move event + cursor), not a GraphQL clone and not a full-chain firehose. Empty GitHub repo; harness and stack are team-owned after H1. Prefer Sui’s custom indexing framework over inventing ingestion from scratch unless DESIGN evidence says otherwise. Storage design is part of the product outcome (fast at high volume), not a later optimization.

## Sharpened task for DESIGN (after H1)
A Sui indexer pro would start from: (a) the **allowlist** of Move event types for v1, (b) public-node `suix_queryEvents` request/response + cursor contract (fixture or live calls), (c) expected query patterns and volume so the store/index layout is correct on day one. Raw material: event type names / Move module filters, sample `suix_queryEvents` payloads, and a live or recorded checkpoint feed — not only overview docs. Methods: Sui custom indexing docs + MCP skills (`docs.sui.io/skills`, `sui-mcp-server`), `sui-indexer-alt-framework` pipeline choice, prototype ingest + query path before locking schema. Done when: for the agreed event allowlist, indexer `suix_queryEvents` matches public-node cursor/page behavior on shared fixtures (or side-by-side), and `check` is green.

Prototype any fork an experiment can settle (pipeline type, store engine, index keys, checkpoint source); leave only product preference to Boss (which events; any soft-cut of GraphQL).

## Affected users and systems
- Callers that today use GraphQL (or will call `suix_queryEvents`) for designated Move events
- Sui network data path (checkpoints / filtered events)
- Empty repo `CaoThien96/sui-indexer` (needs AGENTS.md, REVIEW.md, check command)

## Constraints
- Repo starts empty → Architect HARNESS before first BUILD
- Follow Boss-linked Sui docs/skills; do not ignore official custom indexer framework without written reason in spec
- Index **only** designated events — never “index everything then filter”
- `suix_queryEvents` cursor/pagination must match public RPC node behavior for Move-event queries (document any deliberate divergence; none expected in v1)
- Store must be designed for high event volume and fast filtered+cursor reads
- H3: auto-merge PRs that Verifier marks PASS
- No production deploy without H4
- Git commits as `CaoThien <caothien029@gmail.com>`

## Out of scope
- Full chain-wide indexer for every event type
- Migrating unrelated infra / non-event GraphQL usage unless required for the first slice
- Production cutover / traffic switch (needs H4 later)
- Guaranteeing fullnode feature parity beyond `suix_queryEvents` for Move events + cursor (other RPC methods TBD later)

## Open questions
Only Boss preference (experiments cannot decide):
1. First allowlist: which Move event types / modules must be indexed in v1? (names or sample filters)
2. After indexer works: keep GraphQL as fallback for a while, or hard-cut the first slice?

## Gate H1
- [x] Approved by Boss on 2026-12-01 (chat: "Tôi duyệt")
