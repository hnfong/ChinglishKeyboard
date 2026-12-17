# ChinglishKeyboard Architecture

## 1. Overview

ChinglishKeyboard is a simultaneous multi-scheme Chinese input engine supporting:
1. **English → Chinese** (e.g., `bicycle` → `單車`)
2. **Cangjie → Chinese** (e.g., `AB` / `ab` → `明`, case-insensitive)
3. **Cantonese Jyutping → Chinese** (e.g., `nei5` or `neit` → `你`)

All core lookup, normalization, ranking, and IME session state live in pure Rust (`chinglish-core`) with zero external crate dependencies, shared cleanly across:
- **Web (`chinglish-wasm` + `web/dist/chinglishkeyboard.js`)**
- **macOS & iOS (`chinglish-ffi` + `include/chinglish.h`)**

---

## 2. Binary Dictionary Format (`.ckdict` v1)

Compiled offline by `chinglish-dict-builder` into a little-endian, zero-copy binary file read directly from `&[u8]` without `unsafe` pointer casts:

- **Header (80 bytes)**: Magic `CKDT`, version `1`, string pool span, output table span, posting table span, and 3 `SourceSection` descriptors (`English`, `Cangjie`, `Cantonese`).
- **String Pool**: Deduplicated UTF-8 bytes for both keys and output strings.
- **Outputs Table (`8 bytes/entry`)**: `(str_off: u32, str_len: u16, flags: u16)`.
- **Postings Table (`8 bytes/entry`)**: `(output_id: u32, weight: u32)`, sorted descending by weight per key.
- **Per-Source Sorted Key Table (`16 bytes/entry`)**: `(key_off: u32, key_len: u16, cand_count: u16, cand_start: u32, max_weight: u32)`, sorted lexicographically by ASCII lowercase key.
- **Per-Source `BlockMax` Index (`8 bytes/64 keys`)**: `(max_weight: u32, best_idx: u32)`.

### Lookup Complexity
- Prefix range `[lo, hi)` is located via two binary searches in **$O(\log n)$**.
- Exact matches sit at `lo` and are always returned first.
- For small prefix ranges (`hi - lo <= 256`), entries are scanned directly; for large short-prefix ranges (e.g., `"a"`), a `BinaryHeap` over `BlockMax` blocks expands only the highest-weight blocks until the top-$K$ candidates are guaranteed.

---

## 3. Data ETL (`scripts/extract_sources.py`)

- **`englishindex.csv`**: Extracts both plain keys and `!`-stemmed keys (stripping `!`, ranking plain exact keys higher), keeping cell/variant position and corpus word frequency as tie-breakers (`bicycle` → `單車` #1). Also extracts multi-syllable Cantonese phrases (`daan1ce1` → `單車`).
- **`jyutpings.csv`**: Authoritative single-character Cantonese Jyutping source (filtering out the 47 non-CJK ASCII/digit rows). Emits both toned (`nei5`) and tone-stripped (`nei`) keys weighted by HK/Unihan character frequency.
- **`Unihan.zip` (`Unihan_DictionaryLikeData.txt`)**: Extracts **only** `kCangjie` (29,189 entries) and HK/core frequency signals (`kHKGlyph`, `kGradeLevel`, `kUnihanCore2020`). Unihan `kCantonese` is explicitly ignored.

---

## 4. Cantonese Tone Modes & `qwerty` Expansion

`ToneInputMode` controls tones `1`–`6` (`q w e r t y` → `1 2 3 4 5 6`) and digit selection (`1`–`9`):
- **`1` (`QwertyAndContextDigits`, default)**: `qwerty` expands to tones `1`–`6` (e.g. `neit` → `nei5`, `neithouw` → `nei5hou2`, `daanqceq` → `daan1ce1`); digits `1`–`6` append as tone when matching Cantonese entries, otherwise select candidates. `Shift+1..9` always selects candidates.
- **`2` (`QwertyStrictDigitSelect`)**: `qwerty` expands to tones `1`–`6`; digits `1`–`9` strictly select candidates.
- **`0` (`Disabled`)**: `qwerty` tone mapping disabled; digits `1`–`6` remain context-aware.

---

## 5. Part C Readiness (macOS & iOS Integration)

`crates/chinglish-ffi` compiles to a `staticlib` with `include/chinglish.h` for Swift/Objective-C:

1. **Zero-copy `mmap` on iOS & macOS**:
   - Load `chinglish.ckdict` in Swift via `let data = try Data(contentsOf: dictURL, options: .mappedIfSafe)`.
   - Keep `data` retained for the lifetime of `CkEngine*` and pass its pointer to `ck_engine_from_borrowed_bytes(ptr, len)`. This keeps dirty heap memory near zero, well within iOS keyboard extensions' ~30–50 MB limit.
2. **macOS (`IMKInputController`) & iOS (`UIInputViewController`)**:
   - Create one shared `CkEngine*` and a `CkSession*` per controller.
   - Forward keystrokes to `ck_session_handle_key_json` and handle `pass_through`, `update` (marked text + candidate window), or `commit` (`insertText:` / `textDocumentProxy.insertText`).
