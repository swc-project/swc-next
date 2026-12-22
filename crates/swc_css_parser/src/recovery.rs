//! Bounded delimiter lookahead for ambiguous item heads and rule preludes.

use smallvec::SmallVec;

use crate::{TokenKind as K, parser::MAX_DEPTH};

fn closer(open: K) -> K {
    match open {
        K::LBracket => K::RBracket,
        K::LBrace | K::InterpolationStart => K::RBrace,
        _ => K::RParen,
    }
}

// Stop at a mismatch. Leave diagnostics and all events to the ordinary parser.
pub(super) fn closes_group(open: K, depth: usize, mut next: impl FnMut() -> K) -> bool {
    if depth == MAX_DEPTH {
        return false;
    }
    let mut parents = SmallVec::<[K; 8]>::new();
    let mut close = closer(open);
    loop {
        let token = next();
        match token {
            K::Function | K::LParen | K::LBracket | K::LBrace | K::InterpolationStart => {
                if depth + parents.len() + 1 == MAX_DEPTH {
                    return false;
                }
                parents.push(close);
                close = closer(token);
            }
            K::RParen | K::RBracket | K::RBrace => {
                if close != token {
                    return false;
                }
                let Some(parent) = parents.pop() else {
                    return true;
                };
                close = parent;
            }
            K::Eof => return false,
            _ => {}
        }
    }
}
