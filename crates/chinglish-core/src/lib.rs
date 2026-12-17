//! Zero-copy `O(log n)` lookup core and UI-agnostic IME session for ChinglishKeyboard.

pub mod cantonese;
pub mod dict;
pub mod engine;
pub mod english;
pub mod json;
pub mod session;
pub mod types;

pub use cantonese::expand_qwerty_tones;
pub use dict::{DictError, Dictionary, BLOCK_SIZE, HEADER_SIZE, MAGIC, VERSION};
pub use engine::{short_prefix_slot, Engine, ShortPrefixCache, SHORT_CACHE_LEN};
pub use english::porter_stem;
pub use session::ImeSession;
pub use types::{
    Candidate, CompositionState, EngineConfig, KeyAction, KeyEvent, SourceKind, ToneInputMode,
    SOURCE_ALL, SOURCE_CANGJIE, SOURCE_CANTONESE, SOURCE_ENGLISH,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::Instant;

    fn build_test_ckdict(
        english: &[(&str, &str, u32)],
        cangjie: &[(&str, &str, u32)],
        cantonese: &[(&str, &str, u32)],
    ) -> Vec<u8> {
        let mut strings_blob: Vec<u8> = Vec::new();
        let mut output_map: HashMap<String, u32> = HashMap::new();
        let mut outputs: Vec<(u32, u16, u16)> = Vec::new();

        let mut intern_str = |s: &str| -> (u32, u16) {
            let off = strings_blob.len() as u32;
            strings_blob.extend_from_slice(s.as_bytes());
            (off, s.len() as u16)
        };

        for list in [english, cangjie, cantonese] {
            for &(_, out_s, _) in list {
                if !output_map.contains_key(out_s) {
                    let id = outputs.len() as u32;
                    let (off, len) = intern_str(out_s);
                    let is_single = if out_s.chars().count() == 1 { 1u16 } else { 0u16 };
                    outputs.push((off, len, is_single));
                    output_map.insert(out_s.to_string(), id);
                }
            }
        }

        let mut postings: Vec<(u32, u32)> = Vec::new();
        struct RawKeyEntry {
            key_off: u32,
            key_len: u16,
            cand_start: u32,
            cand_count: u16,
            max_weight: u32,
        }
        let mut source_entries: [Vec<RawKeyEntry>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut source_blocks: [Vec<(u32, u32)>; 3] = [Vec::new(), Vec::new(), Vec::new()];

        for (src_idx, list) in [english, cangjie, cantonese].iter().enumerate() {
            let mut by_key: HashMap<String, HashMap<u32, u32>> = HashMap::new();
            for &(k, out_s, w) in *list {
                let k_low = k.to_ascii_lowercase();
                let oid = output_map[out_s];
                let slot = by_key.entry(k_low).or_default().entry(oid).or_insert(0);
                if w > *slot {
                    *slot = w;
                }
            }
            let mut sorted_keys: Vec<String> = by_key.keys().cloned().collect();
            sorted_keys.sort();

            for k in sorted_keys {
                let mut pairs: Vec<(u32, u32)> = by_key[&k].iter().map(|(&a, &b)| (a, b)).collect();
                pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                let cand_start = postings.len() as u32;
                let cand_count = pairs.len() as u16;
                let max_weight = pairs[0].1;
                postings.extend(pairs);
                let (key_off, key_len) = intern_str(&k);
                source_entries[src_idx].push(RawKeyEntry {
                    key_off,
                    key_len,
                    cand_start,
                    cand_count,
                    max_weight,
                });
            }

            let entries = &source_entries[src_idx];
            for (b_idx, chunk) in entries.chunks(BLOCK_SIZE).enumerate() {
                let mut best_w = 0u32;
                let mut best_i = (b_idx * BLOCK_SIZE) as u32;
                for (offset, e) in chunk.iter().enumerate() {
                    if e.max_weight > best_w {
                        best_w = e.max_weight;
                        best_i = (b_idx * BLOCK_SIZE + offset) as u32;
                    }
                }
                source_blocks[src_idx].push((best_w, best_i));
            }
        }

        let mut buf = vec![0u8; HEADER_SIZE];
        buf[0..4].copy_from_slice(&MAGIC);
        buf[4..6].copy_from_slice(&VERSION.to_le_bytes());

        let strings_off = buf.len() as u32;
        let strings_len = strings_blob.len() as u32;
        buf.extend_from_slice(&strings_blob);

        let outputs_off = buf.len() as u32;
        let outputs_count = outputs.len() as u32;
        for (off, len, flags) in outputs {
            buf.extend_from_slice(&off.to_le_bytes());
            buf.extend_from_slice(&len.to_le_bytes());
            buf.extend_from_slice(&flags.to_le_bytes());
        }

        let postings_off = buf.len() as u32;
        let postings_count = postings.len() as u32;
        for (oid, w) in postings {
            buf.extend_from_slice(&oid.to_le_bytes());
            buf.extend_from_slice(&w.to_le_bytes());
        }

        let mut src_headers = [(0u32, 0u32, 0u32, 0u32); 3];
        for i in 0..3 {
            let e_off = buf.len() as u32;
            let e_cnt = source_entries[i].len() as u32;
            for e in &source_entries[i] {
                buf.extend_from_slice(&e.key_off.to_le_bytes());
                buf.extend_from_slice(&e.key_len.to_le_bytes());
                buf.extend_from_slice(&e.cand_count.to_le_bytes());
                buf.extend_from_slice(&e.cand_start.to_le_bytes());
                buf.extend_from_slice(&e.max_weight.to_le_bytes());
            }
            let b_off = buf.len() as u32;
            let b_cnt = source_blocks[i].len() as u32;
            for &(mw, bi) in &source_blocks[i] {
                buf.extend_from_slice(&mw.to_le_bytes());
                buf.extend_from_slice(&bi.to_le_bytes());
            }
            src_headers[i] = (e_off, e_cnt, b_off, b_cnt);
        }

        buf[8..12].copy_from_slice(&strings_off.to_le_bytes());
        buf[12..16].copy_from_slice(&strings_len.to_le_bytes());
        buf[16..20].copy_from_slice(&outputs_off.to_le_bytes());
        buf[20..24].copy_from_slice(&outputs_count.to_le_bytes());
        buf[24..28].copy_from_slice(&postings_off.to_le_bytes());
        buf[28..32].copy_from_slice(&postings_count.to_le_bytes());
        for (i, (eo, ec, bo, bc)) in src_headers.into_iter().enumerate() {
            let base = 32 + i * 16;
            buf[base..base + 4].copy_from_slice(&eo.to_le_bytes());
            buf[base + 4..base + 8].copy_from_slice(&ec.to_le_bytes());
            buf[base + 8..base + 12].copy_from_slice(&bo.to_le_bytes());
            buf[base + 12..base + 16].copy_from_slice(&bc.to_le_bytes());
        }
        buf
    }

    fn sample_bytes() -> Vec<u8> {
        build_test_ckdict(
            &[
                ("bicycle", "單車", 1000),
                ("bicyclelane", "單車徑", 400),
                ("car", "車", 950),
                ("hello", "你好", 900),
                ("apple", "蘋果", 850),
            ],
            &[
                ("ab", "明", 1000),
                ("a", "日", 1000),
                ("b", "月", 1000),
                ("rrwj", "單", 800),
                ("jwj", "車", 900),
            ],
            &[
                ("nei5", "你", 1200),
                ("nei", "你", 800),
                ("nei5", "妳", 500),
                ("hou2", "好", 1200),
                ("nei5hou2", "你好", 1300),
                ("daan1ce1", "單車", 1100),
                ("baat3", "八", 1000),
                ("waa2", "話", 900),
                ("waa", "話", 600),
                ("jyu6", "遇", 900),
                ("jyu", "魚", 800),
                ("ce3", "借", 500),
                ("ce1", "車", 1000),
            ],
        )
    }

    #[test]
    fn test_simultaneous_lookup_and_case_insensitivity() {
        let data = sample_bytes();
        let dict = Dictionary::from_bytes(&data).unwrap();
        let engine = Engine::new(&dict, EngineConfig::default());

        let res = engine.query("bicycle");
        assert_eq!(res[0].text, "單車");
        assert!(res[0].exact);

        let res_prefix = engine.query("BICY");
        assert_eq!(res_prefix[0].text, "單車");

        let res_ab_upper = engine.query("AB");
        assert_eq!(res_ab_upper[0].text, "明");
        assert_eq!(engine.query("ab")[0].text, "明");

        assert_eq!(engine.query("nei5")[0].text, "你");
        assert_eq!(engine.query("neit")[0].text, "你");
        assert_eq!(engine.query("NEIT")[0].text, "你");
        assert_eq!(engine.query("neithouw")[0].text, "你好");
        assert_eq!(engine.query("daanqceq")[0].text, "單車");
    }

    #[test]
    fn test_qwerty_tone_expansions() {
        assert!(expand_qwerty_tones("neit").contains(&"nei5".to_string()));
        assert!(expand_qwerty_tones("neithouw").contains(&"nei5hou2".to_string()));
        assert!(expand_qwerty_tones("daanqceq").contains(&"daan1ce1".to_string()));
        assert!(expand_qwerty_tones("baate").contains(&"baat3".to_string()));
        assert!(expand_qwerty_tones("waaw").contains(&"waa2".to_string()));
        assert!(expand_qwerty_tones("jyuy").contains(&"jyu6".to_string()));
        assert_eq!(expand_qwerty_tones("jyu")[0], "jyu");
        assert_eq!(expand_qwerty_tones("waa")[0], "waa");
    }

    #[test]
    fn test_cangjie_exact_always_highest_priority() {
        let blob = build_test_ckdict(
            &[("ab", "英詞", 50_000)],
            &[("ab", "明", 100)],
            &[("ab", "粵詞", 50_000)],
        );
        let dict = Dictionary::from_bytes(&blob).unwrap();
        let engine = Engine::new(&dict, EngineConfig::default());
        let res = engine.query("ab");
        assert_eq!(res[0].text, "明");
        assert!(res[0].sources & SOURCE_CANGJIE != 0);
    }

    #[test]
    fn test_tone_modes_and_candidate_selection() {
        assert_eq!(ToneInputMode::default(), ToneInputMode::QwertyStrictDigitSelect);

        let data = sample_bytes();
        let dict = Dictionary::from_bytes(&data).unwrap();

        // Default is Mode 2: QwertyStrictDigitSelect (1-9 always selects; qwerty handles tones)
        let mut s2 = ImeSession::new(Engine::new(&dict, EngineConfig::default()));
        assert_eq!(s2.state().tone_mode, ToneInputMode::QwertyStrictDigitSelect);
        for ch in ["n", "e", "i"] {
            s2.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s2.handle_key(KeyEvent::simple("1")),
            KeyAction::Commit("你".to_string())
        );
        for ch in ["n", "e", "i", "t"] {
            s2.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(s2.state().candidates[0].text, "你");
        assert!(matches!(
            s2.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        assert_eq!(s2.select_candidate(0), KeyAction::Commit("你".to_string()));

        // Mode 1: QwertyAndContextDigits
        let mut cfg1 = EngineConfig::default();
        cfg1.tone_mode = ToneInputMode::QwertyAndContextDigits;
        let mut s1 = ImeSession::new(Engine::new(&dict, cfg1));
        for ch in ["n", "e", "i"] {
            s1.handle_key(KeyEvent::simple(ch));
        }
        let act = s1.handle_key(KeyEvent::simple("5"));
        match act {
            KeyAction::UpdateComposition(st) => {
                assert_eq!(st.raw_input, "nei5");
                assert_eq!(st.candidates[0].text, "你");
            }
            other => panic!("expected UpdateComposition, got {other:?}"),
        }
        assert!(matches!(
            s1.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        assert_eq!(s1.select_candidate(0), KeyAction::Commit("你".to_string()));

        for ch in ["n", "e", "i"] {
            s1.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s1.handle_key(KeyEvent::with_shift("1")),
            KeyAction::Commit("你".to_string())
        );

        // Mode 0: Disabled qwerty
        let mut cfg0 = EngineConfig::default();
        cfg0.tone_mode = ToneInputMode::Disabled;
        let mut s0 = ImeSession::new(Engine::new(&dict, cfg0));
        for ch in ["n", "e", "i", "t"] {
            s0.handle_key(KeyEvent::simple(ch));
        }
        assert!(s0.state().candidates.is_empty());
        s0.handle_key(KeyEvent::simple("Backspace"));
        s0.handle_key(KeyEvent::simple("5"));
        assert_eq!(s0.state().raw_input, "nei5");
        assert_eq!(s0.state().candidates[0].text, "你");
    }

    #[test]
    fn test_direct_full_width_punctuation() {
        let data = sample_bytes();
        let dict = Dictionary::from_bytes(&data).unwrap();
        let mut s = ImeSession::new(Engine::new(&dict, EngineConfig::default()));

        // Direct punctuation on empty buffer
        for (k, expected) in [
            (",", "，"),
            (".", "。"),
            ("?", "？"),
            ("!", "！"),
            (";", "；"),
            (":", "："),
            ("(", "（"),
            (")", "）"),
            ("[", "【"),
            ("]", "】"),
            ("{", "『"),
            ("}", "』"),
            ("\\", "、"),
            ("<", "《"),
            (">", "》"),
            ("~", "～"),
            ("\"", "“"),
            ("\"", "”"),
            ("'", "‘"),
            ("'", "’"),
        ] {
            assert_eq!(
                s.handle_key(KeyEvent::simple(k)),
                KeyAction::Commit(expected.to_string()),
                "failed for key {k:?}"
            );
        }

        // Auto-commit active composition + full-width punctuation
        for ch in ["b", "i", "c", "y", "c", "l", "e"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s.handle_key(KeyEvent::simple(".")),
            KeyAction::Commit("單車。".to_string())
        );

        for ch in ["n", "e", "i", "t"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s.handle_key(KeyEvent::simple("?")),
            KeyAction::Commit("你？".to_string())
        );

        for ch in ["A", "B"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s.handle_key(KeyEvent::simple(",")),
            KeyAction::Commit("明，".to_string())
        );

        // Toggle off full_width_punct -> PassThrough on empty, half-width on composing
        s.set_full_width_punct(false);
        assert_eq!(s.handle_key(KeyEvent::simple(",")), KeyAction::PassThrough);
        for ch in ["A", "B"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s.handle_key(KeyEvent::simple(",")),
            KeyAction::Commit("明,".to_string())
        );

        // IME disabled -> PassThrough even if full_width_punct is true
        s.set_full_width_punct(true);
        s.set_enabled(false);
        assert_eq!(s.handle_key(KeyEvent::simple(".")), KeyAction::PassThrough);
    }

    #[test]
    fn test_enter_commits_raw_or_arrow_selected_candidate() {
        let data = sample_bytes();
        let dict = Dictionary::from_bytes(&data).unwrap();
        let mut s = ImeSession::new(Engine::new(&dict, EngineConfig::default()));

        // Untouched composition: Enter commits raw Latin text.
        for ch in ["b", "i", "c", "y", "c", "l", "e"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s.handle_key(KeyEvent::simple("Enter")),
            KeyAction::Commit("bicycle".to_string())
        );

        // ArrowDown then Enter commits the highlighted candidate.
        for ch in ["b", "i", "c", "y"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        let st_down = match s.handle_key(KeyEvent::simple("ArrowDown")) {
            KeyAction::UpdateComposition(st) => st,
            other => panic!("expected UpdateComposition, got {other:?}"),
        };
        assert_eq!(st_down.highlighted, 1);
        let second = st_down.candidates[1].text.clone();
        assert_eq!(s.handle_key(KeyEvent::simple("Enter")), KeyAction::Commit(second));

        // Navigating down then back up to index 0 still counts as selected -> commits #1.
        for ch in ["b", "i", "c", "y"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        s.handle_key(KeyEvent::simple("ArrowDown"));
        s.handle_key(KeyEvent::simple("ArrowUp"));
        assert_eq!(s.state().highlighted, 0);
        assert_eq!(
            s.handle_key(KeyEvent::simple("Enter")),
            KeyAction::Commit("單車".to_string())
        );

        // Typing another letter after ArrowDown resets selection -> Enter commits raw input.
        for ch in ["b", "i", "c", "y"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        s.handle_key(KeyEvent::simple("ArrowDown"));
        for ch in ["c", "l", "e"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s.handle_key(KeyEvent::simple("Enter")),
            KeyAction::Commit("bicycle".to_string())
        );
    }

    #[test]
    fn test_space_unambiguous_cangjie_vs_ambiguous() {
        let blob = build_test_ckdict(
            &[("bicycle", "單車", 1000)],
            &[
                ("ab", "明", 1000),
                ("a", "日", 1000),
                ("a", "曰", 500),
            ],
            &[("ab", "阿爸", 900)],
        );
        let dict = Dictionary::from_bytes(&blob).unwrap();
        let mut s = ImeSession::new(Engine::new(&dict, EngineConfig::default()));

        // Unique Cangjie ("ab" -> "明") commits immediately on Space even if Cantonese also matches "ab".
        for ch in ["a", "b"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert_eq!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::Commit("明".to_string())
        );

        // Ambiguous Cangjie ("a" -> "日", "曰") opens popup on first Space; second Space commits #1.
        s.handle_key(KeyEvent::simple("a"));
        assert!(matches!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        assert_eq!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::Commit("日".to_string())
        );

        // Typing a letter after Space opens popup commits #1 and begins new composition.
        s.handle_key(KeyEvent::simple("a"));
        assert!(matches!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        match s.handle_key(KeyEvent::simple("b")) {
            KeyAction::CommitAndUpdate { text, state } => {
                assert_eq!(text, "日");
                assert_eq!(state.raw_input, "b");
            }
            other => panic!("expected CommitAndUpdate, got {other:?}"),
        }
        s.reset();

        // ArrowDown after Space moves highlight, then typing a letter commits that highlighted candidate.
        s.handle_key(KeyEvent::simple("a"));
        s.handle_key(KeyEvent::simple(" "));
        s.handle_key(KeyEvent::simple("ArrowDown"));
        match s.handle_key(KeyEvent::simple("b")) {
            KeyAction::CommitAndUpdate { text, state } => {
                assert_eq!(text, "曰");
                assert_eq!(state.raw_input, "b");
            }
            other => panic!("expected CommitAndUpdate, got {other:?}"),
        }
        s.reset();

        // After Space opens popup: Enter commits #1, digit selects, Escape cancels.
        s.handle_key(KeyEvent::simple("a"));
        s.handle_key(KeyEvent::simple(" "));
        assert_eq!(
            s.handle_key(KeyEvent::simple("Enter")),
            KeyAction::Commit("日".to_string())
        );

        s.handle_key(KeyEvent::simple("a"));
        s.handle_key(KeyEvent::simple(" "));
        assert_eq!(
            s.handle_key(KeyEvent::simple("2")),
            KeyAction::Commit("曰".to_string())
        );

        s.handle_key(KeyEvent::simple("a"));
        s.handle_key(KeyEvent::simple(" "));
        assert!(matches!(
            s.handle_key(KeyEvent::simple("Escape")),
            KeyAction::UpdateComposition(st) if st.raw_input.is_empty()
        ));

        // Non-Cangjie ("bicycle"): first Space opens popup; second Space or new letter commits #1.
        for ch in ["b", "i", "c", "y", "c", "l", "e"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert!(matches!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        assert_eq!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::Commit("單車".to_string())
        );

        for ch in ["b", "i", "c", "y", "c", "l", "e"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert!(matches!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        match s.handle_key(KeyEvent::simple("a")) {
            KeyAction::CommitAndUpdate { text, state } => {
                assert_eq!(text, "單車");
                assert_eq!(state.raw_input, "a");
            }
            other => panic!("expected CommitAndUpdate, got {other:?}"),
        }
        s.reset();

        // With Cangjie disabled, "ab" waits on first Space and commits #1 ("阿爸") on second Space.
        s.set_sources(SOURCE_ENGLISH | SOURCE_CANTONESE);
        for ch in ["a", "b"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert!(matches!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        assert_eq!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::Commit("阿爸".to_string())
        );
    }

    #[test]
    fn test_cangjie_z_wildcard() {
        let blob = build_test_ckdict(
            &[("zoo", "動物園", 1200)],
            &[
                ("onf", "你", 1000),
                ("otf", "無", 900),
                ("ohvf", "係", 950),
                ("zxab", "，", 1000),
            ],
            &[("zoi", "再", 1000)],
        );
        let dict = Dictionary::from_bytes(&blob).unwrap();
        let engine = Engine::new(&dict, EngineConfig::default());

        // Single-radical Z wildcard ('ozf' matches 'onf' and 'otf', not 4-char 'ohvf')
        let ozf = engine.query("ozf");
        assert_eq!(ozf[0].text, "你");
        assert_eq!(ozf[0].hint, "onf");
        assert!(ozf.iter().any(|c| c.text == "無" && c.hint == "otf"));
        assert!(!ozf.iter().any(|c| c.text == "係"));
        assert_eq!(engine.query("OZF")[0].text, "你");

        // Multi-Z leading wildcard ('zzzf' matches 4-char 'ohvf')
        let zzzf = engine.query("zzzf");
        assert_eq!(zzzf[0].text, "係");
        assert_eq!(zzzf[0].hint, "ohvf");

        // 'zx..' still matches symbol codes, while wildcard never matches 'zx..'
        assert_eq!(engine.query("zxab")[0].text, "，");
        let zzzb = engine.query("zzzb");
        assert!(!zzzb.iter().any(|c| c.text == "，"));

        // Exact English/Cantonese words with 'z' keep #1 over wildcard Cangjie matches
        assert_eq!(engine.query("zoo")[0].text, "動物園");
        assert_eq!(engine.query("zoi")[0].text, "再");

        // Wildcard matches require Space popup before committing (no 1-stroke unique auto-commit)
        let mut s = ImeSession::new(engine);
        for ch in ["o", "z", "f"] {
            s.handle_key(KeyEvent::simple(ch));
        }
        assert!(matches!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::UpdateComposition(_)
        ));
        assert_eq!(
            s.handle_key(KeyEvent::simple(" ")),
            KeyAction::Commit("你".to_string())
        );
    }

    #[test]
    fn test_porter_stemmer_and_bang_stem_lookup() {
        assert_eq!(porter_stem("briefcases"), "briefcas");
        assert_eq!(porter_stem("bicycles"), "bicycl");
        assert_eq!(porter_stem("sceneries"), "sceneri");
        assert_eq!(porter_stem("running"), "run");

        let blob = build_test_ckdict(
            &[
                ("bicycle", "單車", 1060),
                ("!bicycl", "單車", 1000),
                ("!briefcas", "公事包", 1000),
                ("!cat", "貓", 1000),
            ],
            &[],
            &[],
        );
        let dict = Dictionary::from_bytes(&blob).unwrap();
        let engine = Engine::new(&dict, EngineConfig::default());

        let res_bc = engine.query("briefcases");
        assert_eq!(res_bc[0].text, "公事包");
        assert_eq!(res_bc[0].hint, "briefcas");

        let res_bicycles = engine.query("bicycles");
        assert_eq!(res_bicycles[0].text, "單車");

        // Queries <= 6 chars skip the Porter stemmer fallback
        assert!(engine.query("cats").is_empty());

        // Normal prefix lookup does not leak `!`-prefixed keys into hints
        let res_prefix = engine.query("bicy");
        assert_eq!(res_prefix[0].text, "單車");
        assert_eq!(res_prefix[0].hint, "bicycle");
    }

    #[test]
    fn test_json_encoding() {
        let data = sample_bytes();
        let dict = Dictionary::from_bytes(&data).unwrap();
        let mut session = ImeSession::new(Engine::new(&dict, EngineConfig::default()));
        let act = session.handle_key(KeyEvent::simple("a"));
        let json_str = json::encode_key_action(&act);
        assert!(json_str.contains("\"type\":\"update\""));
        assert!(json_str.contains("\"raw_input\":\"a\""));
        assert!(json_str.contains("日"));

        session.reset();
        for ch in ["b", "i", "c", "y"] {
            session.handle_key(KeyEvent::simple(ch));
        }
        session.handle_key(KeyEvent::simple(" "));
        let act2 = session.handle_key(KeyEvent::simple("b"));
        let json_str2 = json::encode_key_action(&act2);
        assert!(json_str2.contains("\"type\":\"commit_and_update\""));
        assert!(json_str2.contains("\"text\":\"單車\""));
        assert!(json_str2.contains("\"raw_input\":\"b\""));
    }

    #[test]
    fn test_short_prefix_cache_exact_parity_and_invalidation() {
        assert_eq!(short_prefix_slot("a"), Some(0));
        assert_eq!(short_prefix_slot("z"), Some(25));
        assert_eq!(short_prefix_slot("aa"), Some(26));
        assert_eq!(short_prefix_slot("zz"), Some(701));
        assert_eq!(short_prefix_slot("abc"), None);
        assert_eq!(short_prefix_slot("a1"), None);

        let data = sample_bytes();
        let dict = Dictionary::from_bytes(&data).unwrap();
        let mut cached_engine = Engine::new(&dict, EngineConfig::default());
        let uncached_engine = Engine::new(&dict, EngineConfig::default());

        let cache = cached_engine.precompute_short_cache();
        assert_eq!(cache.get(short_prefix_slot("ab").unwrap()), uncached_engine.query("ab").as_slice());

        for q in ["a", "b", "ab", "AB", "dc", "nh", "bicycle"] {
            assert_eq!(cached_engine.query(q), uncached_engine.query(q), "parity mismatch for {q:?}");
        }

        // Verify session invalidates/recomputes short cache when sources or tone_mode change
        let mut session = ImeSession::new(cached_engine);
        session.set_sources(SOURCE_ENGLISH);
        for ch in ["a", "b"] {
            session.handle_key(KeyEvent::simple(ch));
        }
        assert!(session.state().candidates.iter().all(|c| (c.sources & SOURCE_CANGJIE) == 0));
    }

    #[test]
    fn test_150k_synthetic_benchmark() {
        let mut eng_owned: Vec<(String, String, u32)> = Vec::with_capacity(60_000);
        let mut cj_owned: Vec<(String, String, u32)> = Vec::with_capacity(45_000);
        let mut jp_owned: Vec<(String, String, u32)> = Vec::with_capacity(45_000);

        for i in 0..60_000u32 {
            let k = format!("a{:05}", i);
            let v = format!("詞{:05}", i);
            eng_owned.push((k, v, (i % 1000) + 1));
        }
        eng_owned.push(("bicycle".to_string(), "單車".to_string(), 1000));
        for i in 0..45_000u32 {
            let k = format!("cj{:05}", i);
            let v = format!("字{:05}", i);
            cj_owned.push((k, v, (i % 1000) + 1));
        }
        cj_owned.push(("ab".to_string(), "明".to_string(), 1000));
        for i in 0..45_000u32 {
            let k = format!("nei{:04}5", i);
            let v = format!("粵{:05}", i);
            jp_owned.push((k, v, (i % 1000) + 1));
        }
        jp_owned.push(("nei5".to_string(), "你".to_string(), 1500));

        let eng_ref: Vec<(&str, &str, u32)> = eng_owned
            .iter()
            .map(|(k, v, w)| (k.as_str(), v.as_str(), *w))
            .collect();
        let cj_ref: Vec<(&str, &str, u32)> = cj_owned
            .iter()
            .map(|(k, v, w)| (k.as_str(), v.as_str(), *w))
            .collect();
        let jp_ref: Vec<(&str, &str, u32)> = jp_owned
            .iter()
            .map(|(k, v, w)| (k.as_str(), v.as_str(), *w))
            .collect();

        let blob = build_test_ckdict(&eng_ref, &cj_ref, &jp_ref);
        let dict = Dictionary::from_bytes(&blob).unwrap();
        let engine = Engine::new(&dict, EngineConfig::default());

        for q in ["a", "a59", "bicy", "bicycle", "ab", "nei", "nei5", "neit"] {
            let t0 = Instant::now();
            let res = engine.query(q);
            let elapsed = t0.elapsed();
            println!("150k query({q:?}) -> {} results in {:?}", res.len(), elapsed);
            assert!(!res.is_empty(), "expected results for {q}");
            assert!(
                elapsed.as_millis() < 10,
                "query {q:?} too slow: {elapsed:?}"
            );
        }
    }
}
