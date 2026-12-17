//! UI-agnostic IME session state machine shared across Web, macOS, and iOS.

use crate::engine::Engine;
use crate::types::{
    Candidate, CompositionState, KeyAction, KeyEvent, ToneInputMode,
};

/// Stateful IME session managing composition buffer, pagination, selection, and tone modes.
pub struct ImeSession<'a> {
    engine: Engine<'a>,
    buffer: String,
    all_candidates: Vec<Candidate>,
    page: usize,
    highlighted: usize,
    selection_touched: bool,
    space_triggered: bool,
    enabled: bool,
    double_quote_open: bool,
    single_quote_open: bool,
}

impl<'a> ImeSession<'a> {
    pub fn new(engine: Engine<'a>) -> Self {
        Self {
            engine,
            buffer: String::new(),
            all_candidates: Vec::new(),
            page: 0,
            highlighted: 0,
            selection_touched: false,
            space_triggered: false,
            enabled: true,
            double_quote_open: false,
            single_quote_open: false,
        }
    }

    pub fn engine(&self) -> &Engine<'a> {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut Engine<'a> {
        &mut self.engine
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        if !enabled {
            self.reset();
        }
    }

    pub fn toggle_enabled(&mut self) -> bool {
        let next = !self.enabled;
        self.set_enabled(next);
        next
    }

    pub fn set_tone_mode(&mut self, mode: ToneInputMode) {
        if self.engine.config().tone_mode == mode {
            return;
        }
        self.engine.config_mut().tone_mode = mode;
        if self.engine.has_short_cache() {
            self.engine.precompute_short_cache();
        }
        if !self.buffer.is_empty() {
            self.refresh_candidates();
        }
    }

    pub fn set_sources(&mut self, mask: u8) {
        if self.engine.config().enabled_sources == mask {
            return;
        }
        self.engine.config_mut().enabled_sources = mask;
        if self.engine.has_short_cache() {
            self.engine.precompute_short_cache();
        }
        if !self.buffer.is_empty() {
            self.refresh_candidates();
        }
    }

    pub fn set_full_width_punct(&mut self, enabled: bool) {
        self.engine.config_mut().full_width_punct = enabled;
    }

    pub fn reset(&mut self) {
        self.buffer.clear();
        self.all_candidates.clear();
        self.page = 0;
        self.highlighted = 0;
        self.selection_touched = false;
        self.space_triggered = false;
    }

    pub fn state(&self) -> CompositionState {
        let page_size = self.engine.config().page_size.max(1);
        let total = self.all_candidates.len();
        let total_pages = if total == 0 {
            0
        } else {
            total.div_ceil(page_size)
        };
        let start = self.page * page_size;
        let end = (start + page_size).min(total);
        let page_candidates = if start < end {
            self.all_candidates[start..end].to_vec()
        } else {
            Vec::new()
        };

        CompositionState {
            raw_input: self.buffer.clone(),
            page: self.page,
            total_pages,
            highlighted: self.highlighted,
            candidates: page_candidates,
            enabled: self.enabled,
            tone_mode: self.engine.config().tone_mode,
            enabled_sources: self.engine.config().enabled_sources,
            full_width_punct: self.engine.config().full_width_punct,
        }
    }

    fn refresh_candidates(&mut self) {
        self.all_candidates = self.engine.query(&self.buffer);
        self.page = 0;
        self.highlighted = 0;
        self.selection_touched = false;
        self.space_triggered = false;
    }

    fn highlighted_or_raw(&self) -> String {
        self.current_page_slice()
            .get(self.highlighted)
            .map(|c| c.text.clone())
            .unwrap_or_else(|| self.buffer.clone())
    }

    fn current_page_slice(&self) -> &[Candidate] {
        let page_size = self.engine.config().page_size.max(1);
        let start = self.page * page_size;
        let end = (start + page_size).min(self.all_candidates.len());
        if start < end {
            &self.all_candidates[start..end]
        } else {
            &[]
        }
    }

