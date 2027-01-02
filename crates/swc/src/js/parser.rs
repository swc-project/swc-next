use swc_next_ecma_ast::{Lang, SourceType};
use swc_next_ecma_parser::{CommentMode, Options};

use super::CommentsOption;

#[cfg(feature = "bridge")]
use swc_next_bridge::bridge;

#[cfg(all(feature = "bridge", not(target_family = "wasm")))]
use swc_next_bridge::napi;

#[cfg_attr(
    feature = "bridge",
    bridge(string_enum = "lowercase", js_name = "SourceType")
)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsSourceType {
    Module,
    Script,
    CommonJs,
    Unambiguous,
}

impl From<JsSourceType> for SourceType {
    fn from(value: JsSourceType) -> Self {
        match value {
            JsSourceType::Module => Self::Module,
            JsSourceType::Script => Self::Script,
            JsSourceType::CommonJs => Self::CommonJs,
            JsSourceType::Unambiguous => Self::Unambiguous,
        }
    }
}

impl From<SourceType> for JsSourceType {
    fn from(value: SourceType) -> Self {
        match value {
            SourceType::Module => Self::Module,
            SourceType::Script => Self::Script,
            SourceType::CommonJs => Self::CommonJs,
            SourceType::Unambiguous => Self::Unambiguous,
        }
    }
}

#[cfg_attr(
    feature = "bridge",
    bridge(string_enum = "lowercase", js_name = "Lang")
)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum JsLang {
    Js,
    Ts,
    Jsx,
    Tsx,
    Dts,
    Mts,
    Cts,
}

impl From<JsLang> for Lang {
    fn from(value: JsLang) -> Self {
        match value {
            JsLang::Js => Self::Js,
            JsLang::Ts => Self::Ts,
            JsLang::Jsx => Self::Jsx,
            JsLang::Tsx => Self::Tsx,
            JsLang::Dts => Self::Dts,
            JsLang::Mts => Self::Mts,
            JsLang::Cts => Self::Cts,
        }
    }
}

impl From<Lang> for JsLang {
    fn from(value: Lang) -> Self {
        match value {
            Lang::Js => Self::Js,
            Lang::Ts => Self::Ts,
            Lang::Jsx => Self::Jsx,
            Lang::Tsx => Self::Tsx,
            Lang::Dts => Self::Dts,
            Lang::Mts => Self::Mts,
            Lang::Cts => Self::Cts,
        }
    }
}

impl From<CommentsOption> for CommentMode {
    fn from(value: CommentsOption) -> Self {
        match value {
            CommentsOption::All => Self::All,
            CommentsOption::None => Self::None,
        }
    }
}

/// JavaScript and TypeScript parser options.
#[cfg_attr(feature = "bridge", bridge(object, js_name = "ParserConfig"))]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "serde",
    serde(default, rename_all = "camelCase", deny_unknown_fields)
)]
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct JsParserConfig {
    /// Determines how the source is parsed and evaluated.
    ///
    /// @default "module"
    pub source_type: Option<JsSourceType>,
    /// Determines which syntax features are enabled.
    ///
    /// @default "js"
    pub lang: Option<JsLang>,
    /// Preserve parenthesized expressions and TypeScript types as explicit
    /// parenthesized nodes.
    ///
    /// @default true
    pub preserve_parens: Option<bool>,
    /// Comment policy. Overrides the shared `comments` option when used in `transformSync` or `minifySync`.
    ///
    /// @default "all"
    pub comments: Option<CommentsOption>,
    /// Run semantic early-error checks on the parsed AST, including after syntax
    /// error recovery, and append their diagnostics. This performs an additional
    /// AST pass.
    ///
    /// @default false
    pub semantic_errors: Option<bool>,
}

/// Options accepted by the standalone parser API.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct JsParseApiOptions {
    pub parser: JsParserConfig,
    pub semantic: bool,
}

