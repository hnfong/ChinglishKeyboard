#!/usr/bin/env python3
"""Extract English, Cangjie, and Cantonese TSV maps from raw sources in data/raw/."""

import argparse
import collections
import csv
import json
import math
import os
import re
import sys
import zipfile

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PROJECT_DIR = os.path.dirname(SCRIPT_DIR)
DEFAULT_RAW_DIR = os.path.join(PROJECT_DIR, "data", "raw")
OUT_DIR = os.path.join(PROJECT_DIR, "data", "processed")

SYLLABLE_RE = re.compile(r"^[a-z]+[1-6]$")


def clean_field(s: str) -> str:
    return s.replace("\t", " ").replace("\r", "").replace("\n", "").strip()


def load_unihan(zip_path: str):
    """Extract kCangjie and HK/core frequency signals from Unihan.zip (NO kCantonese)."""
    cangjie = {}
    hk_glyph = set()
    grade_level = {}
    core_2020 = set()

    with zipfile.ZipFile(zip_path, "r") as zf:
        with zf.open("Unihan_DictionaryLikeData.txt") as f:
            for raw in f:
                line = raw.decode("utf-8", errors="replace").strip()
                if not line or line.startswith("#"):
                    continue
                parts = line.split("\t")
                if len(parts) < 3:
                    continue
                cp_str, field, val = parts[0], parts[1], parts[2]
                if not cp_str.startswith("U+"):
                    continue
                ch = chr(int(cp_str[2:], 16))
                if field == "kCangjie":
                    cangjie[ch] = val.strip().lower()
                elif field == "kHKGlyph":
                    hk_glyph.add(ch)
                elif field == "kGradeLevel":
                    try:
                        grade_level[ch] = int(val.strip().split()[0])
                    except ValueError:
                        grade_level[ch] = 6
                elif field == "kUnihanCore2020":
                    core_2020.add(ch)

    return cangjie, hk_glyph, grade_level, core_2020


def char_weight(
    ch: str,
    corpus_freq: collections.Counter,
    hk_glyph: set,
    grade_level: dict,
    core_2020: set,
) -> int:
    w = 100
    if ch in core_2020:
        w += 250
    if ch in hk_glyph:
        w += 400
    if ch in grade_level:
        # Earlier grade (1..6) -> higher priority
        w += max(100, 380 - grade_level[ch] * 40)
    freq = corpus_freq.get(ch, 0)
    if freq > 0:
        # Bounded boost up to +600
        boost = min(600, int((freq ** 0.5) * 45))
        w += boost
    return w


def freq_score(cnt: int) -> int:
    """Unified monotonic frequency score across English & Cantonese (0..~39,200)."""
    if cnt <= 0:
        return 0
    return int(math.log1p(cnt) * 3500) + min(cnt, 500)


def load_word_counts(path: str) -> dict:
    counts = {}
    with open(path, "r", encoding="utf-8") as f:
        reader = csv.reader(f)
        _header = next(reader, None)
        for row in reader:
            if len(row) < 2:
                continue
            word = clean_field(row[0])
            if not word:
                continue
            try:
                cnt = int(row[1])
            except ValueError:
                continue
            if cnt > counts.get(word, 0):
                counts[word] = cnt
    return counts


def load_rime_cangjie_symbols(path: str) -> list:
    """Parse Rime cangjie.3-symbols-zx.dict.yaml (`columns: [code, text]`)."""
    items = []
    if not os.path.isfile(path):
        return items
    in_body = False
    with open(path, "r", encoding="utf-8") as f:
        for raw_line in f:
            line = raw_line.rstrip("\r\n")
            stripped = line.strip()
            if not in_body:
                if stripped == "...":
                    in_body = True
                continue
            if not stripped or stripped.startswith("#"):
                continue
            parts = line.split("\t")
            if len(parts) < 2:
                continue
            code = parts[0].strip().lower()
            sym = parts[1].strip("\r\n")
            if not code or not code.isalpha() or not sym:
                continue
            items.append((code, sym))
    return items


