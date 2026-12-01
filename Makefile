# Harness: one-command checks.
# On OpenBot (no system gcc), export zig-cc as the Rust linker when present.
ifneq ($(shell command -v zig-cc 2>/dev/null),)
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
	@echo "verify: scaffold only — full Proof in intent/replace-graphql-events/plan.md"
	cargo test --test cursor_parity_scaffold
	@echo "make verify: scaffold-green (parity fixtures land in BUILD)"

dev:
	cargo run
