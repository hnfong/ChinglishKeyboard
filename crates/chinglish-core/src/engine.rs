//! Simultaneous multi-source lookup and ranking engine.

use std::collections::HashMap;
use std::sync::Arc;

use crate::cantonese::expand_qwerty_tones;
use crate::dict::{Dictionary, KeyMatch};
use crate::english::porter_stem;
use crate::types::{Candidate, EngineConfig, SourceKind, ToneInputMode};

/// Number of precomputed 1- and 2-letter lowercase ASCII slots (`26 + 26*26`).
pub const SHORT_CACHE_LEN: usize = 26 + 26 * 26;

/// Maps a normalized lowercased ASCII query of length 1 or 2 into `0..702`.
#[inline]
pub fn short_prefix_slot(q: &str) -> Option<usize> {
    let b = q.as_bytes();
    match b.len() {
        1 if b[0].is_ascii_lowercase() => Some((b[0] - b'a') as usize),
        2 if b[0].is_ascii_lowercase() && b[1].is_ascii_lowercase() => {
            Some(26 + ((b[0] - b'a') as usize) * 26 + ((b[1] - b'a') as usize))
        }
        _ => None,
    }
}

/// Shared `O(1)` lookup table for all 702 single- and two-letter ASCII queries (`a..z`, `aa..zz`).
#[derive(Clone, Debug)]
pub struct ShortPrefixCache {
    enabled_sources: u8,
    tone_mode: ToneInputMode,
    max_candidates: usize,
    source_weights: [u32; 3],
    entries: Arc<[Vec<Candidate>]>,
}

impl ShortPrefixCache {
    #[inline]
    fn matches_config(&self, cfg: &EngineConfig) -> bool {
        self.enabled_sources == cfg.enabled_sources
            && self.tone_mode == cfg.tone_mode
            && self.max_candidates == cfg.max_candidates
            && self.source_weights == cfg.source_weights
    }

    #[inline]
    pub fn get(&self, slot: usize) -> &[Candidate] {
        &self.entries[slot]
    }
}

/// Lookup engine querying English, Cangjie, and Cantonese indices simultaneously.
pub struct Engine<'a> {
    dict: &'a Dictionary<'a>,
    config: EngineConfig,
    short_cache: Option<ShortPrefixCache>,
}

