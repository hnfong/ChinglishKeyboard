//! Native Rust CLI query tool calling `chinglish_core` directly.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::time::Instant;

use chinglish_core::{Dictionary, Engine, EngineConfig, SourceKind, ToneInputMode, SOURCE_ALL};

fn print_usage() {
    eprintln!(
        "Usage: chinglish-query [--dict <ckdict>] [--limit <n>] [--mode <0|1|2>] [--sources <mask>] <query>"
    );
}

fn format_sources(mask: u8) -> String {
    let mut parts = Vec::new();
    for s in SourceKind::ALL {
        if mask & s.bit() != 0 {
            parts.push(s.tag());
        }
    }
    if parts.is_empty() {
        "-".to_string()
    } else {
        parts.join("+")
    }
}

fn main() {
    let mut dict_path = PathBuf::from("data/compiled/chinglish.ckdict");
    let mut limit: usize = 15;
    let mut mode: u8 = 2;
    let mut sources: u8 = SOURCE_ALL;
    let mut query: Option<String> = None;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dict" => {
                if let Some(v) = args.next() {
                    dict_path = PathBuf::from(v);
                }
            }
            "--limit" => {
                if let Some(v) = args.next() {
                    limit = v.parse().unwrap_or_else(|_| {
                        eprintln!("Invalid --limit: {v}");
                        process::exit(2);
                    });
                }
            }
            "--mode" => {
                if let Some(v) = args.next() {
                    mode = v.parse().unwrap_or_else(|_| {
                        eprintln!("Invalid --mode: {v}");
                        process::exit(2);
                    });
                }
            }
            "--sources" => {
                if let Some(v) = args.next() {
                    sources = v.parse().unwrap_or_else(|_| {
                        eprintln!("Invalid --sources: {v}");
                        process::exit(2);
                    });
                }
            }
            "-h" | "--help" => {
                print_usage();
                return;
            }
            other if query.is_none() => {
                query = Some(other.to_string());
            }
            other => {
                eprintln!("Unexpected argument: {other}");
                print_usage();
                process::exit(2);
            }
        }
    }

    let Some(q) = query else {
        print_usage();
        process::exit(2);
    };

    let Some(tone_mode) = ToneInputMode::from_u8(mode) else {
        eprintln!("Invalid --mode {mode} (expected 0, 1, or 2)");
        process::exit(2);
    };

    let bytes = fs::read(&dict_path).unwrap_or_else(|e| {
        eprintln!("Failed to read {}: {e}", dict_path.display());
        process::exit(1);
    });
    let dict = Dictionary::from_bytes(&bytes).unwrap_or_else(|e| {
        eprintln!("Invalid dictionary {}: {e}", dict_path.display());
        process::exit(1);
    });

    let cfg = EngineConfig {
        enabled_sources: sources & SOURCE_ALL,
        tone_mode,
        max_candidates: limit.max(1),
        ..EngineConfig::default()
    };
    let engine = Engine::new(&dict, cfg);

    let t0 = Instant::now();
    let results = engine.query(&q);
    let elapsed = t0.elapsed();

    println!(
        "Query {:?} (mode={}, sources={}) -> {} results in {:.2?}:",
        q, mode, sources, results.len(), elapsed
    );
    println!(
        "{:<3} {:<10} {:<8} {:<16} {:<14} {:<6} {}",
        "#", "Text", "Source", "MatchedKey", "Hint", "Exact", "Score"
    );
    for (i, c) in results.iter().take(limit).enumerate() {
        println!(
            "{:<3} {:<10} {:<8} {:<16} {:<14} {:<6} {}",
            i + 1,
            c.text,
            format_sources(c.sources),
            c.matched_key,
            c.hint,
            c.exact,
            c.score
        );
    }
}
