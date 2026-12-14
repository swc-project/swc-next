use crate::{
    Accessibility, AssignmentOperator, Ast, AstUtf8, AstWtf8, BinaryOperator, ClassType,
    FormalParameterKind, FunctionType, ImportOrExportKind, ImportPhase, LogicalOperator,
    MethodDefinitionKind, PropertyKind, SourceType, Span, SubRange, TsMappedTypeModifier,
    TsMethodSignatureKind, TsModuleDeclarationKind, TsTypeOperatorKind, UnaryOperator,
    UpdateOperator, VariableKind, brand::Brand, node_id::SubRangeNode,
};

pub trait CloneIn<'a, B = Brand<'static>>: Sized {
    type Cloned;

    fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned;
}

macro_rules! impl_clone_in_trivial {
    ($i:ident) => {
        impl<'a, B> CloneIn<'a, B> for $i {
            type Cloned = $i;

            fn clone_in(&self, _ast: &mut Ast<'a, B>) -> Self::Cloned {
                *self
            }
        }
    };
}

impl_clone_in_trivial!(Span);
impl_clone_in_trivial!(bool);
impl_clone_in_trivial!(f64);
impl_clone_in_trivial!(UnaryOperator);
impl_clone_in_trivial!(UpdateOperator);
impl_clone_in_trivial!(BinaryOperator);
impl_clone_in_trivial!(LogicalOperator);
impl_clone_in_trivial!(AssignmentOperator);
impl_clone_in_trivial!(ImportPhase);
impl_clone_in_trivial!(SourceType);
impl_clone_in_trivial!(MethodDefinitionKind);
impl_clone_in_trivial!(Accessibility);
impl_clone_in_trivial!(ClassType);
impl_clone_in_trivial!(VariableKind);
impl_clone_in_trivial!(FunctionType);
impl_clone_in_trivial!(FormalParameterKind);
impl_clone_in_trivial!(PropertyKind);
impl_clone_in_trivial!(ImportOrExportKind);
impl_clone_in_trivial!(TsTypeOperatorKind);
impl_clone_in_trivial!(TsMethodSignatureKind);
impl_clone_in_trivial!(TsModuleDeclarationKind);
impl_clone_in_trivial!(TsMappedTypeModifier);

impl<'a, B, C, T: CloneIn<'a, B, Cloned = C>> CloneIn<'a, B> for Vec<T> {
    type Cloned = Vec<C>;

    fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
        let mut cloned = Vec::with_capacity(self.len());
        for item in self {
            cloned.push(item.clone_in(ast));
        }
        cloned
    }
}

impl<'a, B, C, T: CloneIn<'a, B, Cloned = C>> CloneIn<'a, B> for Option<T> {
    type Cloned = Option<C>;

    fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
        self.as_ref().map(|it| it.clone_in(ast))
    }
}

impl<'a, B, C, T> CloneIn<'a, B> for SubRange<T>
where
    C: SubRangeNode<B>,
    T: CloneIn<'a, B, Cloned = C> + SubRangeNode<B>,
{
    type Cloned = SubRange<C>;

    #[inline]
    fn clone_in(&self, ast: &mut Ast<'a, B>) -> Self::Cloned {
        let len = self.len();
        if len == 0 {
            return SubRange::empty();
        }
        if len <= 8 {
            let mut buf = [crate::ExtraDataUnit::from_raw_node_id(0); 8];
            for (slot, id) in buf.iter_mut().zip(self.iter()) {
                let node = ast.get_node_in_sub_range(id);
                *slot =
                    crate::ExtraDataUnit::from_raw_node_id(node.clone_in(ast).into_raw_node_id());
            }
            let start = ast.add_extra_data_slice(&buf[..len]);
            return SubRange::new(
                start,
                crate::ExtraDataId::from_usize_unchecked(start.index() + len),
            );
        }
        let mut ids = Vec::with_capacity(len);
        for id in self.iter() {
            let node = ast.get_node_in_sub_range(id);
            ids.push(node.clone_in(ast));
        }
        ast.add_sub_range(ids)
    }
}

impl<'a, B> CloneIn<'a, B> for AstUtf8<B> {
    type Cloned = Self;

    fn clone_in(&self, _ast: &mut Ast<'a, B>) -> Self::Cloned {
        *self
    }
}

impl<'a, B> CloneIn<'a, B> for AstWtf8<B> {
    type Cloned = Self;

    fn clone_in(&self, _ast: &mut Ast<'a, B>) -> Self::Cloned {
        *self
    }
}