impl<'a> Engine<'a> {
    pub fn new(dict: &'a Dictionary<'a>, config: EngineConfig) -> Self {
        Self {
            dict,
            config,
            short_cache: None,
        }
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn config_mut(&mut self) -> &mut EngineConfig {
        &mut self.config
    }

    pub fn dict(&self) -> &'a Dictionary<'a> {
        self.dict
    }

    pub fn has_short_cache(&self) -> bool {
        self.short_cache.is_some()
    }

    /// Attaches a precomputed `ShortPrefixCache` in `O(1)` via `Arc`.
    pub fn set_short_cache(&mut self, cache: ShortPrefixCache) {
        self.short_cache = Some(cache);
    }

    /// Precomputes all 702 `a..z` and `aa..zz` query results for the current config.
    pub fn precompute_short_cache(&mut self) -> ShortPrefixCache {
        let mut entries: Vec<Vec<Candidate>> = Vec::with_capacity(SHORT_CACHE_LEN);
        let mut key_buf = [0u8; 2];

        for c1 in b'a'..=b'z' {
            key_buf[0] = c1;
            let q = std::str::from_utf8(&key_buf[..1]).unwrap_or("");
            entries.push(self.query_uncached(q));
        }
        for c1 in b'a'..=b'z' {
            key_buf[0] = c1;
            for c2 in b'a'..=b'z' {
                key_buf[1] = c2;
                let q = std::str::from_utf8(&key_buf[..2]).unwrap_or("");
                entries.push(self.query_uncached(q));
            }
        }

        let cache = ShortPrefixCache {
            enabled_sources: self.config.enabled_sources,
            tone_mode: self.config.tone_mode,
            max_candidates: self.config.max_candidates,
            source_weights: self.config.source_weights,
            entries: Arc::from(entries),
        };
        self.short_cache = Some(cache.clone());
        cache
    }

    fn record_match(
        &self,
        by_output: &mut HashMap<u32, Candidate>,
        source: SourceKind,
        km: &KeyMatch<'_>,
        hint_override: Option<&str>,
        suffix_len: u64,
        tie_penalty: u64,
    ) {
        let postings = self.dict.postings_for(km);
        let src_weight = self.config.source_weights[source as usize] as u64;
        let exact_bonus: u64 = if km.exact {
            if source == SourceKind::Cangjie {
                // Full Cangjie matches always take highest priority.
                2_000_000_000
            } else {
                1_000_000_000
            }
        } else {
            0
        };
        let display_hint = hint_override.unwrap_or(km.key);

        for post in postings {
            let Some((text, _single_char)) = self.dict.output_str(post.output_id) else {
                continue;
            };
            let score = exact_bonus
                .saturating_add(src_weight.saturating_mul(10_000))
                .saturating_add((post.weight as u64).saturating_mul(100))
                .saturating_sub(suffix_len.saturating_mul(500))
                .saturating_sub(tie_penalty);

            match by_output.get_mut(&post.output_id) {
                Some(existing) => {
                    existing.sources |= source.bit();
                    existing.exact |= km.exact;
                    if score > existing.score {
                        existing.score = score;
                        existing.matched_key = km.key.to_string();
                        existing.hint = display_hint.to_string();
                    }
                }
                None => {
                    by_output.insert(
                        post.output_id,
                        Candidate {
                            output_id: post.output_id,
                            text: text.to_string(),
                            sources: source.bit(),
                            matched_key: km.key.to_string(),
                            hint: display_hint.to_string(),
                            score,
                            exact: km.exact,
                        },
                    );
                }
            }
        }
    }

    /// Queries all enabled sources for `raw_query` (case-insensitive) and returns ranked candidates.
    /// Uses the precomputed 702-slot table in `O(1)` for 1-2 char ASCII queries when available.
    pub fn query(&self, raw_query: &str) -> Vec<Candidate> {
        let q = raw_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        if let Some(cache) = &self.short_cache {
            if cache.matches_config(&self.config) {
                if let Some(slot) = short_prefix_slot(&q) {
                    return cache.get(slot).to_vec();
                }
            }
        }
        self.query_uncached(&q)
    }

    /// Runs the full binary-search + `BlockMax` lookup without consulting `short_cache`.
    pub fn query_uncached(&self, q: &str) -> Vec<Candidate> {
        let q = q.trim().to_ascii_lowercase();
        if q.is_empty() {
            return Vec::new();
        }

        let per_source_limit = self.config.max_candidates.max(32);
        let mut by_output: HashMap<u32, Candidate> = HashMap::new();

        for source in SourceKind::ALL {
            if (self.config.enabled_sources & source.bit()) == 0 {
                continue;
            }
            let variants: Vec<String> = match source {
                SourceKind::English => vec![q.clone()],
                SourceKind::Cangjie => {
                    if q.len() <= 5 && q.bytes().all(|b| b.is_ascii_lowercase()) {
                        if q.len() >= 2 && !q.starts_with("zx") && q.as_bytes().contains(&b'z') {
                            for km in self.dict.query_cangjie_wildcard(&q, per_source_limit) {
                                self.record_match(
                                    &mut by_output,
                                    SourceKind::Cangjie,
                                    &km,
                                    None,
                                    0,
                                    0,
                                );
                            }
                            Vec::new()
                        } else {
                            vec![q.clone()]
                        }
                    } else {
                        Vec::new()
                    }
                }
                SourceKind::Cantonese => {
                    if self.config.tone_mode == ToneInputMode::Disabled {
                        vec![q.clone()]
                    } else {
                        expand_qwerty_tones(&q)
                    }
                }
            };

            for (var_idx, variant) in variants.iter().enumerate() {
                let matches = self.dict.query_source_top_k(source, variant, per_source_limit);
                let is_literal_cantonese = source == SourceKind::Cantonese && var_idx == 0;

                for km in matches {
                    let suffix_len = km.key.len().saturating_sub(variant.len()) as u64;
                    let variant_penalty: u64 =
                        if source == SourceKind::Cantonese && !is_literal_cantonese && km.exact {
                            // Prefer literal exact matches (and high-frequency exact English/Cantonese)
                            // over accidental indirect qwerty expansions like "me" -> "m3" (嗯).
                            200_000
                        } else {
                            0
                        };
                    self.record_match(&mut by_output, source, &km, None, suffix_len, variant_penalty);
                }
            }

            // Porter-stemmed English fallback against `!`-prefixed stems when query > 6 chars
            // (e.g. "briefcases" -> "!briefcas").
            if source == SourceKind::English
                && q.len() > 6
                && q.bytes().all(|b| b.is_ascii_lowercase())
            {
                let stem = porter_stem(&q);
                if !stem.is_empty() {
                    let bang_stem = format!("!{stem}");
                    if let Some(km) = self.dict.query_source_exact(SourceKind::English, &bang_stem) {
                        self.record_match(&mut by_output, source, &km, Some(&stem), 0, 50);
                    }
                }
            }
        }

        let mut list: Vec<Candidate> = by_output.into_values().collect();
        list.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| a.text.len().cmp(&b.text.len()))
                .then_with(|| a.output_id.cmp(&b.output_id))
        });
        list.truncate(self.config.max_candidates);
        list
    }

    /// Returns true if `raw_query` (or its qwerty expansion if enabled) matches any Cantonese entry.
    pub fn has_cantonese_match(&self, raw_query: &str) -> bool {
        if (self.config.enabled_sources & SourceKind::Cantonese.bit()) == 0 {
            return false;
        }
        let q = raw_query.trim().to_ascii_lowercase();
        if q.is_empty() {
            return false;
        }
        if self.dict.has_prefix_match(SourceKind::Cantonese, &q) {
            return true;
        }
        if self.config.tone_mode != ToneInputMode::Disabled {
            for v in expand_qwerty_tones(&q) {
                if self.dict.has_prefix_match(SourceKind::Cantonese, &v) {
                    return true;
                }
            }
        }
        false
    }

    /// Returns `Some(text)` if Cangjie is enabled and `raw_query` has an exact Cangjie
    /// match with a single unambiguous output (`cand_count == 1`).
    pub fn unique_cangjie_exact(&self, raw_query: &str) -> Option<String> {
        if (self.config.enabled_sources & SourceKind::Cangjie.bit()) == 0 {
            return None;
        }
        let q = raw_query.trim().to_ascii_lowercase();
        if q.is_empty() || q.len() > 5 || !q.bytes().all(|b| b.is_ascii_lowercase()) {
            return None;
        }
        let km = self.dict.query_source_exact(SourceKind::Cangjie, &q)?;
        if km.cand_count != 1 {
            return None;
        }
        let postings = self.dict.postings_for(&km);
        let post = postings.first()?;
        let (text, _) = self.dict.output_str(post.output_id)?;
        Some(text.to_string())
    }
}
