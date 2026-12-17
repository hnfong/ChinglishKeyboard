//! Zero-copy reader for the compiled `.ckdict` v1 binary dictionary format.

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;

use crate::types::SourceKind;

/// Magic bytes at the start of every `.ckdict` file.
pub const MAGIC: [u8; 4] = *b"CKDT";
/// Current `.ckdict` format version.
pub const VERSION: u16 = 1;
/// Size of the fixed header in bytes.
pub const HEADER_SIZE: usize = 80;
/// Number of `KeyEntry` records per `BlockMax` summary entry.
pub const BLOCK_SIZE: usize = 64;

const OUTPUT_ENTRY_SIZE: usize = 8;
const POSTING_ENTRY_SIZE: usize = 8;
const KEY_ENTRY_SIZE: usize = 16;
const BLOCK_MAX_SIZE: usize = 8;

#[derive(Copy, Clone, Eq, PartialEq)]
struct BlockNode {
    max_weight: u32,
    block_idx: usize,
}
impl Ord for BlockNode {
    fn cmp(&self, other: &Self) -> Ordering {
        self.max_weight
            .cmp(&other.max_weight)
            .then_with(|| other.block_idx.cmp(&self.block_idx))
    }
}
impl PartialOrd for BlockNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct EntryNode {
    weight: u32,
    idx: usize,
}
impl Ord for EntryNode {
    fn cmp(&self, other: &Self) -> Ordering {
        self.weight
            .cmp(&other.weight)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}
impl PartialOrd for EntryNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Errors returned when validating a `.ckdict` byte slice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DictError {
    TooShort,
    BadMagic,
    UnsupportedVersion(u16),
    OutOfBounds(&'static str),
    InvalidUtf8(&'static str),
    MisalignedTable(&'static str),
}

impl std::fmt::Display for DictError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DictError::TooShort => write!(f, "dictionary buffer smaller than header"),
            DictError::BadMagic => write!(f, "invalid dictionary magic bytes"),
            DictError::UnsupportedVersion(v) => write!(f, "unsupported dictionary version: {v}"),
            DictError::OutOfBounds(sec) => write!(f, "section out of bounds: {sec}"),
            DictError::InvalidUtf8(sec) => write!(f, "invalid UTF-8 in section: {sec}"),
            DictError::MisalignedTable(sec) => write!(f, "misaligned table in section: {sec}"),
        }
    }
}

impl std::error::Error for DictError {}

#[derive(Debug, Clone, Copy)]
struct SourceSection {
    entries_off: usize,
    entries_count: usize,
    blocks_off: usize,
}

/// Decoded posting linking a key to an output string with a ranking weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Posting {
    pub output_id: u32,
    pub weight: u32,
}

/// Decoded key match returned from a source prefix query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyMatch<'a> {
    pub key: &'a str,
    pub cand_start: u32,
    pub cand_count: u16,
    pub max_weight: u32,
    pub exact: bool,
}

/// Zero-copy dictionary view over an immutable `.ckdict` byte slice.
#[derive(Debug, Clone)]
pub struct Dictionary<'a> {
    data: &'a [u8],
    strings_off: usize,
    strings_len: usize,
    outputs_off: usize,
    outputs_count: usize,
    postings_off: usize,
    postings_count: usize,
    sources: [SourceSection; 3],
}

#[inline]
fn read_u16(data: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([data[off], data[off + 1]])
}

