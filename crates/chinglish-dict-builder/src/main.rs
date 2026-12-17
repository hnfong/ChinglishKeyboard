//! CLI to compile English, Cangjie, and Cantonese TSV maps into `.ckdict`.

mod compiler;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

fn print_usage() {
    eprintln!(
        "Usage: chinglish-dict-builder --english <tsv> --cangjie <tsv> --cantonese <tsv> --output <ckdict> [--stats]"
    );
}

fn main() {
    let mut english_path: Option<PathBuf> = None;
    let mut cangjie_path: Option<PathBuf> = None;
    let mut cantonese_path: Option<PathBuf> = None;
    let mut output_path: Option<PathBuf> = None;
    let mut show_stats = false;

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--english" => english_path = args.next().map(PathBuf::from),
            "--cangjie" => cangjie_path = args.next().map(PathBuf::from),
            "--cantonese" => cantonese_path = args.next().map(PathBuf::from),
            "--output" => output_path = args.next().map(PathBuf::from),
            "--stats" => show_stats = true,
            "-h" | "--help" => {
                print_usage();
                return;
            }
            other => {
                eprintln!("Unknown argument: {other}");
                print_usage();
                process::exit(2);
            }
        }
    }

    let (Some(en), Some(cj), Some(jp), Some(out)) =
        (english_path, cangjie_path, cantonese_path, output_path)
    else {
        print_usage();
        process::exit(2);
    };

    let en_rows = compiler::read_tsv(&en).unwrap_or_else(|e| {
        eprintln!("Error: {e}");
        process::exit(1);
    });
    let cj_rows = compiler::read_tsv(&cj).unwrap_or_else(|e| {
        eprintln!("Error: {e}");
        process::exit(1);
    });
    let jp_rows = compiler::read_tsv(&jp).unwrap_or_else(|e| {
        eprintln!("Error: {e}");
        process::exit(1);
    });

    let (bytes, stats) = compiler::compile_to_bytes(&en_rows, &cj_rows, &jp_rows).unwrap_or_else(|e| {
        eprintln!("Compile error: {e}");
        process::exit(1);
    });

    if let Some(parent) = Path::new(&out).parent() {
        if !parent.as_os_str().is_empty() {
            if let Err(e) = fs::create_dir_all(parent) {
                eprintln!("Failed to create output directory {}: {e}", parent.display());
                process::exit(1);
            }
        }
    }

    if let Err(e) = fs::write(&out, &bytes) {
        eprintln!("Failed to write {}: {e}", out.display());
        process::exit(1);
    }

    if show_stats {
        println!(
            "Built {} ({:.2} MB): {} outputs, {} postings | keys: EN={}, CJ={}, YUE={}",
            out.display(),
            stats.byte_size as f64 / (1024.0 * 1024.0),
            stats.unique_outputs,
            stats.total_postings,
            stats.english_keys,
            stats.cangjie_keys,
            stats.cantonese_keys
        );
    }
}

#[cfg(test)]
mod tests {
    use super::compiler;
    use chinglish_core::{Dictionary, Engine, EngineConfig};
    use std::path::PathBuf;
    use std::time::Instant;

    fn project_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    #[test]
    fn test_compile_and_query_sample_tsv() {
        let sample_dir = project_root().join("data").join("sample");
        let en = compiler::read_tsv(&sample_dir.join("english.tsv")).unwrap();
        let cj = compiler::read_tsv(&sample_dir.join("cangjie.tsv")).unwrap();
        let jp = compiler::read_tsv(&sample_dir.join("cantonese.tsv")).unwrap();

        let (bytes, stats) = compiler::compile_to_bytes(&en, &cj, &jp).unwrap();
        assert!(stats.unique_outputs >= 5);

        let dict = Dictionary::from_bytes(&bytes).unwrap();
        let engine = Engine::new(&dict, EngineConfig::default());

        assert_eq!(engine.query("bicycle")[0].text, "單車");
        assert_eq!(engine.query("bicycles")[0].text, "單車");
        assert_eq!(engine.query("briefcases")[0].text, "公事包");
        assert_eq!(engine.query("bicy")[0].text, "單車");
        assert_eq!(engine.query("AB")[0].text, "明");
        assert_eq!(engine.query("nei5")[0].text, "你");
        assert_eq!(engine.query("neit")[0].text, "你");
        assert!(engine.query("daan1ce1").iter().any(|c| c.text == "單車"));
        assert!(engine.query("daanqceq").iter().any(|c| c.text == "單車"));
        assert!(engine.query("daance").iter().any(|c| c.text == "單車"));
        assert!(engine.query("dc").iter().any(|c| c.text == "單車"));
        assert!(engine.query("nh").iter().any(|c| c.text == "你好"));
        assert_eq!(engine.query("zxab")[0].text, "，");
        assert_eq!(engine.query("zxad")[0].text, "。");
    }

