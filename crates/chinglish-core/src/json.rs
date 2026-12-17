//! Minimal zero-dependency JSON serializer for `KeyAction`, `CompositionState`, and `Candidate`.

use std::fmt::Write;

use crate::types::{Candidate, CompositionState, KeyAction};

fn push_escaped_str(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn encode_candidate(out: &mut String, c: &Candidate) {
    let _ = write!(out, "{{\"output_id\":{},\"text\":", c.output_id);
    push_escaped_str(out, &c.text);
    let _ = write!(out, ",\"sources\":{},\"matched_key\":", c.sources);
    push_escaped_str(out, &c.matched_key);
    out.push_str(",\"hint\":");
    push_escaped_str(out, &c.hint);
    let _ = write!(out, ",\"score\":{},\"exact\":{}}}", c.score, c.exact);
}

pub fn encode_candidates_array(candidates: &[Candidate]) -> String {
    let mut out = String::with_capacity(candidates.len() * 80 + 2);
    out.push('[');
    for (i, c) in candidates.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        encode_candidate(&mut out, c);
    }
    out.push(']');
    out
}

pub fn encode_state(out: &mut String, state: &CompositionState) {
    out.push_str("{\"raw_input\":");
    push_escaped_str(out, &state.raw_input);
    let _ = write!(
        out,
        ",\"page\":{},\"total_pages\":{},\"highlighted\":{},\"enabled\":{},\"tone_mode\":{},\"enabled_sources\":{},\"full_width_punct\":{},\"candidates\":[",
        state.page,
        state.total_pages,
        state.highlighted,
        state.enabled,
        state.tone_mode as u8,
        state.enabled_sources,
        state.full_width_punct
    );
    for (i, c) in state.candidates.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        encode_candidate(out, c);
    }
    out.push_str("]}");
}

pub fn encode_key_action(action: &KeyAction) -> String {
    let mut out = String::with_capacity(256);
    match action {
        KeyAction::PassThrough => out.push_str("{\"type\":\"pass_through\"}"),
        KeyAction::Commit(text) => {
            out.push_str("{\"type\":\"commit\",\"text\":");
            push_escaped_str(&mut out, text);
            out.push('}');
        }
        KeyAction::UpdateComposition(state) => {
            out.push_str("{\"type\":\"update\",\"state\":");
            encode_state(&mut out, state);
            out.push('}');
        }
        KeyAction::CommitAndUpdate { text, state } => {
            out.push_str("{\"type\":\"commit_and_update\",\"text\":");
            push_escaped_str(&mut out, text);
            out.push_str(",\"state\":");
            encode_state(&mut out, state);
            out.push('}');
        }
    }
    out
}
