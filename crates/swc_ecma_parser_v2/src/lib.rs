//! Next-generation high-speed ECMAScript / TypeScript / JSX parser
//! writing directly into the flat SWC Next AST.

#![deny(clippy::all)]
#![allow(clippy::too_many_arguments)]

pub mod config;
pub mod lexer;
pub mod number;
pub mod parser;
pub mod token;
mod unicode;

pub use config::{CommentMode, NoTokenParserConfig, ParserConfig, TokenParserConfig};
pub use parser::{FragmentContext, Options, ParseReturn, Parser};
pub use swc_next_ecma_ast::{Diagnostic, Label, Lang, Severity};
pub use token::{Token, TokenFlags, TokenKind};
