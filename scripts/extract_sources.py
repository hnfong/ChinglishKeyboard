#!/usr/bin/env python3
"""Extract English, Cangjie, and Cantonese TSV maps from raw sources in ../."""

import collections
import csv
import json
import os
import re
import sys
import zipfile

SCRIPT_DIR = os.path.dirname(os.path.abspath(__file__))
PROJECT_DIR = os.path.dirname(SCRIPT_DIR)
RAW_DIR = os.path.dirname(PROJECT_DIR)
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
        # Bounded log-like boost up to +600
        boost = min(600, int((freq ** 0.5) * 45))
        w += boost
    return w


def main():
    english_csv = os.path.join(RAW_DIR, "englishindex.csv")
    jyutpings_csv = os.path.join(RAW_DIR, "jyutpings.csv")
    unihan_zip = os.path.join(RAW_DIR, "Unihan.zip")

    for p in (english_csv, jyutpings_csv, unihan_zip):
        if not os.path.isfile(p):
            print(f"ERROR: missing raw source {p}", file=sys.stderr)
            sys.exit(1)

    os.makedirs(OUT_DIR, exist_ok=True)

    cangjie_map, hk_glyph, grade_level, core_2020 = load_unihan(unihan_zip)

    corpus_freq = collections.Counter()
    word_freq = collections.Counter()
    raw_english_items = []  # (norm_key, is_stemmed, cell_idx, var_idx, word, jps, score)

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
                        (norm_key, is_stemmed, cell_idx, var_idx, word, parts[1:], score)
                    )

    english_entries = {}  # (key, output) -> weight
    cantonese_entries = {}  # (key, output) -> weight

    for norm_key, is_stemmed, cell_idx, var_idx, word, jps, score in raw_english_items:
        pos_bonus = max(0, 18 - cell_idx) + max(0, 9 - var_idx * 3)
        freq_bonus = min(40, int((word_freq[word] ** 0.5) * 6))
        eng_weight = score * 10 + (0 if is_stemmed else 60) + pos_bonus + freq_bonus

        ek = (norm_key, word)
        if eng_weight > english_entries.get(ek, 0):
            english_entries[ek] = eng_weight

        # Extract multi-syllable Cantonese phrases from words.hk englishindex
        for jp_raw in jps:
            sylls = jp_raw.strip().lower().split()
            if len(sylls) >= 2 and all(SYLLABLE_RE.match(s) for s in sylls):
                toned = "".join(sylls)
                toneless = "".join(s[:-1] for s in sylls)
                pw = score * 9 + 120 + freq_bonus
                if pw > cantonese_entries.get((toned, word), 0):
                    cantonese_entries[(toned, word)] = pw
                pw_tl = score * 6 + 60 + freq_bonus
                if pw_tl > cantonese_entries.get((toneless, word), 0):
                    cantonese_entries[(toneless, word)] = pw_tl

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
            base_w = char_weight(ch, corpus_freq, hk_glyph, grade_level, core_2020)
            for idx, jp_raw in enumerate(row[1:]):
                jp = jp_raw.strip().lower()
                if not SYLLABLE_RE.match(jp):
                    continue
                order_bonus = max(0, 40 - idx * 8)
                w_toned = base_w + order_bonus + 120
                w_toneless = base_w + order_bonus
                if w_toned > cantonese_entries.get((jp, ch), 0):
                    cantonese_entries[(jp, ch)] = w_toned
                tl = jp[:-1]
                if w_toneless > cantonese_entries.get((tl, ch), 0):
                    cantonese_entries[(tl, ch)] = w_toneless

    # Emit Cangjie entries from Unihan kCangjie
    cangjie_entries = {}
    for ch, code in cangjie_map.items():
        if not code or not code.isalpha():
            continue
        w = char_weight(ch, corpus_freq, hk_glyph, grade_level, core_2020)
        ck = (code, ch)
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
    print(f"Extracted Cangjie:   {n_cj:>7} entries -> {p_cj}")
    print(f"Extracted Cantonese: {n_jp:>7} entries (from {jyutping_chars} chars + phrases) -> {p_jp}")


if __name__ == "__main__":
    main()
