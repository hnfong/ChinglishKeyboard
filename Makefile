.PHONY: all tmp extract dict wasm ffi web test query serve clean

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

query: tmp
	@test -n "$(Q)" || (echo "Usage: make query Q=<input> [LIMIT=15] [MODE=2] [SOURCES=7]" >&2; exit 2)
	@cargo build --release --quiet -p chinglish-dict-builder --bin chinglish-query
	@target/release/chinglish-query --dict "$(COMPILED_DIR)/chinglish.ckdict" --limit "$(LIMIT)" --mode "$(MODE)" --sources "$(SOURCES)" "$(Q)"

serve:
	python3 -m http.server 8000 --directory web

clean:
	rm -rf "$(PROCESSED_DIR)" "$(COMPILED_DIR)"/*.ckdict web/dist/*.ckdict web/dist/*.wasm "$(TMPDIR)"
	cargo clean