impl From<JsParserConfig> for Options {
    fn from(options: JsParserConfig) -> Self {
        let defaults = Self::default();
        Self {
            source_type: options
                .source_type
                .map(Into::into)
                .unwrap_or(defaults.source_type),
            lang: options.lang.map(Into::into).unwrap_or(defaults.lang),
            preserve_parens: options.preserve_parens.unwrap_or(defaults.preserve_parens),
            comments: options
                .comments
                .map(Into::into)
                .unwrap_or(defaults.comments),
            bind_annotations: defaults.bind_annotations,
            decode_jsx_html_entities: defaults.decode_jsx_html_entities,
        }
    }
}

#[cfg(feature = "bridge")]
pub mod bridge {
    //! Binary parser bridge for JavaScript ASTs and diagnostics.
    //!
    //! For internal SWC Next use only. These APIs, AST/diagnostic buffers, and
    //! packed option words do not follow semantic versioning and may change in
    //! any release. Use matching `@swc-next/protocol/ast/decode` and native/Wasm bindings.

    use std::cell::RefCell;

    use swc_next_allocator::Allocator;
    #[cfg(not(target_family = "wasm"))]
    use swc_next_bridge::napi;
    use swc_next_bridge::{BridgeDecodeOptional, bridge};
    use swc_next_ecma_ast::ffi::ast as ast_ffi;
    use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
    use swc_next_ecma_semantic::{
        AnalyzeOptions, SyntaxChecks, analyze, check_syntax, ffi as semantic_ffi,
    };

    use super::{JsLang, JsParseApiOptions, JsParserConfig as ParserConfig, JsSourceType};
    use crate::js::CommentsOption;

    const MAX_RETAINED_ALLOCATOR_BYTES: usize = 16 * 1024 * 1024;

    thread_local! {
        static PARSER_ALLOCATOR: RefCell<Option<Allocator>> = const { RefCell::new(None) };
    }

    struct PooledAllocator(Option<Allocator>);

    impl PooledAllocator {
        fn acquire() -> Self {
            let alloc = PARSER_ALLOCATOR
                .with(|slot| slot.borrow_mut().take())
                .unwrap_or_default();
            Self(Some(alloc))
        }
    }

    impl std::ops::Deref for PooledAllocator {
        type Target = Allocator;

        fn deref(&self) -> &Self::Target {
            self.0.as_ref().unwrap()
        }
    }

    impl Drop for PooledAllocator {
        fn drop(&mut self) {
            if let Some(mut alloc) = self.0.take()
                && alloc.allocated_bytes() <= MAX_RETAINED_ALLOCATOR_BYTES
            {
                alloc.reset();
                PARSER_ALLOCATOR.with(|slot| {
                    let mut guard = slot.borrow_mut();
                    if guard.is_none() {
                        *guard = Some(alloc);
                    }
                });
            }
        }
    }

    /// # Safety
    ///
    /// The caller must ensure that `source` contains valid UTF-8.
    /// `source_utf16_len` must match the UTF-16 code unit length of `source`.
    pub unsafe fn parse_to_buffer(
        source: &[u8],
        source_utf16_len: u32,
        options: Option<JsParseApiOptions>,
    ) -> Vec<u8> {
        let Ok(buffer) = unsafe {
            parse_with_raw_buffer(source, source_utf16_len, options, |size, fill| {
                let mut vec = Vec::with_capacity(size);
                if size != 0 {
                    fill(vec.as_mut_ptr());
                }
                vec.set_len(size);
                Ok::<_, std::convert::Infallible>(vec)
            })
        };
        buffer
    }

    /// Parse directly into a Node-owned buffer using the packed JavaScript options.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `source` contains valid UTF-8.
    /// `source_utf16_len` must match the UTF-16 code unit length of `source`.
    #[cfg(not(target_family = "wasm"))]
    pub unsafe fn parse_to_node_buffer(
        env: &napi::Env,
        source: &[u8],
        source_utf16_len: u32,
        options: u32,
    ) -> napi::Result<swc_next_bridge::RawBuffer> {
        let options = <Option<JsParseApiOptions> as swc_next_bridge::BridgeDecode>::decode(options)
            .ok_or_else(|| {
                napi::Error::new(
                    napi::Status::InvalidArg,
                    "invalid bridge value for `options`",
                )
            })?;
        unsafe {
            parse_with_raw_buffer(source, source_utf16_len, options, |size, fill| {
                swc_next_bridge::create_buffer_uninit(env, size, fill)
            })
        }
    }

