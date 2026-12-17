//! Cantonese Jyutping normalization and `qwerty` -> `1..6` tone expansion.

const MAX_VARIANTS: usize = 8;

/// Maps a tone letter (`q w e r t y`, case-insensitive) to its Jyutping tone digit (`1..6`).
#[inline]
pub const fn qwerty_tone_digit(b: u8) -> Option<u8> {
    match b.to_ascii_lowercase() {
        b'q' => Some(b'1'),
        b'w' => Some(b'2'),
        b'e' => Some(b'3'),
        b'r' => Some(b'4'),
        b't' => Some(b'5'),
        b'y' => Some(b'6'),
        _ => None,
    }
}

#[inline]
fn is_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Expands a lowercased ASCII query into candidate Jyutping strings by interpreting
/// `q/w/e/r/t/y` as tone digits `1..6` where valid in Jyutping phonology.
///
/// Always returns the literal `query` first, followed by deduplicated variants.
pub fn expand_qwerty_tones(query: &str) -> Vec<String> {
    let bytes = query.as_bytes();
    if bytes.is_empty() || !bytes.iter().all(|b| b.is_ascii_alphanumeric()) {
        return Vec::new();
    }

    let mut results = Vec::with_capacity(MAX_VARIANTS);
    results.push(query.to_string());

    // Fast path: if none of q/w/e/r/t/y appear, only literal query is needed.
    if !bytes
        .iter()
        .any(|b| matches!(b, b'q' | b'w' | b'e' | b'r' | b't' | b'y'))
    {
        return results;
    }

    let mut states: Vec<Vec<u8>> = vec![Vec::with_capacity(bytes.len())];

    for (i, &b) in bytes.iter().enumerate() {
        let next = bytes.get(i + 1).copied();
        let prev = if i > 0 { Some(bytes[i - 1]) } else { None };

        // Determine (can_keep_letter, optional_tone_digit)
        let (keep, tone): (bool, Option<u8>) = match b {
            // 'q' and 'r' do not exist in standard Jyutping syllables.
            b'q' => (i == 0, Some(b'1')),
            b'r' => (i == 0, Some(b'4')),
            // 'y' only exists in Jyutping as `jy` / `jyu...`.
            b'y' => {
                let is_jyu = prev == Some(b'j') && (next.is_none() || next == Some(b'u'));
                (is_jyu, if i >= 1 { Some(b'6') } else { None })
            }
            // 'w' only appears as onset before a vowel (or as partial `gw` / `kw` prefix).
            b'w' => {
                let before_vowel = next.is_some_and(is_vowel);
                let partial_labiovelar =
                    next.is_none() && matches!(prev, Some(b'g') | Some(b'k'));
                let can_keep = before_vowel || partial_labiovelar || i == 0;
                let can_tone = i >= 1 && !before_vowel;
                (can_keep, if can_tone { Some(b'2') } else { None })
            }
            // 'e' can be a vowel OR tone 3 (e.g. `baate` -> `baat3`, `cee` -> `ce3`).
            b'e' => {
                let is_diphthong = matches!(next, Some(b'i') | Some(b'o') | Some(b'u'));
                let can_tone = i >= 1 && !is_diphthong;
                (true, if can_tone { Some(b'3') } else { None })
            }
            // 't' can be onset, coda, OR tone 5 (e.g. `neit` -> `nei5`, `neithouw` -> `nei5hou2`).
            b't' => {
                let can_tone = i >= 1;
                (true, if can_tone { Some(b'5') } else { None })
            }
            _ => (true, None),
        };

        let mut next_states: Vec<Vec<u8>> = Vec::with_capacity(states.len() * 2);
        // Prefer tone-converted branch first when unambiguous or at word/syllable end
        // so we never drop `nei5` when capping variants.
        for s in &states {
            if let Some(digit) = tone {
                if next_states.len() < MAX_VARIANTS {
                    let mut v = s.clone();
                    v.push(digit);
                    next_states.push(v);
                }
            }
            if keep && next_states.len() < MAX_VARIANTS {
                let mut v = s.clone();
                v.push(b);
                next_states.push(v);
            }
        }
        if next_states.is_empty() {
            break;
        }
        states = next_states;
    }

    for s in states {
        if let Ok(variant) = String::from_utf8(s) {
            if !results.contains(&variant) {
                results.push(variant);
                if results.len() >= MAX_VARIANTS {
                    break;
                }
            }
        }
    }
    results
}