    /// Selects the candidate at 0-based index on the current page and commits it.
    pub fn select_candidate(&mut self, page_idx: usize) -> KeyAction {
        let text = self
            .current_page_slice()
            .get(page_idx)
            .map(|c| c.text.clone());
        match text {
            Some(commit) => {
                self.reset();
                KeyAction::Commit(commit)
            }
            None => KeyAction::UpdateComposition(self.state()),
        }
    }

    /// Handles a single key event and returns the resulting [`KeyAction`].
    pub fn handle_key(&mut self, event: KeyEvent) -> KeyAction {
        if !self.enabled {
            return KeyAction::PassThrough;
        }
        if event.ctrl || event.alt || event.meta {
            return KeyAction::PassThrough;
        }

        let key = event.key.as_str();

        // Single ASCII letters (case-insensitive -> lowercased)
        if key.len() == 1 {
            let b = key.as_bytes()[0];
            if b.is_ascii_alphabetic() {
                if self.space_triggered {
                    let committed = self.highlighted_or_raw();
                    self.reset();
                    self.buffer.push(b.to_ascii_lowercase() as char);
                    self.refresh_candidates();
                    return KeyAction::CommitAndUpdate {
                        text: committed,
                        state: self.state(),
                    };
                }
                self.buffer.push(b.to_ascii_lowercase() as char);
                self.refresh_candidates();
                return KeyAction::UpdateComposition(self.state());
            }

            // Digits 1-9 when composing
            if (b'1'..=b'9').contains(&b) {
                if self.buffer.is_empty() {
                    return KeyAction::PassThrough;
                }
                let digit_idx = (b - b'1') as usize;
                if self.space_triggered || event.shift {
                    return self.select_candidate(digit_idx);
                }

                let tone_mode = self.engine.config().tone_mode;
                if (b'1'..=b'6').contains(&b) && tone_mode != ToneInputMode::QwertyStrictDigitSelect
                {
                    let mut candidate_buf = self.buffer.clone();
                    candidate_buf.push(b as char);
                    if self.engine.has_cantonese_match(&candidate_buf) {
                        self.buffer = candidate_buf;
                        self.refresh_candidates();
                        return KeyAction::UpdateComposition(self.state());
                    }
                }
                return self.select_candidate(digit_idx);
            }

            // Hyphen allowed mid-buffer for hyphenated English words if already composing
            if b == b'-' && !self.buffer.is_empty() {
                // '-' navigates previous page when candidates exist and '-' doesn't match
                return self.prev_page();
            }
            if b == b'=' && !self.buffer.is_empty() {
                return self.next_page();
            }

            if Self::is_mapped_punct(b) {
                if self.engine.config().full_width_punct {
                    let punct = self.map_punctuation(b).unwrap_or("");
                    if self.buffer.is_empty() {
                        return KeyAction::Commit(punct.to_string());
                    }
                    let head = self
                        .current_page_slice()
                        .get(self.highlighted)
                        .map(|c| c.text.clone())
                        .unwrap_or_else(|| self.buffer.clone());
                    self.reset();
                    return KeyAction::Commit(format!("{head}{punct}"));
                } else if self.buffer.is_empty() {
                    return KeyAction::PassThrough;
                } else {
                    let head = self
                        .current_page_slice()
                        .get(self.highlighted)
                        .map(|c| c.text.clone())
                        .unwrap_or_else(|| self.buffer.clone());
                    self.reset();
                    return KeyAction::Commit(format!("{head}{}", b as char));
                }
            }
        }

        if self.buffer.is_empty() {
            return KeyAction::PassThrough;
        }

        match key {
            " " | "Space" | "Spacebar" => {
                if let Some(text) = self.engine.unique_cangjie_exact(&self.buffer) {
                    self.reset();
                    KeyAction::Commit(text)
                } else if self.space_triggered {
                    // User pressed Space again without picking another candidate: commit highlighted (#1 by default).
                    let text = self.highlighted_or_raw();
                    self.reset();
                    KeyAction::Commit(text)
                } else {
                    // Ambiguous Cangjie (2+ exact matches) or non-Cangjie input:
                    // open the candidate popup on first Space; further input commits #1 (or highlighted).
                    self.space_triggered = true;
                    KeyAction::UpdateComposition(self.state())
                }
            }
            "Enter" => {
                if self.selection_touched || self.space_triggered {
                    let text = self.highlighted_or_raw();
                    self.reset();
                    return KeyAction::Commit(text);
                }
                let raw = self.buffer.clone();
                self.reset();
                KeyAction::Commit(raw)
            }
            "Escape" | "Esc" => {
                self.reset();
                KeyAction::UpdateComposition(self.state())
            }
            "Backspace" => {
                self.buffer.pop();
                if self.buffer.is_empty() {
                    self.reset();
                } else {
                    self.refresh_candidates();
                }
                KeyAction::UpdateComposition(self.state())
            }
            "ArrowDown" => self.move_highlight(1),
            "ArrowUp" => self.move_highlight(-1),
            "Tab" => {
                if event.shift {
                    self.move_highlight(-1)
                } else {
                    self.move_highlight(1)
                }
            }
            "ArrowRight" | "PageDown" => self.next_page(),
            "ArrowLeft" | "PageUp" => self.prev_page(),
            _ => KeyAction::PassThrough,
        }
    }