    /// Parse and serialize into uninitialized storage of `buffer_size` bytes
    /// allocated after its exact size is known.
    ///
    /// # Safety
    ///
    /// The caller must ensure that `source` contains valid UTF-8,
    /// `source_utf16_len` matches the UTF-16 code unit length of `source`, and
    /// `allocate` passes a pointer valid for `size` writable bytes to `fill`.
    unsafe fn parse_with_raw_buffer<T, E>(
        source: &[u8],
        source_utf16_len: u32,
        options: Option<JsParseApiOptions>,
        allocate: impl FnOnce(usize, &mut dyn FnMut(*mut u8)) -> Result<T, E>,
    ) -> Result<T, E> {
        let source = unsafe { std::str::from_utf8_unchecked(source) };
        let allocator = PooledAllocator::acquire();
        let options = options.unwrap_or_default();
        let mut parser_options = Options::from(options.parser);
        parser_options.decode_jsx_html_entities = true;
        let result = Parser::init(&allocator, source, parser_options, NoTokenParserConfig).parse();

        let mut diagnostics = result.diagnostics;
        let check_syntax_flags = if options.parser.semantic_errors.unwrap_or(false) {
            SyntaxChecks::all()
        } else {
            SyntaxChecks::empty()
        };

        let analyzed = if options.semantic {
            let analyzed = analyze(
                &result.ast,
                AnalyzeOptions {
                    check_syntax: check_syntax_flags,
                },
            );
            diagnostics.extend(analyzed.diagnostics);
            Some(analyzed.semantic)
        } else {
            if !check_syntax_flags.is_empty() {
                diagnostics.extend(check_syntax(&result.ast, check_syntax_flags));
            }
            None
        };

        let ast_size = ast_ffi::buffer_size(&result.ast, &diagnostics);
        let (total, ast_offset, sem_layout) = if let Some(analyzed) = &analyzed {
            let sem_size = semantic_ffi::buffer_size(analyzed.semantic());
            let sem_offset = (8 + ast_size + 3) & !3;
            let ast_len = u32::try_from(ast_size).expect("AST buffer size exceeds u32");
            let sem_offset_u32 =
                u32::try_from(sem_offset).expect("semantic buffer offset exceeds u32");
            (
                sem_offset + sem_size,
                8,
                Some((ast_len, sem_offset_u32, sem_offset, sem_size)),
            )
        } else {
            (ast_size, 0, None)
        };

        allocate(total, &mut |dst| unsafe {
            if let Some((ast_len, sem_offset_u32, _, _)) = sem_layout {
                std::ptr::copy_nonoverlapping(ast_len.to_le_bytes().as_ptr(), dst, 4);
                std::ptr::copy_nonoverlapping(sem_offset_u32.to_le_bytes().as_ptr(), dst.add(4), 4);
            }
            let ast_written = ast_ffi::serialize_into_ptr(
                &result.ast,
                &diagnostics,
                dst.add(ast_offset),
                ast_size,
                source_utf16_len as usize,
            );
            debug_assert_eq!(ast_written, ast_size);
            if let (Some(analyzed), Some((_, _, sem_offset, sem_size))) = (&analyzed, sem_layout) {
                let pad = sem_offset - (8 + ast_size);
                if pad != 0 {
                    std::ptr::write_bytes(dst.add(8 + ast_size), 0, pad);
                }
                let sem_written = semantic_ffi::serialize_into_ptr(
                    analyzed.semantic(),
                    dst.add(sem_offset),
                    sem_size,
                );
                debug_assert_eq!(sem_written, sem_size);
            }
        })
    }

    // Internal option word paired with packages/protocol/parser.js. Update both
    // ends together; cross-version compatibility is not guaranteed.
    const OPTIONS_PRESENT: u32 = 1 << 0;

