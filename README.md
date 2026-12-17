# ChinglishKeyboard

Type Chinese the way Hongkongers actually think — **English, Cangjie, and Cantonese Jyutping all at the same time**, with zero mode-switching.

(Human comment: vibe coded project. I disclaim all moral responsibility from this project except the data in `data/raw/`)

## Demo

[![ChinglishKeyboard Demo](docs/demo-poster.png)](docs/demo.mov)

*[Watch the full demo video (`docs/demo.mov`)](docs/demo.mov)*

---

## Unique Features

### 1. Three Input Methods, Simultaneously
Never switch keyboards mid-sentence. Type any of the following in the same input box:
- **English → Chinese**: `bicycle` (or `bicy`) → `單車`
- **Cangjie → Chinese** *(case-insensitive)*: `ab` or `AB` → `明`, including traditional `ZX` symbol codes (`zxab` → `，`, `zxcd` → `「`)
- **Cantonese Jyutping → Chinese**: `nei5` → `你`, `daan1ce1` → `單車`

Full Cangjie matches are always prioritized first, so experienced Cangjie typists get instant, predictable #1 hits even when a code overlaps with short English or Jyutping prefixes.

### 2. Three Ways to Type Cantonese Words
In addition to single characters (`nei5` → `你`), multi-character Cantonese words match however fast or loose you want to type:
- **Full with tones**: `daan1ce1` → `單車`
- **Full without tones**: `daance` → `單車`
- **Initials only**: `dc` → `得出` / `當初` / `調查` / `單車` (ranked by real-world Cantonese word frequency)

### 3. `QWERTY` Tones — Keep Numbers Strictly for Picking Candidates
Tired of reaching for the number row for tones or accidentally typing `5` instead of picking candidate #5?
- Use **`q w e r t y`** right on the home/top letter row for tones **`1 2 3 4 5 6`**:
  - `neit` → `nei5` → `你`
  - `daanqceq` → `daan1ce1` → `單車`
- **Default mode (`QWERTY only`)**: `q w e r t y` handles Cantonese tones while **`1`–`9` always select candidates** cleanly.
- Prefer number tones? Switch anytime from the floating status bar between:
  1. `Tone: QWERTY only (1-9 Select)` *(default)*
  2. `Tone: QWERTY + 1-6 (Context)` *(smart `1`–`6` tones + `Shift+1..9` select)*
  3. `Tone: 1-6 only (No QWERTY)` *(classic number tones)*

### 4. Smart Direct Chinese Punctuation
Type Chinese punctuation directly without breaking your flow:
- `, . ? ! ; : ( ) [ ] { } \ < > ~ " '` map straight to `， 。 ？ ！ ； ： （ ） 【 】 『 』 、 《 》 ～ “ ” ‘ ’` (with automatic open/close quote pairing).
- **One-stroke auto-commit**: Pressing punctuation while composing commits your candidate + punctuation together (`bicycle.` → `單車。`, `neit?` → `你？`, `AB,` → `明，`).
- Toggle full-width/half-width anytime with the **`，。` / `,.`** button.

### 5. Effortless "Chinglish" Flow
- Press **`Enter`** to commit your raw English text as-is (or commit the highlighted Chinese candidate if you navigated the popup with arrow keys).
- Press **`Space`** to commit the highlighted Chinese candidate.
- Press **`Ctrl+Space`** (or click **`中 / EN`**) to toggle the IME on or off.
- Toggle **`EN`**, **`倉`**, or **`粵`** individually in the floating status bar whenever you want to focus on a subset of schemes.

### 6. One-Line Web Drop-In
Drop a single script tag into any webpage and it automatically works across all `<textarea>` and `<input type="text">` fields (including dynamically added ones):

```html
<script src="dist/chinglishkeyboard.js"></script>
```

---

## Quick Start

```sh
make all     # Build everything and run all checks
make serve   # Open http://localhost:8000/demo.html to try it in your browser
```
