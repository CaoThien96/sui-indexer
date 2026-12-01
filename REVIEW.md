# Review instructions

## Passes
Tag each finding with its pass:
- Bugs: logic errors, broken edge cases, regressions (especially cursor pagination and allowlist leaks)
- Security: injection, auth gaps, secrets or PII in logs (RPC/DB URLs, keys)
- Compliance: matches `intent/replace-graphql-events/spec.md`, `plan.md`, and `AGENTS.md`; no workaround comments; no weakened tests; ingest stays allowlist-only

## Evidence
Verdict needs runtime evidence: the commands from `plan.md` "Proof" and their output. "It compiles" is not evidence. Cursor parity needs fixture or side-by-side page comparison, not a prose claim.

## What Important means
Breaks behavior, leaks data, or breaches a policy (including indexing non-allowlisted events or diverging cursor semantics without documented reason). Style and naming are nits.

## Cap the nits
At most 5 nits; summarize the rest as a count.

## Do not report
Generated files (`target/`), lockfile churn alone, and anything CI already enforces.

## Repeat findings
A finding seen a second time goes to LEARN: propose a lint/type/test that rejects it.
