# Harness: one-command checks.
# On OpenBot (no system gcc), prefer /data/local/bin zig toolchain.
export PATH := /data/local/bin:$(PATH)
ifneq ($(shell command -v zig-cc 2>/dev/null),)
export CC := zig-cc
export CXX := zig-c++
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER := zig-cc
endif

.PHONY: check verify dev fmt lint test

check: lint test
	@echo "make check: ok (clippy -D warnings + tests passed)"

lint:
	cargo clippy --all-targets -- -D warnings

test:
	cargo test

fmt:
	cargo fmt --all -- --check

verify:
	cargo test --test cursor_parity -- --nocapture
	cargo test --test ingest_allowlist -- --nocapture
	cargo test --test idempotent_replay -- --nocapture
	cargo test --test event_seq_numeric_order -- --nocapture
	cargo test --lib ddl_insert_query_idempotent_against_real_ch -- --nocapture
	@echo "make verify: ok (cursor parity + allowlist + idempotent replay + numeric EventSeq + CH)"

dev:
	cargo run -- --allowlist config/allowlist.example.json