    #[test]
    fn test_real_compiled_dictionary_if_present() {
        let ckdict = project_root()
            .join("data")
            .join("compiled")
            .join("chinglish.ckdict");
        if !ckdict.exists() {
            println!("Skipping real dictionary test ({} not built yet)", ckdict.display());
            return;
        }
        let bytes = std::fs::read(&ckdict).unwrap();
        let dict = Dictionary::from_bytes(&bytes).unwrap();
        let engine = Engine::new(&dict, EngineConfig::default());

        let cases = [
            ("bicycle", "單車"),
            ("bicycles", "單車"),
            ("bicy", "單車"),
            ("briefcases", "公事包"),
            ("ab", "明"),
            ("AB", "明"),
            ("nei5", "你"),
            ("neit", "你"),
            ("daan1ce1", "單車"),
            ("daanqceq", "單車"),
            ("daance", "單車"),
            ("zxab", "，"),
            ("ZXAB", "，"),
            ("zxad", "。"),
            ("zxcd", "「"),
            ("zxce", "」"),
            ("zxaa", "\u{3000}"),
        ];
        for (q, expected) in cases {
            let t0 = Instant::now();
            let res = engine.query(q);
            let elapsed = t0.elapsed();
            println!(
                "real query({q:?}) top3={:?} ({:?})",
                res.iter().take(3).map(|c| &c.text).collect::<Vec<_>>(),
                elapsed
            );
            assert_eq!(
                res.first().map(|c| c.text.as_str()),
                Some(expected),
                "expected top candidate for {q:?} to be {expected}, got {:?}",
                res.iter().take(5).map(|c| (&c.text, &c.matched_key, c.score)).collect::<Vec<_>>()
            );
            let max_ms = if cfg!(debug_assertions) { 15 } else { 2 };
            assert!(elapsed.as_millis() < max_ms, "query {q:?} took {elapsed:?}");
        }

        // 'dc': Cangjie exact '朳' is #1, followed by dc initial matches sorted by existingwordcount.csv
        let t0 = Instant::now();
        let dc_res = engine.query("dc");
        let dc_elapsed = t0.elapsed();
        println!(
            "real query(\"dc\") top8={:?} ({:?})",
            dc_res.iter().take(8).map(|c| &c.text).collect::<Vec<_>>(),
            dc_elapsed
        );
        assert_eq!(dc_res[0].text, "朳");
        let dc_texts: Vec<&str> = dc_res.iter().map(|c| c.text.as_str()).collect();
        let idx_dak = dc_texts.iter().position(|&t| t == "得出").expect("得出 in dc");
        let idx_dong = dc_texts.iter().position(|&t| t == "當初").expect("當初 in dc");
        let idx_daan = dc_texts.iter().position(|&t| t == "單車").expect("單車 in dc");
        assert!(idx_dak < idx_dong && idx_dong < idx_daan);
        let max_ms = if cfg!(debug_assertions) { 15 } else { 2 };
        assert!(dc_elapsed.as_millis() < max_ms, "query dc took {dc_elapsed:?}");

        let sceneries = engine.query("sceneries");
        assert!(
            sceneries.iter().any(|c| c.text == "風景" || c.text == "美景"),
            "expected 風景/美景 in sceneries: {:?}",
            sceneries.iter().take(5).map(|c| &c.text).collect::<Vec<_>>()
        );

        let me_res = engine.query("me");
        let me_texts: Vec<&str> = me_res.iter().map(|c| c.text.as_str()).collect();
        println!("real query(\"me\") top8={:?}", &me_texts[..8.min(me_texts.len())]);
        assert_eq!(me_texts[0], "汞");
        assert_eq!(me_texts[1], "我");
        assert_eq!(me_texts[2], "咩");
        let idx_ngo = me_texts.iter().position(|&t| t == "我").unwrap();
        let idx_gojan = me_texts.iter().position(|&t| t == "個人").unwrap();
        let idx_bunjan = me_texts.iter().position(|&t| t == "本人").unwrap();
        assert!(idx_ngo < idx_gojan && idx_gojan < idx_bunjan);

        for q in ["a", "nei"] {
            let t0 = Instant::now();
            let res = engine.query(q);
            let elapsed = t0.elapsed();
            println!(
                "real short query({q:?}) -> {} results in {:?}",
                res.len(),
                elapsed
            );
            assert!(!res.is_empty());
            assert!(elapsed.as_millis() < max_ms, "short query {q:?} took {elapsed:?}");
        }

        let mut cached_engine = Engine::new(&dict, EngineConfig::default());
        let t_build = Instant::now();
        cached_engine.precompute_short_cache();
        let build_elapsed = t_build.elapsed();
        println!("precompute_short_cache(702 slots) took {:?}", build_elapsed);
        for q in ["a", "me", "dc"] {
            let t0 = Instant::now();
            let res = cached_engine.query(q);
            let elapsed = t0.elapsed();
            println!("cached query({q:?}) -> {} results in {:?}", res.len(), elapsed);
            assert_eq!(res, engine.query(q));
        }

        // Cangjie Z wildcard queries & timings on real dictionary
        let ozf = engine.query("ozf");
        assert_eq!(ozf.first().map(|c| c.text.as_str()), Some("你"));
        assert_eq!(ozf.first().map(|c| c.hint.as_str()), Some("onf"));
        let zzzf = engine.query("zzzf");
        assert!(zzzf.iter().any(|c| c.text == "係" && c.hint == "ohvf"));
        assert_eq!(engine.query("zoo").first().map(|c| c.text.as_str()), Some("動物園"));

        for q in ["ozf", "zzzf", "zzzzx"] {
            let t0 = Instant::now();
            let res = engine.query(q);
            let elapsed = t0.elapsed();
            println!(
                "wildcard query({q:?}) -> {} results top3={:?} ({:?})",
                res.len(),
                res.iter().take(3).map(|c| (&c.text, &c.hint)).collect::<Vec<_>>(),
                elapsed
            );
            assert!(!res.is_empty(), "expected wildcard matches for {q:?}");
            assert!(elapsed.as_millis() < max_ms, "wildcard query {q:?} took {elapsed:?}");
        }
    }
}
