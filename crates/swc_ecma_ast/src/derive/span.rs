use crate::{Ast, DUMMY_SP, brand::Brand};

pub trait GetSpan<B = Brand<'static>>: Copy {
    fn span(self, ast: &Ast<'_, B>) -> crate::Span;

    #[inline]
    fn span_lo(self, ast: &Ast<'_, B>) -> u32 {
        self.span(ast).start
    }

    #[inline]
    fn span_hi(self, ast: &Ast<'_, B>) -> u32 {
        self.span(ast).end
    }
}

pub trait SetSpan<B = Brand<'static>>: Copy {
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span);
}

impl<B> SetSpan<B> for crate::NodeKindData<B> {
    #[inline]
    fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
        // SAFETY: Every variant holds a live handle from this AST.
        unsafe { ast.set_span_unchecked(self.node_id(), span) };
    }
}

impl<B, S> GetSpan<B> for Option<S>
where
    S: GetSpan<B>,
{
    #[inline]
    fn span(self, ast: &Ast<'_, B>) -> crate::Span {
        match self {
            Some(s) => s.span(ast),
            None => DUMMY_SP,
        }
    }
}
