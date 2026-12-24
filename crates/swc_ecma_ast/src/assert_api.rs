//! Compile-time API and layout compatibility assertions shared by the `native`
//! and `wasm_plugin` backends.

use std::mem::{align_of, offset_of, size_of};

use swc_next_allocator::{
    Allocator, IndexSlice, hash_map::HashMap as ArenaHashMap, vec::ArenaVec, wtf8::Wtf8,
};

use crate::{
    Ast, AstNode, AstUtf8, AstWtf8, Comment, CommentPosition, Expr, ExtraDataId, FormalParameters,
    Lang, NodeId, NodeKind, Program, SourceType, Span, Stmt, SubRange, Traverse, TraverseAction,
    TraverseCtx, TraverseMut, TraverseMutCtx, TraverseMutWith, TraverseWith,
    TsTypeParameterDeclaration, Visit, VisitMut, VisitMutWith, VisitWith,
    handle::{NodeExtraDataId, SubRangeNode},
};

const _: () = {
    assert!(size_of::<NodeId>() == size_of::<u32>());
    assert!(align_of::<NodeId>() == align_of::<u32>());
    assert!(size_of::<ExtraDataId>() == size_of::<u32>());
    assert!(align_of::<ExtraDataId>() == align_of::<u32>());

    // Wasm plugin pack/unpack and extra-pair reads rely on `(start, end)` word order.
    assert!(size_of::<SubRange<()>>() == 8);
    assert!(align_of::<SubRange<()>>() == align_of::<u32>());
    assert!(offset_of!(SubRange<()>, start) == 0);
    assert!(offset_of!(SubRange<()>, end) == 4);

    assert!(size_of::<Span>() == 8);
    assert!(align_of::<Span>() == align_of::<u32>());
    assert!(offset_of!(Span, start) == 0);
    assert!(offset_of!(Span, end) == 4);

    assert!(size_of::<AstUtf8>() == 8);
    assert!(align_of::<AstUtf8>() == align_of::<u32>());
    assert!(offset_of!(AstUtf8, start) == 0);
    assert!(offset_of!(AstUtf8, end) == 4);

    assert!(size_of::<AstWtf8>() == 8);
    assert!(align_of::<AstWtf8>() == align_of::<u32>());
    assert!(offset_of!(AstWtf8, start) == 0);
    assert!(offset_of!(AstWtf8, end) == 4);

    assert!(size_of::<Comment>() == 16);
    assert!(align_of::<Comment>() == align_of::<u32>());

    assert!(size_of::<Program>() == size_of::<NodeId>());
    assert!(size_of::<Stmt>() == size_of::<NodeId>());
    assert!(size_of::<Expr>() == size_of::<NodeId>());
};

