//! Compare reachable nodes and decoded strings independently of arena layout.
//! Codegen can change source positions and literal spellings; a no-op codec
//! round trip must preserve both.

use std::cell::Cell;

use swc_next_ecma_ast::*;

mod generated;

pub(crate) fn compare(left: &AstCtx<'_>, right: &AstCtx<'_>, exact: bool) -> Result<(), String> {
    // SAFETY: Each side's handles are only read from that side's own AST.
    let (left, right) = unsafe { (left.ast(), right.ast()) };
    let asts = AstPair {
        exact,
        left,
        right,
        first_span_mismatch: Cell::new(None),
    };
    if exact && left.lang() != right.lang() {
        return Err(format!("language: {:?} != {:?}", left.lang(), right.lang()));
    }
    if left.source_type() != right.source_type() {
        return Err(format!(
            "source type: {:?} != {:?}",
            left.source_type(),
            right.source_type()
        ));
    }
    left.root_program().compare(right.root_program(), &asts)?;
    if let Some((kind, expected, actual)) = asts.first_span_mismatch.get() {
        return Err(format!("{kind:?}.span: {expected:?} != {actual:?}"));
    }
    Ok(())
}

struct AstPair<'a, 'b> {
    exact: bool,
    left: &'a Ast<'a>,
    right: &'b Ast<'b>,
    /// Record the first span difference without short-circuiting structural or
    /// value checks so span mismatches never mask AST corruption later in a file.
    first_span_mismatch: Cell<Option<(NodeKind, Span, Span)>>,
}

impl AstPair<'_, '_> {
    fn span(&self, left: NodeId, right: NodeId) {
        if self.exact && self.first_span_mismatch.get().is_none() {
            let expected = self.left.span(left);
            let actual = self.right.span(right);
            if expected != actual {
                self.first_span_mismatch
                    .set(Some((self.left.node_kind(left), expected, actual)));
            }
        }
    }

    fn nodes(&self, left: NodeId, right: NodeId) -> Result<(), String> {
        let left = self.left.kind_data(left);
        let right = self.right.kind_data(right);
        generated::compare_nodes(left, right, self)
    }
}

trait Compare: Sized {
    fn compare(self, other: Self, asts: &AstPair<'_, '_>) -> Result<(), String>;
}

fn compare_bigint(left: AstUtf8, right: AstUtf8, asts: &AstPair<'_, '_>) -> Result<(), String> {
    if asts.exact {
        return left.compare(right, asts);
    }
    let left = asts.left.get_utf8(left);
    let right = asts.right.get_utf8(right);
    fn digits(text: &str) -> impl Iterator<Item = u8> + '_ {
        text.bytes().filter(|byte| *byte != b'_')
    }
    if digits(left).eq(digits(right)) {
        Ok(())
    } else {
        Err(format!("BigInt spelling: {left:?} != {right:?}"))
    }
}

fn compare_regexp_flags(
    left: AstUtf8,
    right: AstUtf8,
    asts: &AstPair<'_, '_>,
) -> Result<(), String> {
    let left = asts.left.get_utf8(left);
    let right = asts.right.get_utf8(right);
    if left == right {
        return Ok(());
    }
    let mut left_bytes = left.as_bytes().to_vec();
    let mut right_bytes = right.as_bytes().to_vec();
    left_bytes.sort_unstable();
    right_bytes.sort_unstable();
    if left_bytes == right_bytes {
        Ok(())
    } else {
        Err(format!("value: {left:?} != {right:?}"))
    }
}

macro_rules! compare_value {
    ($ty:ty) => {
        impl Compare for $ty {
            fn compare(self, other: Self, _: &AstPair<'_, '_>) -> Result<(), String> {
                if self == other {
                    Ok(())
                } else {
                    Err(format!("value: {self:?} != {other:?}"))
                }
            }
        }
    };
}
use compare_value;

impl Compare for AstUtf8 {
    fn compare(self, other: Self, asts: &AstPair<'_, '_>) -> Result<(), String> {
        let left = asts.left.get_utf8(self);
        let right = asts.right.get_utf8(other);
        if left == right {
            Ok(())
        } else {
            Err(format!("value: {left:?} != {right:?}"))
        }
    }
}

impl Compare for AstWtf8 {
    fn compare(self, other: Self, asts: &AstPair<'_, '_>) -> Result<(), String> {
        let left = asts.left.get_wtf8(self);
        let right = asts.right.get_wtf8(other);
        if left == right {
            Ok(())
        } else {
            Err(format!("value: {left:?} != {right:?}"))
        }
    }
}

impl Compare for f64 {
    fn compare(self, other: Self, _: &AstPair<'_, '_>) -> Result<(), String> {
        // Preserve negative zero and compare NaN payloads deterministically.
        if self.to_bits() == other.to_bits() {
            Ok(())
        } else {
            Err(format!("value: {self:?} != {other:?}"))
        }
    }
}

impl<T: Compare> Compare for Option<T> {
    fn compare(self, other: Self, asts: &AstPair<'_, '_>) -> Result<(), String> {
        match (self, other) {
            (Some(left), Some(right)) => left.compare(right, asts),
            (None, None) => Ok(()),
            _ => Err("presence changed".into()),
        }
    }
}

macro_rules! compare_sub_range {
    ($ty:ty) => {
        impl Compare for SubRange<$ty> {
            fn compare(self, other: Self, asts: &AstPair<'_, '_>) -> Result<(), String> {
                if self.len() != other.len() {
                    return Err("list length changed".into());
                }
                for (index, (left, right)) in self.iter().zip(other.iter()).enumerate() {
                    let left = asts.left.get_node_in_sub_range(left);
                    let right = asts.right.get_node_in_sub_range(right);
                    left.compare(right, asts)
                        .map_err(|error| format!("[{index}].{error}"))?;
                }
                Ok(())
            }
        }
    };
}
use compare_sub_range;
