use crate::{
    Accessibility, AssignmentOperator, Ast, AstUtf8, AstWtf8, BinaryOperator, ClassType, DUMMY_SP,
    FormalParameterKind, FunctionType, ImportOrExportKind, ImportPhase, LogicalOperator,
    MethodDefinitionKind, PropertyKind, SourceType, Span, SubRange, TsMappedTypeModifier,
    TsMethodSignatureKind, TsModuleDeclarationKind, TsTypeOperatorKind, UnaryOperator,
    UpdateOperator, VariableKind, brand::Brand, handle::SubRangeNode,
};

/// Clones an AST node or handle from `src` into a different destination AST `dst`.
///
/// Strings are copied into `dst`'s arena and spans are reset to [`DUMMY_SP`]
/// because byte offsets from `src` are not valid positions in `dst.source()`.
pub trait CloneInto<'a, 'b, SrcB = Brand<'static>, DstB = Brand<'static>>: Sized {
    type Cloned;

    fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned;
}

impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for Span {
    type Cloned = Span;

    #[inline]
    fn clone_into_ast(&self, _src: &Ast<'a, SrcB>, _dst: &mut Ast<'b, DstB>) -> Self::Cloned {
        DUMMY_SP
    }
}

macro_rules! impl_clone_into_trivial {
    ($i:ident) => {
        impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for $i {
            type Cloned = $i;

            #[inline]
            fn clone_into_ast(
                &self,
                _src: &Ast<'a, SrcB>,
                _dst: &mut Ast<'b, DstB>,
            ) -> Self::Cloned {
                *self
            }
        }
    };
}

impl_clone_into_trivial!(bool);
impl_clone_into_trivial!(f64);
impl_clone_into_trivial!(UnaryOperator);
impl_clone_into_trivial!(UpdateOperator);
impl_clone_into_trivial!(BinaryOperator);
impl_clone_into_trivial!(LogicalOperator);
impl_clone_into_trivial!(AssignmentOperator);
impl_clone_into_trivial!(ImportPhase);
impl_clone_into_trivial!(SourceType);
impl_clone_into_trivial!(MethodDefinitionKind);
impl_clone_into_trivial!(Accessibility);
impl_clone_into_trivial!(ClassType);
impl_clone_into_trivial!(VariableKind);
impl_clone_into_trivial!(FunctionType);
impl_clone_into_trivial!(FormalParameterKind);
impl_clone_into_trivial!(PropertyKind);
impl_clone_into_trivial!(ImportOrExportKind);
impl_clone_into_trivial!(TsTypeOperatorKind);
impl_clone_into_trivial!(TsMethodSignatureKind);
impl_clone_into_trivial!(TsModuleDeclarationKind);
impl_clone_into_trivial!(TsMappedTypeModifier);

impl<'a, 'b, SrcB, DstB, C, T: CloneInto<'a, 'b, SrcB, DstB, Cloned = C>>
    CloneInto<'a, 'b, SrcB, DstB> for Vec<T>
{
    type Cloned = Vec<C>;

    fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
        let mut cloned = Vec::with_capacity(self.len());
        for item in self {
            cloned.push(item.clone_into_ast(src, dst));
        }
        cloned
    }
}

impl<'a, 'b, SrcB, DstB, C, T: CloneInto<'a, 'b, SrcB, DstB, Cloned = C>>
    CloneInto<'a, 'b, SrcB, DstB> for Option<T>
{
    type Cloned = Option<C>;

    #[inline]
    fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
        self.as_ref().map(|it| it.clone_into_ast(src, dst))
    }
}

impl<'a, 'b, SrcB, DstB, C, T> CloneInto<'a, 'b, SrcB, DstB> for SubRange<T>
where
    C: SubRangeNode<DstB>,
    T: CloneInto<'a, 'b, SrcB, DstB, Cloned = C> + SubRangeNode<SrcB>,
{
    type Cloned = SubRange<C>;

    #[inline]
    fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
        #[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
        {
            let (start, end) = dst.clone_sub_range_from(src, self.start, self.end);
            SubRange::new(start, end)
        }
        #[cfg(all(target_arch = "wasm32", feature = "wasm_plugin"))]
        {
            if self.is_empty() {
                return SubRange::empty();
            }
            let mut ids = Vec::with_capacity(self.len());
            for id in self.iter() {
                let node = src.get_node_in_sub_range(id);
                ids.push(node.clone_into_ast(src, dst));
            }
            dst.add_sub_range(ids)
        }
    }
}

impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for AstUtf8<SrcB> {
    type Cloned = AstUtf8<DstB>;

    #[inline]
    fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
        if self.is_empty() {
            AstUtf8::EMPTY
        } else {
            dst.add_utf8(src.get_utf8(*self))
        }
    }
}

impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for AstWtf8<SrcB> {
    type Cloned = AstWtf8<DstB>;

    #[inline]
    fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
        if self.is_empty() {
            AstWtf8::EMPTY
        } else {
            dst.add_wtf8(src.get_wtf8(*self))
        }
    }
}