#[inline]
fn read_u32(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

fn check_span(data_len: usize, off: usize, len: usize, name: &'static str) -> Result<(), DictError> {
    match off.checked_add(len) {
        Some(end) if end <= data_len => Ok(()),
        _ => Err(DictError::OutOfBounds(name)),
    }
}

impl<'a> Dictionary<'a> {
    /// Parses and bounds-checks a `.ckdict` buffer without copying or heap allocation.
    pub fn from_bytes(data: &'a [u8]) -> Result<Self, DictError> {
        if data.len() < HEADER_SIZE {
            return Err(DictError::TooShort);
        }
        if data[0..4] != MAGIC {
            return Err(DictError::BadMagic);
        }
        let version = read_u16(data, 4);
        if version != VERSION {
            return Err(DictError::UnsupportedVersion(version));
        }

        let strings_off = read_u32(data, 8) as usize;
        let strings_len = read_u32(data, 12) as usize;
        check_span(data.len(), strings_off, strings_len, "strings")?;
        std::str::from_utf8(&data[strings_off..strings_off + strings_len])
            .map_err(|_| DictError::InvalidUtf8("strings"))?;

        let outputs_off = read_u32(data, 16) as usize;
        let outputs_count = read_u32(data, 20) as usize;
        let outputs_bytes = outputs_count
            .checked_mul(OUTPUT_ENTRY_SIZE)
            .ok_or(DictError::MisalignedTable("outputs"))?;
        check_span(data.len(), outputs_off, outputs_bytes, "outputs")?;

        let postings_off = read_u32(data, 24) as usize;
        let postings_count = read_u32(data, 28) as usize;
        let postings_bytes = postings_count
            .checked_mul(POSTING_ENTRY_SIZE)
            .ok_or(DictError::MisalignedTable("postings"))?;
        check_span(data.len(), postings_off, postings_bytes, "postings")?;

        let mut sources = [SourceSection {
            entries_off: 0,
            entries_count: 0,
            blocks_off: 0,
        }; 3];

        for (idx, sec) in sources.iter_mut().enumerate() {
            let base = 32 + idx * 16;
            let entries_off = read_u32(data, base) as usize;
            let entries_count = read_u32(data, base + 4) as usize;
            let blocks_off = read_u32(data, base + 8) as usize;
            let blocks_count = read_u32(data, base + 12) as usize;

            let entries_bytes = entries_count
                .checked_mul(KEY_ENTRY_SIZE)
                .ok_or(DictError::MisalignedTable("key_entries"))?;
            check_span(data.len(), entries_off, entries_bytes, "key_entries")?;

            let expected_blocks = if entries_count == 0 {
                0
            } else {
                entries_count.div_ceil(BLOCK_SIZE)
            };
            if blocks_count != expected_blocks {
                return Err(DictError::MisalignedTable("block_max_count"));
            }
            let blocks_bytes = blocks_count
                .checked_mul(BLOCK_MAX_SIZE)
                .ok_or(DictError::MisalignedTable("block_max"))?;
            check_span(data.len(), blocks_off, blocks_bytes, "block_max")?;

            *sec = SourceSection {
                entries_off,
                entries_count,
                blocks_off,
            };
        }

        let dict = Self {
            data,
            strings_off,
            strings_len,
            outputs_off,
            outputs_count,
            postings_off,
            postings_count,
            sources,
        };
        dict.validate_entries()?;
        Ok(dict)
    }

    fn validate_entries(&self) -> Result<(), DictError> {
        for i in 0..self.outputs_count {
            let off = self.outputs_off + i * OUTPUT_ENTRY_SIZE;
            let str_off = read_u32(self.data, off) as usize;
            let str_len = read_u16(self.data, off + 4) as usize;
            check_span(self.strings_len, str_off, str_len, "output_str")?;
            let abs = self.strings_off + str_off;
            if std::str::from_utf8(&self.data[abs..abs + str_len]).is_err() {
                return Err(DictError::InvalidUtf8("output_str"));
            }
        }
        for i in 0..self.postings_count {
            let off = self.postings_off + i * POSTING_ENTRY_SIZE;
            let output_id = read_u32(self.data, off) as usize;
            if output_id >= self.outputs_count {
                return Err(DictError::OutOfBounds("posting_output_id"));
            }
        }
        for sec in self.sources {
            for i in 0..sec.entries_count {
                let off = sec.entries_off + i * KEY_ENTRY_SIZE;
                let key_off = read_u32(self.data, off) as usize;
                let key_len = read_u16(self.data, off + 4) as usize;
                let cand_count = read_u16(self.data, off + 6) as usize;
                let cand_start = read_u32(self.data, off + 8) as usize;
                check_span(self.strings_len, key_off, key_len, "entry_key")?;
                let abs = self.strings_off + key_off;
                if std::str::from_utf8(&self.data[abs..abs + key_len]).is_err() {
                    return Err(DictError::InvalidUtf8("entry_key"));
                }
                check_span(self.postings_count, cand_start, cand_count, "entry_postings")?;
            }
        }
        Ok(())
    }

    /// Number of indexed keys in `source`.
    #[inline]
    pub fn key_count(&self, source: SourceKind) -> usize {
        self.sources[source as usize].entries_count
    }

    /// Number of unique output strings in the pool.
    #[inline]
    pub fn output_count(&self) -> usize {
        self.outputs_count
    }

    /// Number of postings across all sources.
    #[inline]
    pub fn posting_count(&self) -> usize {
        self.postings_count
    }

    /// Resolves an `output_id` to `(text, is_single_char)`.
    #[inline]
    pub fn output_str(&self, output_id: u32) -> Option<(&'a str, bool)> {
        let idx = output_id as usize;
        if idx >= self.outputs_count {
            return None;
        }
        let off = self.outputs_off + idx * OUTPUT_ENTRY_SIZE;
        let str_off = read_u32(self.data, off) as usize;
        let str_len = read_u16(self.data, off + 4) as usize;
        let flags = read_u16(self.data, off + 6);
        let abs = self.strings_off + str_off;
        // Safety: validated as UTF-8 during `from_bytes`.
        let s = std::str::from_utf8(&self.data[abs..abs + str_len]).ok()?;
        Some((s, (flags & 1) != 0))
    }

    #[inline]
    fn key_bytes(&self, sec: SourceSection, idx: usize) -> &'a [u8] {
        let off = sec.entries_off + idx * KEY_ENTRY_SIZE;
        let key_off = read_u32(self.data, off) as usize;
        let key_len = read_u16(self.data, off + 4) as usize;
        let abs = self.strings_off + key_off;
        &self.data[abs..abs + key_len]
    }

    #[inline]
    fn read_key_entry(&self, sec: SourceSection, idx: usize, exact: bool) -> KeyMatch<'a> {
        let off = sec.entries_off + idx * KEY_ENTRY_SIZE;
        let key_off = read_u32(self.data, off) as usize;
        let key_len = read_u16(self.data, off + 4) as usize;
        let cand_count = read_u16(self.data, off + 6);
        let cand_start = read_u32(self.data, off + 8);
        let max_weight = read_u32(self.data, off + 12);
        let abs = self.strings_off + key_off;
        let key = std::str::from_utf8(&self.data[abs..abs + key_len]).unwrap_or("");
        KeyMatch {
            key,
            cand_start,
            cand_count,
            max_weight,
            exact,
        }
    }

    #[inline]
    fn read_block_max(&self, sec: SourceSection, block_idx: usize) -> u32 {
        let off = sec.blocks_off + block_idx * BLOCK_MAX_SIZE;
        read_u32(self.data, off)
    }

    /// Reads the postings slice for a [`KeyMatch`].
    pub fn postings_for(&self, key_match: &KeyMatch<'_>) -> Vec<Posting> {
        let start = key_match.cand_start as usize;
        let count = key_match.cand_count as usize;
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let off = self.postings_off + (start + i) * POSTING_ENTRY_SIZE;
            out.push(Posting {
                output_id: read_u32(self.data, off),
                weight: read_u32(self.data, off + 4),
            });
        }
        out
    }

    /// Finds the half-open index range `[lo, hi)` of keys starting with `prefix` in `O(log n)`.
    pub fn prefix_range(&self, source: SourceKind, prefix: &[u8]) -> (usize, usize) {
        let sec = self.sources[source as usize];
        let n = sec.entries_count;
        if n == 0 || prefix.is_empty() {
            return (0, 0);
        }

        // First index where key >= prefix.
        let mut lo = 0usize;
        let mut hi = n;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if self.key_bytes(sec, mid) < prefix {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let start = lo;
        if start == n || !self.key_bytes(sec, start).starts_with(prefix) {
            return (start, start);
        }

        // First index in [start, n) where key does NOT start with prefix.
        let mut lo2 = start + 1;
        let mut hi2 = n;
        while lo2 < hi2 {
            let mid = lo2 + (hi2 - lo2) / 2;
            if self.key_bytes(sec, mid).starts_with(prefix) {
                lo2 = mid + 1;
            } else {
                hi2 = mid;
            }
        }
        (start, lo2)
    }

    /// Returns true if any key in `source` starts with `prefix` (`O(log n)`).
    #[inline]
    pub fn has_prefix_match(&self, source: SourceKind, prefix: &str) -> bool {
        let (lo, hi) = self.prefix_range(source, prefix.as_bytes());
        lo < hi
    }

    /// Returns true if `key` matches an entry in `source` exactly (`O(log n)`).
    #[inline]
    pub fn has_exact_match(&self, source: SourceKind, key: &str) -> bool {
        self.query_source_exact(source, key).is_some()
    }

    /// Looks up a single exact key in `source` in `O(log n)`.
    pub fn query_source_exact(&self, source: SourceKind, key: &str) -> Option<KeyMatch<'a>> {
        if key.is_empty() {
            return None;
        }
        let sec = self.sources[source as usize];
        let n = sec.entries_count;
        if n == 0 {
            return None;
        }
        let key_bytes = key.as_bytes();
        let mut lo = 0usize;
        let mut hi = n;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match self.key_bytes(sec, mid).cmp(key_bytes) {
                Ordering::Less => lo = mid + 1,
                Ordering::Greater => hi = mid,
                Ordering::Equal => return Some(self.read_key_entry(sec, mid, true)),
            }
        }
        None
    }

    /// Retrieves top `limit` matching keys for `prefix` in `source`.
    /// Exact matches are always prioritized, followed by highest `max_weight` prefix matches
    /// accelerated via the 64-entry `BlockMax` index on large prefix ranges.
    pub fn query_source_top_k(
        &self,
        source: SourceKind,
        prefix: &str,
        limit: usize,
    ) -> Vec<KeyMatch<'a>> {
        if limit == 0 || prefix.is_empty() {
            return Vec::new();
        }
        let sec = self.sources[source as usize];
        let prefix_bytes = prefix.as_bytes();
        let (lo, hi) = self.prefix_range(source, prefix_bytes);
        if lo >= hi {
            return Vec::new();
        }

        let mut exact_match: Option<KeyMatch<'a>> = None;
        let mut scan_lo = lo;
        if self.key_bytes(sec, lo) == prefix_bytes {
            exact_match = Some(self.read_key_entry(sec, lo, true));
            scan_lo = lo + 1;
        }

        let rem = hi - scan_lo;
        let target = limit.max(64);
        let mut selected: Vec<KeyMatch<'a>> = if rem == 0 {
            Vec::new()
        } else if rem <= 256 {
            let mut entries: Vec<KeyMatch<'a>> = (scan_lo..hi)
                .map(|idx| self.read_key_entry(sec, idx, false))
                .collect();
            entries.sort_by(|a, b| {
                b.max_weight
                    .cmp(&a.max_weight)
                    .then_with(|| a.key.len().cmp(&b.key.len()))
                    .then_with(|| a.key.cmp(b.key))
            });
            entries.truncate(target);
            entries
        } else {
            self.query_large_range_blocks(sec, scan_lo, hi, target)
        };

        let mut result = Vec::with_capacity(selected.len() + 1);
        if let Some(exact) = exact_match {
            result.push(exact);
        }
        result.append(&mut selected);
        result.truncate(limit.max(1));
        result
    }

    fn query_large_range_blocks(
        &self,
        sec: SourceSection,
        scan_lo: usize,
        hi: usize,
        target: usize,
    ) -> Vec<KeyMatch<'a>> {
        let first_block = scan_lo / BLOCK_SIZE;
        let last_block = (hi - 1) / BLOCK_SIZE;

        // Fast-path boundary blocks, or push all overlapping blocks to a max-heap.
        let mut block_heap = BinaryHeap::with_capacity(last_block - first_block + 1);
        for b in first_block..=last_block {
            block_heap.push(BlockNode {
                max_weight: self.read_block_max(sec, b),
                block_idx: b,
            });
        }

        let mut top_heap: BinaryHeap<Reverse<EntryNode>> = BinaryHeap::with_capacity(target + 1);
        let max_blocks_to_scan = 64usize;
        let mut blocks_scanned = 0usize;

        while let Some(block) = block_heap.pop() {
            if top_heap.len() >= target {
                if let Some(Reverse(min_top)) = top_heap.peek() {
                    if block.max_weight < min_top.weight {
                        break;
                    }
                    if blocks_scanned >= max_blocks_to_scan && block.max_weight <= min_top.weight {
                        break;
                    }
                }
            }
            blocks_scanned += 1;
            let b_start = (block.block_idx * BLOCK_SIZE).max(scan_lo);
            let b_end = ((block.block_idx + 1) * BLOCK_SIZE).min(hi);
            for idx in b_start..b_end {
                let off = sec.entries_off + idx * KEY_ENTRY_SIZE;
                let w = read_u32(self.data, off + 12);
                let node = EntryNode { weight: w, idx };
                if top_heap.len() < target {
                    top_heap.push(Reverse(node));
                } else if let Some(Reverse(min_top)) = top_heap.peek() {
                    if node > *min_top {
                        top_heap.pop();
                        top_heap.push(Reverse(node));
                    }
                }
            }
            if blocks_scanned >= max_blocks_to_scan && top_heap.len() >= target {
                break;
            }
        }

        let mut out: Vec<KeyMatch<'a>> = top_heap
            .into_iter()
            .map(|Reverse(node)| self.read_key_entry(sec, node.idx, false))
            .collect();
        out.sort_by(|a, b| {
            b.max_weight
                .cmp(&a.max_weight)
                .then_with(|| a.key.len().cmp(&b.key.len()))
                .then_with(|| a.key.cmp(b.key))
        });
        out
    }

    /// Queries Cangjie keys matching `pattern` where `b'z'` acts as a single-radical wildcard
    /// (excluding `zx..` symbol keys), accelerated via literal-prefix narrowing + `BlockMax` pruning.
    pub fn query_cangjie_wildcard(&self, pattern: &str, limit: usize) -> Vec<KeyMatch<'a>> {
        let pat = pattern.as_bytes();
        let pat_len = pat.len();
        if limit == 0 || pat_len < 2 || pat_len > 5 {
            return Vec::new();
        }
        let Some(first_z) = pat.iter().position(|&b| b == b'z') else {
            return Vec::new();
        };

        let sec = self.sources[SourceKind::Cangjie as usize];
        if sec.entries_count == 0 {
            return Vec::new();
        }

        let (lo, hi) = if first_z == 0 {
            (0, sec.entries_count)
        } else {
            self.prefix_range(SourceKind::Cangjie, &pat[..first_z])
        };
        if lo >= hi {
            return Vec::new();
        }

        let first_block = lo / BLOCK_SIZE;
        let last_block = (hi - 1) / BLOCK_SIZE;
        let mut block_heap = BinaryHeap::with_capacity(last_block - first_block + 1);
        for b in first_block..=last_block {
            block_heap.push(BlockNode {
                max_weight: self.read_block_max(sec, b),
                block_idx: b,
            });
        }

        let mut top_heap: BinaryHeap<Reverse<EntryNode>> = BinaryHeap::with_capacity(limit + 1);
        while let Some(block) = block_heap.pop() {
            if top_heap.len() >= limit {
                if let Some(Reverse(min_top)) = top_heap.peek() {
                    if block.max_weight <= min_top.weight {
                        break;
                    }
                }
            }
            let b_start = (block.block_idx * BLOCK_SIZE).max(lo);
            let b_end = ((block.block_idx + 1) * BLOCK_SIZE).min(hi);
            for idx in b_start..b_end {
                let off = sec.entries_off + idx * KEY_ENTRY_SIZE;
                let key_len = read_u16(self.data, off + 4) as usize;
                if key_len != pat_len {
                    continue;
                }
                let w = read_u32(self.data, off + 12);
                let node = EntryNode { weight: w, idx };
                if top_heap.len() >= limit {
                    if let Some(Reverse(min_top)) = top_heap.peek() {
                        if node <= *min_top {
                            continue;
                        }
                    }
                }

                let key_off = read_u32(self.data, off) as usize;
                let abs = self.strings_off + key_off;
                let kb = &self.data[abs..abs + key_len];
                if kb.starts_with(b"zx") {
                    continue;
                }
                if pat[first_z..]
                    .iter()
                    .zip(&kb[first_z..])
                    .any(|(&pb, &cb)| pb != b'z' && pb != cb)
                {
                    continue;
                }

                if top_heap.len() < limit {
                    top_heap.push(Reverse(node));
                } else {
                    top_heap.pop();
                    top_heap.push(Reverse(node));
                }
            }
        }

        let mut out: Vec<KeyMatch<'a>> = top_heap
            .into_iter()
            .map(|Reverse(node)| self.read_key_entry(sec, node.idx, false))
            .collect();
        out.sort_by(|a, b| {
            b.max_weight
                .cmp(&a.max_weight)
                .then_with(|| a.key.cmp(b.key))
        });
        out
    }
}
