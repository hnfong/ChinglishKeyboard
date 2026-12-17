# ChinglishKeyboard

Type Chinese the way Hongkongers actually think — **English, Cangjie, and Cantonese Jyutping all at the same time**, with zero mode-switching.

(Human comment: vibe coded project. I disclaim all moral responsibility from this project except the data in `data/raw/`)

## Demo


https://github.com/user-attachments/assets/d2b6f66a-3a7f-4d2c-bf10-4ecc17c28612

[Video link](docs/demo.mov)

---

## Unique Features

### 1. Three Input Methods, Simultaneously
Never switch keyboards mid-sentence. Type any of the following in the same input box:
- **English → Chinese**: `bicycle` (or `bicy`) → `單車`
- **Cangjie → Chinese** *(case-insensitive)*: `ab` or `AB` → `明`, `Z` wildcard per radical (`ozf` / `人Z火` → `你`), and traditional `ZX` symbol codes (`zxab` → `，`, `zxcd` → `「`)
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
- Press **`Space`** to commit an unambiguous Cangjie match immediately — otherwise open the candidate popup (then pick a candidate, or press **`Space`** / **`Enter`** / keep typing to commit #1 automatically).
- Press **`Ctrl+Space`** (or click **`中 / EN`**) to toggle the IME on or off.
- Toggle **`EN`**, **`倉`**, or **`粵`** individually in the floating status bar whenever you want to focus on a subset of schemes.

### 6. One-Line Web Drop-In
Drop a single script tag into any webpage and it automatically works across all `<textarea>` and `<input type="text">` fields (including dynamically added ones):

```html
<script src="dist/chinglishkeyboard.js"></script>
```

### 7. Native macOS Input Method (with Smart Cangjie Flow)
Type system-wide in any macOS app with zero browser dependency:
- **Zero-flicker popup delay**: Candidate popup waits `200 ms` after your last keystroke (configurable in Settings), so experienced Cangjie typists can type fast and hit **`Space`** without any popup distraction.
- **Inline Cangjie radicals**: Before the popup appears, `≤ 5` ASCII letters render live as Cangjie radicals (`a` → `日`, `b` → `月`) right at your text cursor — automatically switching to Latin once input exceeds 5 letters or when the candidate popup opens.

---

## Prerequisites for Building

- **Core (Dictionary & CLI)**:
  - **Rust toolchain** (`cargo`, `rustc`) — offline build, zero external crates.io dependencies
  - **Python 3** (`python3`) — standard library only
  - **`make`**
- **macOS Input Method** (`make macos`, `make local-install-mac`, `make test-swift`):
  - **macOS 13+** with **Xcode Command Line Tools** (`xcode-select --install`, providing `swiftc`, `plutil`, `tiffutil`, `codesign`)
- **Web / WebAssembly** (`make all`, `make wasm`, `make test`):
  - Rust WASM target: `rustup target add wasm32-unknown-unknown`
  - **Node.js** (`node`) — only needed for running the E2E test suite (`make test`); zero npm packages required

---

## macOS Installation & Usage

### Install
Build and install the macOS Input Method into `~/Library/Input Methods/` with a single command:

```sh
make local-install-mac   # Build ChinglishKeyboard.app, install it, and restart the IME
```

*(First run also compiles the dictionary automatically if it hasn't been built yet.)* If you only want to build the app bundle without installing it, run `make macos`.

### Enable in System Settings
1. Open **System Settings → Keyboard → Text Input → Input Sources → Edit…**
2. Click **`+`**, search for **Chinglish**, and add it.
   *(If macOS does not show a newly installed input method right away, log out and log back in, or remove and re-add it if updating an older version cached an old name/icon.)*

### Keys & Navigation
- **`Space`**: Commit an unambiguous Cangjie match immediately; otherwise open the candidate popup (pressing **`Space`** again or continuing to type commits `#1` / highlighted candidate).
- **`1`–`9`**: Commit candidate 1–9 on the current page.
- **`↑` / `↓` or `Tab`**: Move highlight up/down through candidates (shows the popup immediately).
- **`←` / `→`, `PageUp` / `PageDown`, `-` / `=`**: Previous / next candidate page.
- **`Enter`**: Commit your raw English input as-is — or commit the highlighted candidate if you navigated with arrow keys.
- **`Esc`**: Clear the current composition.

### Settings
Click the **`中`** input source icon in the macOS menu bar and choose **ChinglishKeyboard Settings…** to configure:
- **Cantonese Tone Input** (`QWERTY Tones (1-9 Select)`, `QWERTY + Context 1-6`, or `1-6 Tones Only (No QWERTY)`)
- **Enabled Dictionaries** (`English (EN)`, `Cangjie (倉)`, `Cantonese Jyutping (粵)`)
- **Full-width Chinese punctuation** (`，。？！`)
- **Candidate Popup Delay** (`Instant 0 ms` up to `1000 ms`, default `200 ms`)

### Update & Uninstall
- **Update**: Pull the latest changes and run `make local-install-mac`.
- **Uninstall**: Remove **Chinglish** in **System Settings → Keyboard → Input Sources**, then run:
  ```sh
  rm -rf ~/Library/Input\ Methods/ChinglishKeyboard.app && killall ChinglishKeyboard || true
  ```

---

## Quick Start

```sh
make all                 # Extract data, compile dictionary, build WASM + Web, and run all tests
make serve               # Open http://localhost:8000/demo.html to try the Web IME
make local-install-mac   # Build & install the native macOS Input Method
```