#[allow(dead_code, clippy::extra_unused_lifetimes, clippy::type_complexity)]
const _: () = {
    fn assert_branded_ast_api<'a, B, N, I, P, R>()
    where
        N: SubRangeNode<B>,
        I: IntoIterator<Item = N>,
        P: FnMut(&Comment) -> bool,
        R: FnMut(CommentPosition, u32) -> Option<u32>,
    {
        let _: fn(&Ast<'a, B>) -> Program<B> = Ast::root_program;
        let _: fn(&Ast<'a, B>) -> Expr<B> = Ast::root_expression;
        let _: fn(&Ast<'a, B>) -> Stmt<B> = Ast::root_statement;
        let _: fn(&Ast<'a, B>) -> FormalParameters<B> = Ast::root_parameters;
        let _: fn(&Ast<'a, B>) -> TsTypeParameterDeclaration<B> = Ast::root_type_parameters;
        let _: fn(&mut Ast<'a, B>, Program<B>) = Ast::set_root_program;
        let _: fn(&mut Ast<'a, B>, Expr<B>) = Ast::set_root_expression;
        let _: fn(&mut Ast<'a, B>, Stmt<B>) = Ast::set_root_statement;
        let _: fn(&mut Ast<'a, B>, FormalParameters<B>) = Ast::set_root_parameters;
        let _: fn(&mut Ast<'a, B>, TsTypeParameterDeclaration<B>) = Ast::set_root_type_parameters;
        let _: fn(&mut Ast<'a, B>, I) -> SubRange<N> = Ast::add_sub_range;
        let _: fn(&Ast<'a, B>, NodeExtraDataId<N>) -> N = Ast::get_node_in_sub_range;
        let _: fn(&mut Ast<'a, B>, SourceType, Lang) = Ast::set_source_metadata;
        let _: fn(&mut Ast<'a, B>) = Ast::clear_attached_comments;
        let _: fn(&mut Ast<'a, B>, usize, usize) = Ast::reserve;
        let _: fn(&Ast<'a, B>) -> &'a Allocator = Ast::allocator;
        let _: fn(&Ast<'a, B>) -> ArenaHashMap<'a, u32, ArenaVec<'a, Comment>> =
            Ast::create_comments_map;
        let _: for<'b> fn(&'b Ast<'a, B>) -> &'b [Comment] = Ast::comments;
        let _: fn(&mut Ast<'a, B>, P) = Ast::retain_comments;
        let _: fn(&mut Ast<'a, B>, R) = Ast::retarget_comments;
        let _: fn(&Ast<'a, B>) -> SourceType = Ast::source_type;
        let _: fn(&Ast<'a, B>) -> Lang = Ast::lang;
        let _: fn(&Ast<'a, B>) -> bool = Ast::is_ts;
        let _: fn(&Ast<'a, B>) -> bool = Ast::is_jsx;
        let _: fn(&Ast<'a, B>) -> bool = Ast::is_module;
        let _: fn(&Ast<'a, B>) -> &'a str = Ast::source;
        let _: fn(&mut Ast<'a, B>, &str) -> AstUtf8<B> = Ast::add_utf8;
        let _: fn(&mut Ast<'a, B>, &Wtf8) -> AstWtf8<B> = Ast::add_wtf8;
        let _: fn(&Ast<'a, B>, AstUtf8<B>) -> &'a str = Ast::get_utf8;
        let _: fn(&Ast<'a, B>, AstWtf8<B>) -> &'a Wtf8 = Ast::get_wtf8;
        let _: fn(&Ast<'a, B>) -> AstUtf8<B> = Ast::empty_utf8;
        let _: fn(&Ast<'a, B>) -> AstWtf8<B> = Ast::empty_wtf8;
        let _: fn(&Ast<'a, B>) -> usize = Ast::node_count;
        let _: fn(&Ast<'a, B>) -> usize = Ast::extra_data_count;
        let _: fn(&Ast<'a, B>, NodeId<B>) -> NodeKind = Ast::node_kind;
        let _: for<'b> fn(&'b Ast<'a, B>) -> &'b IndexSlice<NodeId, [NodeKind]> = Ast::node_kinds;
        let _: fn(&Ast<'a, B>, NodeId<B>) -> Span = Ast::span;
    }

    fn assert_raw_ast_api<'a, Old: AstNode, New: AstNode>() {
        let _: unsafe fn(&'a str, &'a Allocator) -> Ast<'a> = Ast::new;
        let _: unsafe fn(&mut Ast<'a>, NodeId, NodeId) = Ast::set_data;
        let _: unsafe fn(&mut Ast<'a>, Old, New) -> New = Ast::replace_data;
        let _: fn(&mut Ast<'a>, ArenaVec<'a, Comment>) = Ast::set_attached_comments;
        let _: unsafe fn(&mut Ast<'a>, usize, usize) = Ast::truncate;
    }

    fn assert_visitor_traits<'a, State, B, V, VM, T, TM>()
    where
        V: Visit<'a, B>,
        VM: VisitMut<'a, B>,
        T: Traverse<'a, State, B>,
        TM: TraverseMut<'a, State, B>,
    {
        let _: fn(Program<B>, &mut V) = Program::visit_with;
        let _: fn(Program<B>, &mut VM) -> Option<Program<B>> = Program::visit_mut_with;
        let _: fn(Program<B>, &mut T, &mut TraverseCtx<'_, 'a, State, B>) = Program::traverse_with;
        let _: fn(
            Program<B>,
            &mut TM,
            &mut TraverseMutCtx<'_, 'a, State, B>,
        ) -> TraverseAction<Program<B>> = Program::traverse_mut_with;
    }
};
