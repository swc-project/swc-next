//! Head-to-head A/B benchmark and AST parity checker: v1 vs v2 ECMA parser.

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

use std::{
    env, fs,
    hint::black_box,
    path::{Path, PathBuf},
    time::Instant,
};

use swc_next_allocator::Allocator;
use swc_next_ecma_ast::Lang;
use swc_next_ecma_parser::{
    NoTokenParserConfig as V1NoTokens, Options as V1Options, Parser as V1Parser,
};
use swc_next_ecma_parser_v2::{
    NoTokenParserConfig as V2NoTokens, Options as V2Options, Parser as V2Parser,
};

#[unsafe(no_mangle)]
#[inline(never)]
fn parse_v1(source: &str, lang: Lang) -> (usize, usize, usize) {
    let allocator = Allocator::new();
    let ret = V1Parser::init(
        &allocator,
        black_box(source),
        V1Options {
            lang,
            ..V1Options::default()
        },
        V1NoTokens,
    )
    .parse();
    black_box((
        ret.ast.node_count(),
        ret.ast.extra_data_count(),
        ret.diagnostics.len(),
    ))
}

#[unsafe(no_mangle)]
#[inline(never)]
fn parse_v2(source: &str, lang: Lang) -> (usize, usize, usize) {
    let allocator = Allocator::new();
    let ret = V2Parser::init(
        &allocator,
        black_box(source),
        V2Options {
            lang,
            ..V2Options::default()
        },
        V2NoTokens,
    )
    .parse();
    black_box((
        ret.ast.node_count(),
        ret.ast.extra_data_count(),
        ret.diagnostics.len(),
    ))
}

