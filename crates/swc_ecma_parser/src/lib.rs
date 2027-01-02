//! An ECMAScript parser that writes directly into the flat SWC Next AST.

#![deny(clippy::all)]
#![deny(unused)]
#![allow(clippy::too_many_arguments)]

mod config;
mod lexer;
mod module;
mod number;
mod parser;
mod token;
mod token_reader;
mod unicode_id;
mod util;

pub use config::{NoTokenParserConfig, ParserConfig, TokenParserConfig};
pub use module::ModuleStatus;
pub use parser::{CommentMode, FragmentContext, Options, ParseReturn, Parser};
pub use swc_next_ecma_ast::{Diagnostic, Label, Lang, Severity};
pub use token::{Token, TokenFlag, TokenTag};
pub use token_reader::TokenReader;
pub use util::decode_string_escapes;
