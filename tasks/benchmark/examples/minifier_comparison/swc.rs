use std::time::Instant;

use swc_core::{
    common::{
        FileName, GLOBALS, Globals, Mark, SourceMap,
        comments::SingleThreadedComments,
        errors::{HANDLER, Handler},
        sync::Lrc,
    },
    ecma::{
        ast::{EsVersion, Program},
        codegen::{
            Config, Emitter,
            text_writer::{JsWriter, omit_trailing_semi},
        },
        minifier::{
            optimize,
            option::{ExtraOptions, MangleOptions, MinifyOptions, terser::TerserCompressorOptions},
        },
        parser::{EsSyntax, Parser, StringInput, Syntax, lexer::Lexer},
        transforms::base::{fixer::fixer, resolver},
    },
};

use crate::Outcome;

/// Minifies like `swc.minify` with the default options: terser's default
/// compress options and default mangling, without `toplevel`.
pub fn minify(source: &str) -> Outcome {
    GLOBALS.set(&Globals::new(), || {
        let cm = Lrc::new(SourceMap::default());
        let comments = SingleThreadedComments::default();
        let handler = Handler::with_emitter_writer(Box::new(std::io::sink()), None);
        HANDLER.set(&handler, || {
            let file = cm.new_source_file(FileName::Anon.into(), source.to_owned());
            let lexer = Lexer::new(
                Syntax::Es(EsSyntax::default()),
                EsVersion::latest(),
                StringInput::from(&*file),
                Some(&comments),
            );
            let mut parser = Parser::new_from(lexer);
            let program = match parser.parse_script() {
                Ok(script) if parser.take_errors().is_empty() => Program::Script(script),
                _ => {
                    return Outcome {
                        time: 0.0,
                        result: Err("input: parse error".to_owned()),
                    };
                }
            };

            let compress: TerserCompressorOptions =
                serde_json::from_str(r#"{"ecma":2020}"#).unwrap();
            let options = MinifyOptions {
                compress: Some(compress.into_config(cm.clone())),
                mangle: Some(MangleOptions::default()),
                ..MinifyOptions::default()
            };

            let start = Instant::now();
            let unresolved_mark = Mark::new();
            let top_level_mark = Mark::new();
            let mut program = program.apply(resolver(unresolved_mark, top_level_mark, false));
            program = optimize(
                program,
                cm.clone(),
                Some(&comments),
                None,
                &options,
                &ExtraOptions {
                    unresolved_mark,
                    top_level_mark,
                    mangle_name_cache: None,
                },
            );
            program.mutate(fixer(Some(&comments)));
            let time = start.elapsed().as_secs_f64();

            let mut buf = Vec::new();
            {
                let mut emitter = Emitter {
                    cfg: Config::default()
                        .with_minify(true)
                        .with_target(EsVersion::latest()),
                    cm: cm.clone(),
                    comments: None,
                    wr: omit_trailing_semi(JsWriter::new(cm.clone(), "\n", &mut buf, None)),
                };
                emitter.emit_program(&program).unwrap();
            }
            Outcome {
                time,
                result: Ok(String::from_utf8(buf).unwrap()),
            }
        })
    })
}
