//! Compiles English, Cangjie, and Cantonese TSV maps into a binary `.ckdict` v1 file.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use chinglish_core::{Dictionary, BLOCK_SIZE, HEADER_SIZE, MAGIC, VERSION};

#[derive(Debug, Clone, Default)]
pub struct BuildStats {
    pub unique_outputs: usize,
    pub total_postings: usize,
    pub english_keys: usize,
    pub cangjie_keys: usize,
    pub cantonese_keys: usize,
    pub byte_size: usize,
}

#[derive(Debug)]
pub struct RawRow {
    pub key: String,
    pub output: String,
    pub weight: u32,
}

pub fn read_tsv(path: &Path) -> Result<Vec<RawRow>, String> {
    let file = File::open(path).map_err(|e| format!("failed to open {}: {e}", path.display()))?;
    let reader = BufReader::new(file);
    let mut rows = Vec::new();
    for (line_no, line_res) in reader.lines().enumerate() {
        let line = line_res.map_err(|e| format!("read error in {}: {e}", path.display()))?;
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.trim().is_empty() || trimmed.trim_start().starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split('\t');
        let Some(raw_key) = parts.next() else {
            continue;
        };
        let Some(raw_out) = parts.next() else {
            return Err(format!(
                "{}:{}: expected at least 2 tab-separated columns",
                path.display(),
                line_no + 1
            ));
        };
        let weight: u32 = match parts.next() {
            Some(w) if !w.is_empty() => w.parse().map_err(|e| {
                format!(
                    "{}:{}: invalid weight {w:?}: {e}",
                    path.display(),
                    line_no + 1
                )
            })?,
            _ => 100,
        };
        let key = raw_key.trim().to_ascii_lowercase();
        // Preserve full-width ideographic space (\u3000) while trimming ASCII spaces.
        let output = raw_out.trim_matches(' ').to_string();
        if key.is_empty() || output.is_empty() {
            continue;
        }
        rows.push(RawRow {
            key,
            output,
            weight,
        });
    }
    Ok(rows)
}

pub fn compile_to_bytes(
    english: &[RawRow],
    cangjie: &[RawRow],
    cantonese: &[RawRow],
) -> Result<(Vec<u8>, BuildStats), String> {
    let mut strings_blob: Vec<u8> = Vec::new();
    let mut string_intern: HashMap<String, (u32, u16)> = HashMap::new();

    let mut intern_str = |s: &str| -> Result<(u32, u16), String> {
        if let Some(&pair) = string_intern.get(s) {
            return Ok(pair);
        }
        let off = u32::try_from(strings_blob.len())
            .map_err(|_| "strings blob exceeds 4GB limit".to_string())?;
        let len = u16::try_from(s.len())
            .map_err(|_| format!("string exceeds u16 length: {:?}", &s[..32.min(s.len())]))?;
        strings_blob.extend_from_slice(s.as_bytes());
        string_intern.insert(s.to_string(), (off, len));
        Ok((off, len))
    };

    let mut output_map: HashMap<String, u32> = HashMap::new();
    let mut outputs: Vec<(u32, u16, u16)> = Vec::new();

    for rows in [english, cangjie, cantonese] {
        for r in rows {
            if !output_map.contains_key(&r.output) {
                let id = u32::try_from(outputs.len())
                    .map_err(|_| "output count exceeds u32".to_string())?;
                let (off, len) = intern_str(&r.output)?;
                let is_single = if r.output.chars().count() == 1 {
                    1u16
                } else {
                    0u16
                };
                outputs.push((off, len, is_single));
                output_map.insert(r.output.clone(), id);
            }
        }
    }

    struct KeyRecord {
        key_off: u32,
        key_len: u16,
        cand_count: u16,
        cand_start: u32,
        max_weight: u32,
    }

    let mut postings: Vec<(u32, u32)> = Vec::new();
    let mut source_entries: [Vec<KeyRecord>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let mut source_blocks: [Vec<(u32, u32)>; 3] = [Vec::new(), Vec::new(), Vec::new()];

    for (src_idx, rows) in [english, cangjie, cantonese].iter().enumerate() {
        let mut by_key: HashMap<&str, HashMap<u32, u32>> = HashMap::new();
        for r in *rows {
            let oid = output_map[&r.output];
            let slot = by_key
                .entry(r.key.as_str())
                .or_default()
                .entry(oid)
                .or_insert(0);
            if r.weight > *slot {
                *slot = r.weight;
            }
        }

        let mut sorted_keys: Vec<&str> = by_key.keys().copied().collect();
        sorted_keys.sort_unstable();

        for key in sorted_keys {
            let mut pairs: Vec<(u32, u32)> = by_key[key].iter().map(|(&id, &w)| (id, w)).collect();
            pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            // Keep up to u16::MAX postings per key
            if pairs.len() > u16::MAX as usize {
                pairs.truncate(u16::MAX as usize);
            }

            let cand_start = u32::try_from(postings.len())
                .map_err(|_| "postings table exceeds u32".to_string())?;
            let cand_count = pairs.len() as u16;
            let max_weight = pairs[0].1;
            postings.extend(pairs);

            let (key_off, key_len) = intern_str(key)?;
            source_entries[src_idx].push(KeyRecord {
                key_off,
                key_len,
                cand_count,
                cand_start,
                max_weight,
            });
        }

        let entries = &source_entries[src_idx];
        for (b_idx, chunk) in entries.chunks(BLOCK_SIZE).enumerate() {
            let mut best_w = 0u32;
            let mut best_i = (b_idx * BLOCK_SIZE) as u32;
            for (offset, e) in chunk.iter().enumerate() {
                if e.max_weight >= best_w {
                    if e.max_weight > best_w {
                        best_w = e.max_weight;
                        best_i = (b_idx * BLOCK_SIZE + offset) as u32;
                    }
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

    // Validate compiled binary via zero-copy reader before returning.
    let dict = Dictionary::from_bytes(&buf).map_err(|e| format!("self-check failed: {e}"))?;
    let stats = BuildStats {
        unique_outputs: dict.output_count(),
        total_postings: dict.posting_count(),
        english_keys: source_entries[0].len(),
        cangjie_keys: source_entries[1].len(),
        cantonese_keys: source_entries[2].len(),
        byte_size: buf.len(),
    };

    Ok((buf, stats))
}