def main():
    parser = argparse.ArgumentParser(description="Extract raw dictionary sources into TSV maps.")
    parser.add_argument(
        "--raw-dir",
        default=DEFAULT_RAW_DIR,
        help=f"Directory containing raw source files (default: {DEFAULT_RAW_DIR})",
    )
    args = parser.parse_args()
    raw_dir = os.path.abspath(args.raw_dir)

    english_csv = os.path.join(raw_dir, "englishindex.csv")
    jyutpings_csv = os.path.join(raw_dir, "jyutpings.csv")
    jyutping_words_csv = os.path.join(raw_dir, "jyutping_words.csv")
    wordcount_csv = os.path.join(raw_dir, "existingwordcount.csv")
    unihan_zip = os.path.join(raw_dir, "Unihan.zip")

    for p in (english_csv, jyutpings_csv, jyutping_words_csv, wordcount_csv, unihan_zip):
        if not os.path.isfile(p):
            print(f"ERROR: missing raw source {p}", file=sys.stderr)
            sys.exit(1)

    os.makedirs(OUT_DIR, exist_ok=True)

    cangjie_map, hk_glyph, grade_level, core_2020 = load_unihan(unihan_zip)
    word_counts = load_word_counts(wordcount_csv)

    corpus_freq = collections.Counter()
    word_freq = collections.Counter()
    raw_english_items = []  # (norm_key, is_stemmed, cell_idx, var_idx, word, score)

    with open(english_csv, "r", encoding="utf-8") as f:
        reader = csv.reader(f)
        _header = next(reader, None)
        for row in reader:
            if not row:
                continue
            raw_key = row[0].strip()
            if not raw_key:
                continue
            is_stemmed = raw_key.startswith("!")
            base_key = raw_key[1:] if is_stemmed else raw_key
            norm_key = re.sub(r"[^a-z]", "", base_key.lower())
            if not norm_key:
                continue

            for cell_idx, cell in enumerate(row[1:]):
                try:
                    arr = json.loads(cell)
                except json.JSONDecodeError:
                    continue
                if not isinstance(arr, list) or len(arr) < 2:
                    continue
                text, score = str(arr[0]), int(arr[1])

                for var_idx, variant in enumerate(text.split(",")):
                    parts = variant.split(":")
                    word = clean_field(parts[0])
                    if not word:
                        continue

                    word_freq[word] += 1
                    for ch in word:
                        if ord(ch) >= 0x3400:
                            corpus_freq[ch] += 1

                    raw_english_items.append(
                        (norm_key, is_stemmed, cell_idx, var_idx, word, score)
                    )

    english_entries = {}  # (key, output) -> weight
    cantonese_entries = {}  # (key, output) -> weight

    # existingwordcount.csv aggregates total corpus frequency across ALL senses of a word or
    # character. Single-character Chinese entries are often polysemous or bound morphemes
    # (e.g., 死, 良, 爛 appearing with score=100 under "very" from idioms like 熱死 / 良久),
    # which inflates their raw corpus count relative to dedicated multi-character translations
    # like 非常, 十分, and 實在. Applying a slight -3 penalty on the englishindex score for
    # single-character English->Chinese outputs nudges dedicated multi-character words up while
    # keeping genuinely dominant single-character translations (我, 你, 水, 車) near the top.
    SINGLE_CHAR_ENG_SCORE_PENALTY = 3

    for norm_key, is_stemmed, cell_idx, var_idx, word, score in raw_english_items:
        pos_bonus = max(0, 18 - cell_idx) + max(0, 9 - var_idx * 3)
        wc = word_counts.get(word, 0)
        eff_score = max(0, score - SINGLE_CHAR_ENG_SCORE_PENALTY) if len(word) == 1 else score
        rel_scale = (min(eff_score, 100) / 100.0) ** 3
        eng_weight = (
            100_000
            + eff_score * 200
            + int(rel_scale * freq_score(wc))
            + (0 if is_stemmed else 60)
            + pos_bonus
        )
        emit_key = f"!{norm_key}" if is_stemmed else norm_key

        ek = (emit_key, word)
        if eng_weight > english_entries.get(ek, 0):
            english_entries[ek] = eng_weight

    # Extract single-character Jyutping strictly from jyutpings.csv
    jyutping_chars = 0
    with open(jyutpings_csv, "r", encoding="utf-8") as f:
        reader = csv.reader(f)
        _header = next(reader, None)
        for row in reader:
            if not row or len(row) < 2:
                continue
            ch = row[0]
            if len(ch) != 1 or ord(ch) < 0x2000:
                continue
            jyutping_chars += 1
            cw = char_weight(ch, corpus_freq, hk_glyph, grade_level, core_2020)
            f_score = freq_score(word_counts.get(ch, 0))
            for idx, jp_raw in enumerate(row[1:]):
                jp = jp_raw.strip().lower()
                if not SYLLABLE_RE.match(jp):
                    continue
                order_bonus = max(0, 40 - idx * 8)
                base_w = f_score + (cw // 2) + order_bonus
                w_toned = 121_500 + base_w
                w_toneless = 120_000 + base_w
                if w_toned > cantonese_entries.get((jp, ch), 0):
                    cantonese_entries[(jp, ch)] = w_toned
                tl = jp[:-1]
                if w_toneless > cantonese_entries.get((tl, ch), 0):
                    cantonese_entries[(tl, ch)] = w_toneless

    # Extract multi-character Cantonese words from jyutping_words.csv weighted by existingwordcount.csv
    # Emit (a) full match with tones, (b) full match sans tones, and (c) initial match.
    jyutping_word_count = 0
    with open(jyutping_words_csv, "r", encoding="utf-8") as f:
        reader = csv.reader(f)
        _header = next(reader, None)
        for row in reader:
            if not row or len(row) < 2:
                continue
            raw_w = clean_field(row[0])
            is_variant = raw_w.endswith("*")
            word = raw_w.rstrip("*")
            if len(word) < 2 or not any(ord(c) >= 0x3400 for c in word):
                continue

            cnt = word_counts.get(word, word_counts.get(raw_w, 0))
            if is_variant:
                cnt = (cnt * 85) // 100
            f_score = freq_score(cnt)

            matched_any = False
            for idx, jp_raw in enumerate(row[1:]):
                sylls = jp_raw.strip().lower().split()
                if len(sylls) < 2 or not all(SYLLABLE_RE.match(s) for s in sylls):
                    continue
                matched_any = True
                full_toned = "".join(sylls)
                full_toneless = "".join(s[:-1] for s in sylls)
                initials = "".join(s[0] for s in sylls)

                # Slight preference for primary reading order if wordcounts tie
                tie = max(0, 10 - idx * 2)
                w_full = 121_500 + f_score + tie
                w_tl = 120_000 + f_score + tie
                w_init = 10_000 + f_score + tie

                if w_full > cantonese_entries.get((full_toned, word), 0):
                    cantonese_entries[(full_toned, word)] = w_full
                if w_tl > cantonese_entries.get((full_toneless, word), 0):
                    cantonese_entries[(full_toneless, word)] = w_tl
                if len(initials) >= 2 and w_init > cantonese_entries.get((initials, word), 0):
                    cantonese_entries[(initials, word)] = w_init
            if matched_any:
                jyutping_word_count += 1

    # Emit Cangjie entries from Unihan kCangjie + ZX symbols YAML
    cangjie_entries = {}
    for ch, code in cangjie_map.items():
        if not code or not code.isalpha():
            continue
        w = char_weight(ch, corpus_freq, hk_glyph, grade_level, core_2020) + freq_score(
            word_counts.get(ch, 0)
        )
        ck = (code, ch)
        if w > cangjie_entries.get(ck, 0):
            cangjie_entries[ck] = w

    zx_yaml = os.path.join(raw_dir, "cangjie.3-symbols-zx.dict.yaml")
    zx_items = load_rime_cangjie_symbols(zx_yaml)
    for idx, (code, sym) in enumerate(zx_items):
        w = max(100, 1500 - idx)
        ck = (code, sym)
        if w > cangjie_entries.get(ck, 0):
            cangjie_entries[ck] = w

    def write_tsv(filename: str, entries: dict):
        path = os.path.join(OUT_DIR, filename)
        with open(path, "w", encoding="utf-8", newline="\n") as out:
            for (k, v), w in sorted(entries.items(), key=lambda item: (item[0][0], -item[1], item[0][1])):
                out.write(f"{k}\t{v}\t{w}\n")
        return path, len(entries)

    p_en, n_en = write_tsv("english.tsv", english_entries)
    p_cj, n_cj = write_tsv("cangjie.tsv", cangjie_entries)
    p_jp, n_jp = write_tsv("cantonese.tsv", cantonese_entries)

    print(f"Extracted English:   {n_en:>7} entries -> {p_en}")
    print(f"Extracted Cangjie:   {n_cj:>7} entries ({len(zx_items)} ZX symbols) -> {p_cj}")
    print(
        f"Extracted Cantonese: {n_jp:>7} entries ({jyutping_chars} chars + {jyutping_word_count} words) -> {p_jp}"
    )


if __name__ == "__main__":
    main()