    const SOURCE_TYPE_SHIFT: u32 = 1;
    const SOURCE_TYPE_MASK: u32 = 0b111 << SOURCE_TYPE_SHIFT;

    const LANG_SHIFT: u32 = 4;
    const LANG_MASK: u32 = 0b111 << LANG_SHIFT;

    const PRESERVE_PARENS_SHIFT: u32 = 7;
    const PRESERVE_PARENS_MASK: u32 = 0b11 << PRESERVE_PARENS_SHIFT;

    const COMMENTS_SHIFT: u32 = 9;
    const COMMENTS_MASK: u32 = 0b11 << COMMENTS_SHIFT;

    const SEMANTIC_ERRORS_SHIFT: u32 = 11;
    const SEMANTIC_ERRORS_MASK: u32 = 0b11 << SEMANTIC_ERRORS_SHIFT;

    const SEMANTIC_SHIFT: u32 = 13;
    const SEMANTIC_MASK: u32 = 0b11 << SEMANTIC_SHIFT;

    const KNOWN_MASK: u32 = OPTIONS_PRESENT
        | SOURCE_TYPE_MASK
        | LANG_MASK
        | PRESERVE_PARENS_MASK
        | COMMENTS_MASK
        | SEMANTIC_ERRORS_MASK;

    #[bridge]
    impl BridgeDecodeOptional for ParserConfig {
        type Wire = u32;

        fn decode_optional(value: Self::Wire) -> Option<Option<Self>> {
            if value == 0 {
                return Some(None);
            }
            if value & OPTIONS_PRESENT == 0 || value & !KNOWN_MASK != 0 {
                return None;
            }

            let source_type = match field(value, SOURCE_TYPE_MASK, SOURCE_TYPE_SHIFT) {
                0 => None,
                1 => Some(JsSourceType::Module),
                2 => Some(JsSourceType::Script),
                3 => Some(JsSourceType::CommonJs),
                4 => Some(JsSourceType::Unambiguous),
                _ => return None,
            };
            let lang = match field(value, LANG_MASK, LANG_SHIFT) {
                0 => None,
                1 => Some(JsLang::Js),
                2 => Some(JsLang::Ts),
                3 => Some(JsLang::Jsx),
                4 => Some(JsLang::Tsx),
                5 => Some(JsLang::Dts),
                6 => Some(JsLang::Mts),
                7 => Some(JsLang::Cts),
                _ => return None,
            };
            let preserve_parens = match field(value, PRESERVE_PARENS_MASK, PRESERVE_PARENS_SHIFT) {
                0 => None,
                1 => Some(false),
                2 => Some(true),
                _ => return None,
            };
            let comments = match field(value, COMMENTS_MASK, COMMENTS_SHIFT) {
                0 => None,
                1 => Some(CommentsOption::All),
                2 => Some(CommentsOption::None),
                _ => return None,
            };

            let semantic_errors = match field(value, SEMANTIC_ERRORS_MASK, SEMANTIC_ERRORS_SHIFT) {
                0 => None,
                1 => Some(false),
                2 => Some(true),
                _ => return None,
            };

            Some(Some(ParserConfig {
                source_type,
                lang,
                preserve_parens,
                comments,
                semantic_errors,
            }))
        }
    }

    #[bridge]
    impl BridgeDecodeOptional for JsParseApiOptions {
        type Wire = u32;

        fn decode_optional(value: Self::Wire) -> Option<Option<Self>> {
            if value == 0 {
                return Some(None);
            }
            if value & OPTIONS_PRESENT == 0 {
                return None;
            }
            let semantic = match field(value, SEMANTIC_MASK, SEMANTIC_SHIFT) {
                0 | 1 => false,
                2 => true,
                _ => return None,
            };
            let parser = <Option<ParserConfig> as swc_next_bridge::BridgeDecode>::decode(
                value & !SEMANTIC_MASK,
            )??;
            Some(Some(Self { parser, semantic }))
        }
    }

    fn field(value: u32, mask: u32, shift: u32) -> u32 {
        (value & mask) >> shift
    }
}