    fn move_highlight(&mut self, delta: isize) -> KeyAction {
        let page_size = self.engine.config().page_size.max(1);
        let total = self.all_candidates.len();
        if total == 0 {
            return KeyAction::UpdateComposition(self.state());
        }
        let total_pages = total.div_ceil(page_size);
        let abs_idx = self.page * page_size + self.highlighted;
        let next_abs = if delta > 0 {
            if abs_idx + 1 < total {
                abs_idx + 1
            } else {
                0
            }
        } else if abs_idx > 0 {
            abs_idx - 1
        } else {
            total - 1
        };
        self.page = (next_abs / page_size).min(total_pages.saturating_sub(1));
        self.highlighted = next_abs % page_size;
        self.selection_touched = true;
        KeyAction::UpdateComposition(self.state())
    }

    fn next_page(&mut self) -> KeyAction {
        let page_size = self.engine.config().page_size.max(1);
        let total_pages = self.all_candidates.len().div_ceil(page_size);
        if total_pages > 1 {
            self.page = (self.page + 1) % total_pages;
            self.highlighted = 0;
            self.selection_touched = true;
        }
        KeyAction::UpdateComposition(self.state())
    }

    fn prev_page(&mut self) -> KeyAction {
        let page_size = self.engine.config().page_size.max(1);
        let total_pages = self.all_candidates.len().div_ceil(page_size);
        if total_pages > 1 {
            self.page = if self.page == 0 {
                total_pages - 1
            } else {
                self.page - 1
            };
            self.highlighted = 0;
            self.selection_touched = true;
        }
        KeyAction::UpdateComposition(self.state())
    }

    #[inline]
    fn is_mapped_punct(b: u8) -> bool {
        matches!(
            b,
            b',' | b'.'
                | b'?'
                | b'!'
                | b';'
                | b':'
                | b'('
                | b')'
                | b'['
                | b']'
                | b'{'
                | b'}'
                | b'\\'
                | b'<'
                | b'>'
                | b'~'
                | b'"'
                | b'\''
        )
    }

    fn map_punctuation(&mut self, b: u8) -> Option<&'static str> {
        match b {
            b',' => Some("，"),
            b'.' => Some("。"),
            b'?' => Some("？"),
            b'!' => Some("！"),
            b';' => Some("；"),
            b':' => Some("："),
            b'(' => Some("（"),
            b')' => Some("）"),
            b'[' => Some("【"),
            b']' => Some("】"),
            b'{' => Some("『"),
            b'}' => Some("』"),
            b'\\' => Some("、"),
            b'<' => Some("《"),
            b'>' => Some("》"),
            b'~' => Some("～"),
            b'"' => {
                self.double_quote_open = !self.double_quote_open;
                Some(if self.double_quote_open { "“" } else { "”" })
            }
            b'\'' => {
                self.single_quote_open = !self.single_quote_open;
                Some(if self.single_quote_open { "‘" } else { "’" })
            }
            _ => None,
        }
    }
}
