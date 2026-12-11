SERVICE_NAME := desktop

include ../../makefiles/common.mk

export PATH := $(HOME)/.cargo/bin:$(PATH)

_HAS_PKG  := $(wildcard package.json)
_NPM      := npm
_CARGO    := cargo
_TAURI    := src-tauri

.PHONY: help install build test test-e2e lint format typecheck run deploy clean

help:
	@printf "$(_BOLD)$(_CYN)$(SERVICE_NAME)$(_RST) $(_DIM)(Tauri v2 + Vue 3 + Rust)$(_RST)\n"
	@printf "  install     npm ci / npm install + cargo fetch\n"
	@printf "  build       vite build + cargo build --release\n"
	@printf "  test        vitest run + cargo test\n"
	@printf "  test-e2e    playwright headless Chromium e2e\n"
	@printf "  lint        cargo fmt --check + cargo clippy (-D warnings)\n"
	@printf "  format      cargo fmt\n"
	@printf "  typecheck   vue-tsc --noEmit + cargo check\n"
	@printf "  run         tauri dev\n"
	@printf "  deploy      tauri build (native bundle)\n"
	@printf "  clean       remove node_modules, dist, and Rust target\n"

install:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — install")
	@if [ -f package-lock.json ]; then $(_NPM) ci; else $(_NPM) install; fi
	cd $(_TAURI) && $(_CARGO) fetch
endif

build:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — build")
	$(_NPM) run build
	cd $(_TAURI) && $(_CARGO) build
endif

test:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — test")
	$(_NPM) run test
	cd $(_TAURI) && $(_CARGO) test
endif

test-e2e:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — test-e2e")
	$(_NPM) run test:e2e
endif

lint:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — lint")
	cd $(_TAURI) && $(_CARGO) fmt -- --check
	cd $(_TAURI) && $(_CARGO) clippy --all-targets -- -D warnings
endif

format:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — format")
	cd $(_TAURI) && $(_CARGO) fmt
endif

typecheck:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — typecheck")
	$(_NPM) run typecheck
	cd $(_TAURI) && $(_CARGO) check --all-targets
endif

run:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — dev")
	$(_NPM) run tauri dev
endif

deploy:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — bundle")
	$(_NPM) run tauri build
endif

clean:
	$(call header,"$(SERVICE_NAME) — clean")
	rm -rf node_modules dist $(_TAURI)/target
