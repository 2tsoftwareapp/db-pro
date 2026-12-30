SHELL := /bin/sh
.DEFAULT_GOAL := help

override TOOLCHAIN := $(shell sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml)
CARGO := cargo +$(TOOLCHAIN)
APP ?= db-pro-gpui
ARGS ?=
# Unbounded parallel rustc trips systemd-oomd, which kills the whole terminal.
export CARGO_BUILD_JOBS ?= 3

.PHONY: help setup doctor build release run run-release check fmt fmt-check lint test verify require-pin

help: ## Show commands and usage (default)
	@printf 'DB Pro — build and run the GPUI app (%s)\n\n' '$(APP)'
	@awk 'BEGIN {FS = ":.*## "} /^[a-z-]+:.*## / {printf "  make %-14s %s\n", $$1, $$2}' $(MAKEFILE_LIST)
	@printf '\nExamples: make run\n          make run-release\n          make run ARGS="--help"\n\nRust pin: %s (rust-toolchain.toml)\n' '$(TOOLCHAIN)'

require-pin:
	@printf '%s\n' '$(TOOLCHAIN)' | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$$' || { printf '%s\n' 'Error: rust-toolchain.toml must declare an exact channel pin.' >&2; exit 1; }

setup: require-pin ## Install pinned Rust toolchain, clippy, and nightly rustfmt
	rustup toolchain install $(TOOLCHAIN) --profile minimal --component rustfmt --component clippy
	rustup toolchain install nightly --profile minimal --component rustfmt

doctor: require-pin ## Check compiler, Cargo, and target output directory
	@printf 'Rust pin: %s\nRUSTUP_TOOLCHAIN env: %s (commands use explicit pin)\n' '$(TOOLCHAIN)' "$${RUSTUP_TOOLCHAIN:-unset}"
	rustc +$(TOOLCHAIN) --version
	$(CARGO) --version
	@metadata="$$($(CARGO) metadata --locked --no-deps --format-version 1)" && printf '%s\n' "$$metadata" | sed -n 's/.*"target_directory":"\([^"]*\)".*/Cargo target directory: \1/p'

build: require-pin ## Build dev binary
	$(CARGO) build --locked -p $(APP) --bin $(APP)

release: require-pin ## Build optimized release binary
	$(CARGO) build --release --locked -p $(APP) --bin $(APP)

run: require-pin ## Build and run dev binary; pass app flags via ARGS="..."
	$(CARGO) run --locked -p $(APP) --bin $(APP) -- $(ARGS)

run-release: require-pin ## Build and run release binary
	$(CARGO) run --release --locked -p $(APP) --bin $(APP) -- $(ARGS)

check: require-pin ## Check workspace compilation
	$(CARGO) check --workspace --locked

fmt: ## Format Rust code using nightly rustfmt
	cargo +nightly fmt --all

fmt-check: ## Check Rust formatting
	cargo +nightly fmt --all -- --check

lint: require-pin ## Run Clippy (warnings treated as errors)
	$(CARGO) clippy --workspace --all-targets --locked -- -D warnings

test: require-pin ## Run workspace tests
	$(CARGO) test --workspace --locked

verify: ## Run fmt-check, check, lint, and test in sequence
	$(MAKE) fmt-check
	$(MAKE) check
	$(MAKE) lint
	$(MAKE) test