fn print_kind_diff(name: &str, src: &str, lang: Lang) {
    use std::collections::BTreeMap;
    let a1 = Allocator::new();
    let r1 = V1Parser::init(
        &a1,
        src,
        V1Options {
            lang,
            ..V1Options::default()
        },
        V1NoTokens,
    )
    .parse();
    let a2 = Allocator::new();
    let r2 = V2Parser::init(
        &a2,
        src,
        V2Options {
            lang,
            ..V2Options::default()
        },
        V2NoTokens,
    )
    .parse();
    let mut m1: BTreeMap<String, isize> = BTreeMap::new();
    let mut m2: BTreeMap<String, isize> = BTreeMap::new();
    r1.ast.with(|ast| {
        for k in ast.node_kinds() {
            *m1.entry(format!("{k:?}")).or_default() += 1;
        }
    });
    r2.ast.with(|ast| {
        for k in ast.node_kinds() {
            *m2.entry(format!("{k:?}")).or_default() += 1;
        }
    });
    let mut keys: Vec<String> = m1.keys().chain(m2.keys()).cloned().collect();
    keys.sort();
    keys.dedup();
    println!("  Kind diff for {name}:");
    for k in keys {
        let c1 = *m1.get(&k).unwrap_or(&0);
        let c2 = *m2.get(&k).unwrap_or(&0);
        if c1 != c2 {
            println!("    {k:<32} v1={c1:<8} v2={c2:<8} diff={:+}", c2 - c1);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mode = env::var("MODE").unwrap_or_else(|_| "both".to_string());
    let iters: usize = env::var("ITERS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);

    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let mut files = Vec::new();
    for p in args {
        if p.is_dir() {
            let include_all = env::var("ALL").is_ok();
            for e in fs::read_dir(&p)? {
                let path = e?.path();
                if path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|ext| {
                        if include_all {
                            matches!(ext, "js" | "jsx" | "ts" | "tsx")
                        } else {
                            ext == "js"
                        }
                    })
                {
                    files.push(path);
                }
            }
        } else {
            files.push(p);
        }
    }
    files.sort();

    let sources: Vec<(String, String, Lang)> = files
        .into_iter()
        .map(|p| {
            let s = fs::read_to_string(&p).unwrap();
            let lang = Lang::from_path(&p.to_string_lossy());
            let name = Path::new(&p)
                .file_name()
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (name, s, lang)
        })
        .collect();

    if mode == "floor" {
        use swc_next_ecma_ast::{Ast, AstUtf8, Span};
        use swc_next_ecma_parser_v2::{
            CommentMode,
            lexer::Lexer,
            token::{Token, TokenKind},
        };

        let total_bytes: usize = sources.iter().map(|(_, s, _)| s.len()).sum();

        // 1. Allocator + Ast reserve + drop floor
        let t0 = Instant::now();
        for _ in 0..iters {
            for (_, src, _) in &sources {
                let allocator = Allocator::new();
                let mut ast = unsafe { Ast::new(src, &allocator) };
                let len = src.len();
                let base = if len < 100_000 { len / 6 } else { len / 8 };
                ast.reserve(base + base / 2, base * 6 / 5);
                black_box(&ast);
            }
        }
        let d_alloc = t0.elapsed();

        // 2. Bare-metal AST writes (1.23M IdentifierReference nodes)
        let t1 = Instant::now();
        for _ in 0..iters {
            for (_, src, _) in &sources {
                let allocator = Allocator::new();
                let mut ast = unsafe { Ast::new(src, &allocator) };
                let n = src.len() / 9;
                ast.reserve(n, n);
                let name = unsafe { AstUtf8::from_source_range(src, 0, 1) };
                for i in 0..n {
                    let s = (i as u32) & 0xff;
                    black_box(ast.expr_identifier_reference(Span::new(s, s + 1), name));
                }
                black_box(ast.node_count());
            }
        }
        let d_ast = t1.elapsed();

        // 3. Pure v2 Lexer loop (advance_into only)
        let t2 = Instant::now();
        let mut total_toks = 0usize;
        for _ in 0..iters {
            let mut toks = 0usize;
            for (_, src, _) in &sources {
                let allocator = Allocator::new();
                let mut lex = Lexer::<V2NoTokens, false>::new(
                    &allocator,
                    src,
                    true,
                    CommentMode::Flat,
                    false,
                    V2NoTokens,
                );
                let mut cur = Token::eof(0);
                while lex.advance_into(&mut cur) != TokenKind::Eof {
                    toks += 1;
                }
                black_box(cur);
            }
            total_toks = toks;
        }
        let d_lex = t2.elapsed();

        let mb = total_bytes as f64 / (1024.0 * 1024.0);
        println!("Floor (mimalloc, {iters} iters, {mb:.2} MB, {total_toks} tokens):");
        println!(
            "  alloc+reserve+drop: {:.2} ms/iter ({:.1} MB/s)",
            d_alloc.as_secs_f64() * 1000.0 / iters as f64,
            mb * iters as f64 / d_alloc.as_secs_f64()
        );
        println!(
            "  bare AST writes:    {:.2} ms/iter ({:.1} MB/s)",
            d_ast.as_secs_f64() * 1000.0 / iters as f64,
            mb * iters as f64 / d_ast.as_secs_f64()
        );
        println!(
            "  pure v2 Lexer:      {:.2} ms/iter ({:.1} MB/s)",
            d_lex.as_secs_f64() * 1000.0 / iters as f64,
            mb * iters as f64 / d_lex.as_secs_f64()
        );
        return Ok(());
    }

    if mode == "both" || mode == "check" {
        println!(
            "{:<26} {:>9} | {:>10} {:>5} | {:>10} {:>5} | {:>7}",
            "File", "Bytes", "v1 nodes", "v1 err", "v2 nodes", "v2 err", "Diff"
        );
        println!("{}", "-".repeat(86));
        for (name, src, lang) in &sources {
            let (n1, _e1, d1) = parse_v1(src, *lang);
            let (n2, _e2, d2) = parse_v2(src, *lang);
            let diff = n2 as isize - n1 as isize;
            println!(
                "{:<26} {:>9} | {:>10} {:>5} | {:>10} {:>5} | {:>+7}",
                name,
                src.len(),
                n1,
                d1,
                n2,
                d2,
                diff
            );
            if diff != 0 && env::var("DIFF").is_ok() {
                print_kind_diff(name, src, *lang);
            }
            if d2 != 0 && env::var("SHOW_ERR").is_ok() {
                let alloc = Allocator::new();
                let ret = V2Parser::init(
                    &alloc,
                    src,
                    V2Options {
                        lang: *lang,
                        ..V2Options::default()
                    },
                    V2NoTokens,
                )
                .parse();
                for diag in ret.diagnostics.iter().take(6) {
                    let s = (diag.span.start as usize).saturating_sub(30).min(src.len());
                    let e = (diag.span.end as usize + 40).min(src.len());
                    let s = src.floor_char_boundary(s);
                    let e = src.ceil_char_boundary(e);
                    println!("  ERR {:?}: {} | {:?}", diag.span, diag.message, &src[s..e]);
                }
            }
        }
        println!();
    }

    let total_bytes: usize = sources.iter().map(|(_, s, _)| s.len()).sum();

    if mode == "v1" || mode == "both" {
        // Warmup
        for (_, src, lang) in &sources {
            parse_v1(src, *lang);
        }
        let t0 = Instant::now();
        for _ in 0..iters {
            for (_, src, lang) in &sources {
                parse_v1(src, *lang);
            }
        }
        let dt = t0.elapsed();
        let mb_s = (total_bytes as f64 * iters as f64) / (1024.0 * 1024.0) / dt.as_secs_f64();
        println!(
            "v1 total: {:.2} MB x {} = {:.2} ms ({:.2} ms/iter, {:.1} MB/s)",
            total_bytes as f64 / (1024.0 * 1024.0),
            iters,
            dt.as_secs_f64() * 1000.0,
            dt.as_secs_f64() * 1000.0 / iters as f64,
            mb_s
        );
    }

    if mode == "v2" || mode == "both" {
        // Warmup
        for (_, src, lang) in &sources {
            parse_v2(src, *lang);
        }
        let t0 = Instant::now();
        for _ in 0..iters {
            for (_, src, lang) in &sources {
                parse_v2(src, *lang);
            }
        }
        let dt = t0.elapsed();
        let mb_s = (total_bytes as f64 * iters as f64) / (1024.0 * 1024.0) / dt.as_secs_f64();
        println!(
            "v2 total: {:.2} MB x {} = {:.2} ms ({:.2} ms/iter, {:.1} MB/s)",
            total_bytes as f64 / (1024.0 * 1024.0),
            iters,
            dt.as_secs_f64() * 1000.0,
            dt.as_secs_f64() * 1000.0 / iters as f64,
            mb_s
        );
    }

    if mode == "both" {
        println!("\nPer-file breakdown ({iters} iters each):");
        println!(
            "{:<26} {:>9} {:>9} {:>9}",
            "File", "v1 (ms)", "v2 (ms)", "Speedup"
        );
        println!("{}", "-".repeat(58));
        for (name, src, lang) in &sources {
            let t1 = Instant::now();
            for _ in 0..iters {
                parse_v1(src, *lang);
            }
            let d1 = t1.elapsed().as_secs_f64() * 1000.0 / iters as f64;

            let t2 = Instant::now();
            for _ in 0..iters {
                parse_v2(src, *lang);
            }
            let d2 = t2.elapsed().as_secs_f64() * 1000.0 / iters as f64;
            println!("{:<26} {:>9.3} {:>9.3} {:>8.2}x", name, d1, d2, d1 / d2);
        }
    }

    Ok(())
}
