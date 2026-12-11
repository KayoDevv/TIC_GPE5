SERVICE_NAME := ui

include ../../makefiles/common.mk

_HAS_PKG := $(wildcard package.json)
_NPM     := npm

.PHONY: help install build test lint format typecheck run deploy clean

help:
	@printf "$(_BOLD)$(_CYN)$(SERVICE_NAME)$(_RST) $(_DIM)(Vue 3 design system)$(_RST)\n"
	@printf "  install     npm ci / npm install\n"
	@printf "  build       typecheck package exports\n"
	@printf "  test        vitest run\n"
	@printf "  lint        skip (covered by typecheck)\n"
	@printf "  format      skip\n"
	@printf "  typecheck   vue-tsc --noEmit\n"
	@printf "  run         skip (library package)\n"
	@printf "  deploy      skip (workspace package)\n"
	@printf "  clean       remove node_modules\n"

install:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — install")
	@if [ -f package-lock.json ]; then $(_NPM) ci; else $(_NPM) install; fi
endif

build:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — build")
	$(_NPM) run build
endif

test:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — test")
	$(_NPM) run test
endif

lint:
	$(call skip,"$(SERVICE_NAME)","no dedicated linter configured")

format:
	$(call skip,"$(SERVICE_NAME)","no formatter configured")

typecheck:
ifndef _HAS_PKG
	$(call skip,"$(SERVICE_NAME)","package.json not found")
else
	$(call header,"$(SERVICE_NAME) — typecheck")
	$(_NPM) run typecheck
endif

run:
	$(call skip,"$(SERVICE_NAME)","library package has no standalone dev server")

deploy:
	$(call skip,"$(SERVICE_NAME)","consumed locally via workspace dependency")

clean:
	$(call header,"$(SERVICE_NAME) — clean")
	rm -rf node_modules dist
