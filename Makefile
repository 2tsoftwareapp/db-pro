SHELL := /bin/sh
.DEFAULT_GOAL := help

override TOOLCHAIN := $(shell sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' rust-toolchain.toml)
CARGO := cargo +$(TOOLCHAIN)
APP ?= db-pro-gpui
ARGS ?=

.PHONY: help setup doctor build release run run-release check fmt fmt-check lint test verify require-pin

help: ## Hiển thị lệnh và cách dùng (mặc định)
	@printf 'DB Pro — build và chạy app GPUI (%s)\n\n' '$(APP)'
	@awk 'BEGIN {FS = ":.*## "} /^[a-z-]+:.*## / {printf "  make %-14s %s\n", $$1, $$2}' $(MAKEFILE_LIST)
	@printf '\nVí dụ: make run\n       make run-release\n       make run APP=db-pro-native\n       make run ARGS="--help"\n\nRust pin: %s (rust-toolchain.toml)\n' '$(TOOLCHAIN)'

require-pin:
	@printf '%s\n' '$(TOOLCHAIN)' | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$$' || { printf '%s\n' 'Error: rust-toolchain.toml must declare an exact channel pin.' >&2; exit 1; }

setup: require-pin ## Cài Rust theo pin, clippy và rustfmt nightly
	rustup toolchain install $(TOOLCHAIN) --profile minimal --component rustfmt --component clippy
	rustup toolchain install nightly --profile minimal --component rustfmt

doctor: require-pin ## Kiểm tra compiler, Cargo và thư mục output
	@printf 'Rust pin: %s\nRUSTUP_TOOLCHAIN môi trường: %s (lệnh dùng explicit pin)\n' '$(TOOLCHAIN)' "$${RUSTUP_TOOLCHAIN:-unset}"
	rustc +$(TOOLCHAIN) --version
	$(CARGO) --version
	@metadata="$$($(CARGO) metadata --locked --no-deps --format-version 1)" && printf '%s\n' "$$metadata" | sed -n 's/.*"target_directory":"\([^"]*\)".*/Cargo target directory: \1/p'

build: require-pin ## Build bản dev
	$(CARGO) build --locked -p $(APP) --bin $(APP)

release: require-pin ## Build bản release tối ưu
	$(CARGO) build --release --locked -p $(APP) --bin $(APP)

run: require-pin ## Build và mở bản dev; tham số app: ARGS="..."
	$(CARGO) run --locked -p $(APP) --bin $(APP) -- $(ARGS)

run-release: require-pin ## Build và mở bản release
	$(CARGO) run --release --locked -p $(APP) --bin $(APP) -- $(ARGS)

check: require-pin ## Kiểm tra biên dịch workspace
	$(CARGO) check --workspace --locked

fmt: ## Format Rust bằng nightly theo quy định repo
	cargo +nightly fmt --all

fmt-check: ## Kiểm tra format Rust
	cargo +nightly fmt --all -- --check

lint: require-pin ## Chạy Clippy; warning là lỗi
	$(CARGO) clippy --workspace --all-targets --locked -- -D warnings

test: require-pin ## Chạy test workspace
	$(CARGO) test --workspace --locked

verify: ## Chạy tuần tự fmt-check, check, lint và test
	$(MAKE) fmt-check
	$(MAKE) check
	$(MAKE) lint
	$(MAKE) test
