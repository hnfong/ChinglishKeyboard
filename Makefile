.PHONY: all tmp extract dict wasm ffi web test test-swift macos local-install-mac macos-install-help query serve clean

export TMPDIR := $(CURDIR)/tmp

RAW_DIR := data/raw
PROCESSED_DIR := data/processed
COMPILED_DIR := data/compiled
SAMPLE_DIR := data/sample

Q ?=
LIMIT ?= 15
MODE ?= 2
SOURCES ?= 7

all: extract dict wasm ffi web test

tmp:
	@mkdir -p "$(TMPDIR)"

extract:
	python3 scripts/extract_sources.py --raw-dir "$(RAW_DIR)"

dict: tmp
	cargo build --release -p chinglish-dict-builder
	mkdir -p "$(COMPILED_DIR)"
	target/release/chinglish-dict-builder \
		--english "$(SAMPLE_DIR)/english.tsv" \
		--cangjie "$(SAMPLE_DIR)/cangjie.tsv" \
		--cantonese "$(SAMPLE_DIR)/cantonese.tsv" \
		--output "$(COMPILED_DIR)/sample.ckdict" \
		--stats
	target/release/chinglish-dict-builder \
		--english "$(PROCESSED_DIR)/english.tsv" \
		--cangjie "$(PROCESSED_DIR)/cangjie.tsv" \
		--cantonese "$(PROCESSED_DIR)/cantonese.tsv" \
		--output "$(COMPILED_DIR)/chinglish.ckdict" \
		--stats

wasm: tmp
	cargo build --release --target wasm32-unknown-unknown -p chinglish-wasm

ffi: tmp
	cargo build --release -p chinglish-ffi

web:
	python3 web/build.py

test: tmp
	cargo test --workspace
	cargo test --release -p chinglish-dict-builder -- --nocapture
	node web/test.mjs

$(COMPILED_DIR)/chinglish.ckdict:
	$(MAKE) extract dict

test-swift: ffi $(COMPILED_DIR)/chinglish.ckdict
	@mkdir -p apple/ChinglishKit/.build "$(TMPDIR)/swift-cache"
	swiftc -O \
		-module-cache-path "$(TMPDIR)/swift-cache" \
		-module-name ChinglishKit \
		-emit-module -emit-library -static \
		-emit-module-path apple/ChinglishKit/.build/ChinglishKit.swiftmodule \
		-Xcc -fmodule-map-file=apple/ChinglishKit/Sources/CChinglish/module.modulemap \
		-I apple/ChinglishKit/Sources/CChinglish/include \
		-o apple/ChinglishKit/.build/libChinglishKit.a \
		apple/ChinglishKit/Sources/ChinglishKit/*.swift
	swiftc -O \
		-module-cache-path "$(TMPDIR)/swift-cache" \
		-I apple/ChinglishKit/.build \
		-Xcc -fmodule-map-file=apple/ChinglishKit/Sources/CChinglish/module.modulemap \
		-I apple/ChinglishKit/Sources/CChinglish/include \
		-L apple/ChinglishKit/.build \
		-L target/release \
		-lChinglishKit -lchinglish_ffi \
		-o apple/ChinglishKit/.build/run_tests \
		apple/ChinglishKit/Tests/run_tests.swift
	./apple/ChinglishKit/.build/run_tests "$(COMPILED_DIR)/chinglish.ckdict"

macos: ffi $(COMPILED_DIR)/chinglish.ckdict
	bash apple/macOS/build.sh

local-install-mac: macos
	mkdir -p "$(HOME)/Library/Input Methods"
	rm -rf "$(HOME)/Library/Input Methods/ChinglishKeyboard.app"
	cp -R apple/macOS/build/ChinglishKeyboard.app "$(HOME)/Library/Input Methods/"
	killall ChinglishKeyboard 2>/dev/null || true

macos-install-help:
	@echo "To install ChinglishKeyboard on macOS:"
	@echo "  cp -R apple/macOS/build/ChinglishKeyboard.app ~/Library/Input\\ Methods/"
	@echo "  killall ChinglishKeyboard 2>/dev/null || true"
	@echo "Then enable it in System Settings -> Keyboard -> Input Sources."

query: tmp
	@test -n "$(Q)" || (echo "Usage: make query Q=<input> [LIMIT=15] [MODE=2] [SOURCES=7]" >&2; exit 2)
	@cargo build --release --quiet -p chinglish-dict-builder --bin chinglish-query
	@target/release/chinglish-query --dict "$(COMPILED_DIR)/chinglish.ckdict" --limit "$(LIMIT)" --mode "$(MODE)" --sources "$(SOURCES)" "$(Q)"

serve:
	python3 -m http.server 8000 --directory web

clean:
	rm -rf "$(PROCESSED_DIR)" "$(COMPILED_DIR)"/*.ckdict web/dist/*.ckdict web/dist/*.wasm apple/macOS/build apple/ChinglishKit/.build "$(TMPDIR)"
	cargo clean
