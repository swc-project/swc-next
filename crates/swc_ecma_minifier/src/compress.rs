//! Single-pass AST compression.
//!
//! Coordinates pre-traversal semantic analysis (`Candidates::build`) with a
//! single bottom-up AST traversal (`Compressor::walk_program`) and post-pass
//! annotation cleanup (`annotations::drop_stale_annotations`).
//!
//! ```js
//! // Before
//! function f(x) {
//!   "use strict";
//!   const obj = { m(y) { return 1 + 2 + y; } };
//!   let unused = 0;
//!   return obj.m(x);
//! }
//!
//! // After
//! function f(x) {
//!   "use strict";
//!   return { m: (y) => 3 + y }.m(x);
//! }
//! ```

use std::cell::{Cell, RefCell};

use rustc_hash::FxHashSet;
use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    Argument, ArgumentData, ArrayExpression, ArrayPattern, ArrowFunctionBody,
    ArrowFunctionBodyData, ArrowFunctionExpression, AssignmentExpression, AssignmentOperator,
    AssignmentTarget, AssignmentTargetData, Ast, AstCtx, AstUtf8, BinaryExpression, BinaryOperator,
    BindingIdentifier, BindingPattern, BindingPatternData, BlockStatement, BooleanLiteral,
    CallExpression, Class, ClassElementData, ClassType, ConditionalExpression, Decl, DeclData,
    Decorator, Directive, DoWhileStatement, ExportDefaultDeclaration, ExportDefaultDeclarationKind,
    ExportDefaultDeclarationKindData, ExportNamedDeclaration, Expr, ExprData, ExpressionStatement,
    ForInStatement, ForOfStatement, ForStatement, ForStatementInit, ForStatementInitData,
    ForStatementLeft, ForStatementLeftData, FormalParameter, FormalParameterItemData,
    FormalParameterPattern, FormalParameterPatternData, FormalParameters, Function, FunctionBody,
    FunctionType, GetSpan, IdentifierReference, IfStatement, JsxAttributeItemData,
    JsxAttributeValueData, JsxChild, JsxChildData, JsxElement, JsxExpression, JsxExpressionData,
    JsxFragment, LabeledStatement, LogicalExpression, LogicalOperator, MemberExpression,
    MethodDefinitionKind, NewExpression, NodeId, NodeKind, NodeKindData, ObjectExpression,
    ObjectPattern, ObjectProperty, ObjectPropertyKindData, Program, PropertyKey, PropertyKeyData,
    PropertyKind, ReturnStatement, SetSpan, SimpleAssignmentTarget, SimpleAssignmentTargetData,
    SourceType, Span, SpreadElement, Stmt, SubRange, SwitchStatement, TaggedTemplateExpression,
    TemplateLiteral, TryStatement, TsEnumMemberNameData, TsFunction, TsModuleBodyData,
    TsModuleDeclaration, UnaryExpression, UnaryOperator, VariableDeclaration, VariableDeclarator,
    VariableKind, WhileStatement, WithStatement,
};

use crate::{
    CompressOptions, MangleOptions,
    id_set::{IdSet, SmallNodeSet},
    node_flags::{BIND_CONSTANT, BIND_KEPT_CONST, BIND_UNUSED},
};

mod annotations;
mod arrows;
mod booleans;
mod builtins;
mod calls;
mod candidates;
mod collapse;
mod comparisons;
mod conditionals;
mod dead_code;
mod declarations;
mod defines;
mod effects;
mod equiv;
mod extract;
mod fold;
mod function_context;
mod iife;
mod inline;
mod loops;
mod math;
mod modern;
mod order;
mod parameters;
mod properties;
mod reduce;
mod side_effects;
mod statements;
mod strings;
mod switch_try;
mod tails;
mod types;
mod value;
mod vars;

use arrows::{concise_arrow_body, method_to_arrow};
use booleans::{
    AND_OPERAND, Branches, Context, KEPT_MEMBER, NAMING_POSITION, NEGATED, REFERENCE_POSITION,
    TRUTHY, TYPEOF_MEMBER, UNUSED,
};
use candidates::{
    Candidates, ParameterStarts, ScopeInfo, is_global_var, is_initialized, parameters_end,
};
use dead_code::Hoisted;
use effects::may_have_side_effects;
use fold::{
    fold_bool_comparison, fold_bool_comparison_operand, is_dense_array, is_dense_array_literal,
    is_flattenable_object, is_flattenable_object_spread, is_noop_object_spread, values_strict_eq,
};
use reduce::Constant;
use statements::StatementList;
use value::Value;
pub(crate) use value::{skip_parentheses, skip_parentheses_data};

/// The most times a function body is compressed again after a swapped `if`
/// exposed statements at its end; see `StatementList::swapped_exit_ifs`.
const MAX_TAIL_ROUNDS: u32 = 4;

pub(super) fn compress(
    ast: &mut AstCtx<'_>,
    mut options: CompressOptions,
    mangle: Option<&MangleOptions>,
) {
    options.const_to_let &= options.target >= 2015;
    let candidates = Candidates::build(ast, &options, mangle);
    let has_moved_uses = candidates.moved.uses_len() != 0;
    let has_complex_params = candidates.scanned_nodes == 0 || candidates.flags.has_complex_params();
    let mut fast_flags = 0u32;
    if !candidates.unreachable.is_known_empty() {
        fast_flags |= FF_HAS_UNREACHABLE;
    }
    if candidates.has_replaced_members {
        fast_flags |= FF_HAS_REPLACED_MEMBERS;
    }
    if !candidates.property_renames.is_empty() {
        fast_flags |= FF_HAS_PROPERTY_RENAMES;
    }
    if !candidates.dropped_writes.is_known_empty() {
        fast_flags |= FF_HAS_DROPPED_WRITES;
    }
    if options.drop_console && !candidates.dropped_calls.is_known_empty() {
        fast_flags |= FF_HAS_DROPPED_CALLS;
    }
    if !candidates.trimmed_args.is_empty() {
        fast_flags |= FF_HAS_TRIMMED_ARGS;
    }
    if options.inline && !candidates.wrapper_calls.is_empty() {
        fast_flags |= FF_HAS_WRAPPER_CALLS;
    }
    if !candidates.parameters.is_empty() {
        fast_flags |= FF_HAS_PARAMETERS;
    }
    if options.pristine_globals && !candidates.constructors.is_known_empty() {
        fast_flags |= FF_HAS_CONSTRUCTORS;
        if options.evaluate
            && (candidates.string_static_safe
                || (options.target >= 2015 && candidates.number_static_safe))
        {
            fast_flags |= FF_HAS_STATIC_CONSTRUCTORS;
        }
    }
    if options.pristine_globals && candidates.has_math_reads {
        fast_flags |= FF_HAS_MATH_READS;
    }
    if !candidates.branches.is_empty() {
        fast_flags |= FF_HAS_BRANCHES;
    }
    if !candidates.nullish_rewrites.is_empty() {
        fast_flags |= FF_HAS_NULLISH_REWRITES;
    }
    if options.typeofs && !candidates.typeofs.is_empty() {
        fast_flags |= FF_HAS_TYPEOFS;
    }
    if !candidates.pure_calls.is_known_empty() {
        fast_flags |= FF_HAS_PURE_FUNCS;
    }
    if options.booleans || options.conditionals {
        fast_flags |= FF_OPT_TRUTHY_CTX;
    }
    if options.booleans {
        fast_flags |= FF_OPT_BOOLEANS;
    }
    if options.conditionals {
        fast_flags |= FF_OPT_CONDITIONALS;
    }
    if options.evaluate {
        fast_flags |= FF_OPT_EVALUATE;
    }
    if options.comparisons {
        fast_flags |= FF_OPT_COMPARISONS;
    }
    if options.typeofs {
        fast_flags |= FF_OPT_TYPEOFS;
    }
    if options.dead_code {
        fast_flags |= FF_OPT_DEAD_CODE;
    }
    if options.blocks {
        fast_flags |= FF_OPT_BLOCKS;
    }
    if options.side_effects {
        fast_flags |= FF_OPT_SIDE_EFFECTS;
    }
    if options.side_effects || options.negate_iife {
        fast_flags |= FF_OPT_DROP_STMT_VALUES;
    }
    if options.pristine_globals {
        fast_flags |= FF_OPT_PRISTINE_GLOBALS;
    }
    if options.inline {
        fast_flags |= FF_OPT_INLINE;
    }
    if options.arrows && options.target >= 2015 {
        fast_flags |= FF_OPT_ARROWS_ES2015;
    }
    if options.if_return {
        fast_flags |= FF_OPT_IF_RETURN;
    }
    if options.const_to_let {
        fast_flags |= FF_OPT_CONST_TO_LET;
    }
    if has_complex_params {
        fast_flags |= FF_HAS_COMPLEX_PARAMS;
    }
    let mut call_param_filter = NodeFilter::default();
    for &id in candidates.trimmed_args.keys() {
        call_param_filter.insert(id);
    }
    for &id in candidates.wrapper_calls.keys() {
        call_param_filter.insert(id);
    }
    for &id in candidates.parameters.keys() {
        call_param_filter.insert(id);
    }
    // SAFETY: Compression keeps all handles within their originating AST.
    let ast = unsafe { ast.ast_mut() };
    if annotations::has_any_pure_annotation(ast) {
        fast_flags |= FF_HAS_PURE_COMMENTS;
    }
    let program = ast.root_program();
    let root_flags = if matches!(
        ast.source_type(),
        SourceType::Module | SourceType::Unambiguous
    ) {
        FUNCTION_CAN_SUSPEND
    } else {
        0
    };
    let mut compressor = Compressor {
        options,
        candidates,
        fast_flags,
        has_moved_uses,
        deleted_globals: SmallNodeSet::default(),
        deleted_reads: SmallNodeSet::default(),
        primitive_bindings: SmallNodeSet::default(),
        pending_typeofs: Vec::new(),
        hoisted: Vec::new(),
        unnamed: SmallNodeSet::default(),
        wrapped: SmallNodeSet::default(),
        statement_list: StatementList::default(),
        collapse_buffers: collapse::Buffers::default(),
        collapse_seq_buffers: collapse::Buffers::default(),
        collapse_pure: collapse::PureReads::default(),
        collapse_depth: 0,
        collapse_exposed_block: false,
        effects: Cell::default(),
        function_tail: Vec::new(),
        function_flags: root_flags,
        derived_this: false,
        removed_reads: RefCell::default(),
        bindings: Vec::new(),
        var_scopes: Vec::new(),
        var_names: Vec::new(),
        var_loop_heads: Vec::new(),
        extracted: SmallNodeSet::default(),
        extracted_len: 0,
        trailing: FxHashSet::default(),
        converted_arrows: SmallNodeSet::default(),
        arrow_track: ARROW_TRACK_OFF,
        last_clean_arrow_fn: None,
        nesting: Vec::new(),
        call_param_filter,
    };
    compressor.walk_program(ast, program);
    annotations::drop_stale_annotations(ast);
}

// Constant-during-traversal fast-path flags packed in `Compressor::fast_flags`
// (offset 0, cache line 0) so hot node dispatch avoids chasing cold offsets
// across `CompressOptions` and `Candidates`.
const FF_HAS_UNREACHABLE: u32 = 1 << 0;
const FF_HAS_REPLACED_MEMBERS: u32 = 1 << 1;
const FF_HAS_PROPERTY_RENAMES: u32 = 1 << 2;
const FF_HAS_DROPPED_WRITES: u32 = 1 << 3;
const FF_HAS_DROPPED_CALLS: u32 = 1 << 4;
const FF_HAS_TRIMMED_ARGS: u32 = 1 << 5;
const FF_HAS_WRAPPER_CALLS: u32 = 1 << 6;
const FF_HAS_PARAMETERS: u32 = 1 << 7;
const FF_HAS_CONSTRUCTORS: u32 = 1 << 8;
const FF_HAS_STATIC_CONSTRUCTORS: u32 = 1 << 9;
const FF_HAS_MATH_READS: u32 = 1 << 10;
const FF_HAS_BRANCHES: u32 = 1 << 11;
const FF_HAS_NULLISH_REWRITES: u32 = 1 << 12;
const FF_HAS_TYPEOFS: u32 = 1 << 13;
pub(super) const FF_HAS_PURE_FUNCS: u32 = 1 << 14;
const FF_OPT_TRUTHY_CTX: u32 = 1 << 15;
const FF_OPT_BOOLEANS: u32 = 1 << 16;
const FF_OPT_CONDITIONALS: u32 = 1 << 17;
const FF_OPT_EVALUATE: u32 = 1 << 18;
const FF_OPT_COMPARISONS: u32 = 1 << 19;
const FF_OPT_TYPEOFS: u32 = 1 << 20;
const FF_OPT_DEAD_CODE: u32 = 1 << 21;
const FF_OPT_BLOCKS: u32 = 1 << 22;
const FF_OPT_SIDE_EFFECTS: u32 = 1 << 23;
const FF_OPT_DROP_STMT_VALUES: u32 = 1 << 24;
const FF_OPT_PRISTINE_GLOBALS: u32 = 1 << 25;
const FF_OPT_INLINE: u32 = 1 << 26;
const FF_OPT_ARROWS_ES2015: u32 = 1 << 27;
const FF_OPT_IF_RETURN: u32 = 1 << 28;
const FF_OPT_CONST_TO_LET: u32 = 1 << 29;
pub(super) const FF_HAS_PURE_COMMENTS: u32 = 1 << 30;
const FF_HAS_COMPLEX_PARAMS: u32 = 1 << 31;

/// Bit in `Compressor::function_flags`: innermost open function is an async generator.
const FUNCTION_ASYNC_GENERATOR: u8 = 1;
/// Bit in `Compressor::function_flags`: current context can contain `await` or `yield`.
const FUNCTION_CAN_SUSPEND: u8 = 2;
/// Bit in `Compressor::function_flags`: current context is in the block of a
/// `try` statement with a `catch` clause. Nested functions and static blocks
/// keep it, because the block can run them, as in an IIFE.
const FUNCTION_IN_TRY: u8 = 4;

/// `Compressor::arrow_track` states for tracking whether an IIFE candidate's
/// own arrow context is free of `this`, `super`, `MetaProperty`, `eval`,
/// `arguments`, `await`, and `yield`.
const ARROW_TRACK_OFF: u8 = 0;
const ARROW_TRACK_CLEAN: u8 = 1;
const ARROW_TRACK_BLOCKED: u8 = 2;

/// Fixed-size 512-bit (one cache line) blocked Bloom filter over `NodeId`s.
///
/// Gates rare `FxHashMap<NodeId, _>` probes (`trimmed_args`, `wrapper_calls`,
/// `parameters`) with a single L1-resident word load and zero heap allocation.
#[derive(Default)]
struct NodeFilter {
    words: [u64; 8],
}

impl NodeFilter {
    #[inline]
    fn hash_word_mask(id: NodeId) -> (usize, u64) {
        let h = (id.index() as u32).wrapping_mul(0x9e37_79b9);
        let word = (h >> 29) as usize;
        let mask = (1u64 << ((h >> 23) & 63)) | (1u64 << ((h >> 17) & 63));
        (word, mask)
    }

    #[inline]
    fn insert(&mut self, id: NodeId) {
        let (word, mask) = Self::hash_word_mask(id);
        self.words[word] |= mask;
    }

    #[inline]
    fn may_contain(&self, id: NodeId) -> bool {
        let (word, mask) = Self::hash_word_mask(id);
        (self.words[word] & mask) == mask
    }
}

/// Compression and mangling state for one direct bottom-up traversal.
///
/// Children are compressed and renamed before their parent's exit logic, so
/// exit rewrites see final children. Entry checks decide from original syntax,
/// before any child is rewritten.
struct Compressor {
    options: CompressOptions,
    candidates: Candidates,
    /// Packed read-only option and non-empty candidate bitmask (`FF_*`).
    fast_flags: u32,
    /// Whether `candidates.moved` has moved uses.
    has_moved_uses: bool,
    /// Global reads and property chains that are `delete` operands, which
    /// are kept. Reads inside the operands, such as computed keys, are
    /// replaced.
    deleted_globals: SmallNodeSet,
    /// Reads of inlined bindings that are `delete` operands.
    deleted_reads: SmallNodeSet,
    primitive_bindings: SmallNodeSet,
    pending_typeofs: Vec<TypeofRewrite>,
    /// Hoisted declarations in open functions. Each function's entries are
    /// dropped when it exits.
    hoisted: Vec<Hoisted>,
    /// The `(0, value)` sequences that `keep_unnamed` builds.
    unnamed: SmallNodeSet,
    /// The anonymous functions and classes that replace wrapper calls, such as
    /// `identity(class {})`. A function around the call can be inlined later.
    wrapped: SmallNodeSet,
    statement_list: StatementList,
    /// Buffers of `collapse_list`.
    collapse_buffers: collapse::Buffers,
    /// Buffers of `collapse_sequence`.
    collapse_seq_buffers: collapse::Buffers,
    /// The values that the current `collapse_vars` walk for several reads
    /// moves.
    collapse_pure: collapse::PureReads,
    /// The number of expressions that enclose the expression that the
    /// current `collapse_vars` walk visits, from the outermost target.
    collapse_depth: u32,
    /// Whether `collapse_list` or `compress_tail` exposed statements that
    /// `StatementList::compress` may join into a new leading sequence.
    collapse_exposed_block: bool,
    /// Buffer of `drop_value`.
    effects: Cell<Vec<Expr>>,
    /// Buffer of `compress_tail`.
    function_tail: Vec<Stmt>,
    /// Flags for the current execution context (program root, open function,
    /// or static block): `FUNCTION_ASYNC_GENERATOR`, `FUNCTION_CAN_SUSPEND`,
    /// `FUNCTION_IN_TRY`.
    function_flags: u8,
    /// Whether the innermost open non-arrow function is a derived class
    /// constructor (where `this` may be uninitialized before `super()`).
    derived_this: bool,
    /// Repeated reads of local bindings that the conditionals rewrite
    /// removed, for `collapse_vars`; see `Collapse::pairs`.
    removed_reads: RefCell<booleans::RemovedReads>,
    /// Buffer of binding identifiers.
    bindings: Vec<BindingIdentifier>,
    /// Each open scope of `var` declarations, or `None` where `hoist_vars`
    /// does not apply: the program and class static blocks.
    var_scopes: Vec<Option<vars::Scope>>,
    /// Flat stack of hoisted `var` binding names across open `var_scopes`.
    var_names: Vec<BindingIdentifier>,
    /// Flat stack of hoistable `for (var a in/of b)` loop heads across open
    /// `var_scopes`.
    var_loop_heads: Vec<Stmt>,
    /// Unused declarators whose initializers can have side effects. When
    /// the traversal exits their statement, each is replaced with the side
    /// effects of its initializer; see `extract_unused`.
    extracted: SmallNodeSet,
    /// Number of active entries in `extracted`.
    extracted_len: usize,
    /// Unused declarators with side effects at the end of a declaration
    /// that keeps other declarators. When the statement list that holds the
    /// declaration is compressed, their side effects move into a statement
    /// after it; see `split_trailing`.
    trailing: FxHashSet<NodeId>,
    /// Arrow functions created from IIFEs during this traversal, which are
    /// already verified free of function-context references (`this`,
    /// `arguments`, `super`, `new.target`, direct `eval`, `await`, `yield`).
    converted_arrows: SmallNodeSet,
    /// Bottom-up arrow-context tracker for the innermost IIFE candidate:
    /// `ARROW_TRACK_OFF` (0), `ARROW_TRACK_CLEAN` (1), or `ARROW_TRACK_BLOCKED` (2).
    arrow_track: u8,
    /// Most recently walked IIFE candidate `Function` verified clean by
    /// `arrow_track`, checked immediately by `exit_iife_call`.
    last_clean_arrow_fn: Option<NodeId>,
    /// Currently open execution containers (`Program`, `Function`,
    /// `ArrowFunctionExpression`, `Class` body, `StaticBlock`), outermost
    /// first. Used by `iife::Blocked` to allow inlining calls that remain
    /// nested relative to a blocked read's declaration container.
    nesting: Vec<NodeId>,
    /// Single-cache-line filter over keys of `candidates.trimmed_args`,
    /// `candidates.wrapper_calls`, and `candidates.parameters`.
    call_param_filter: NodeFilter,
}

/// A `"u" < typeof a` comparison of a local `var` binding.
struct TypeofRewrite {
    binary: BinaryExpression,
    argument: Expr,
    binding: NodeId,
}

/// Whether a declared binding starts with a known primitive value.
fn primitive_initializer(ast: &Ast<'_>, declarator: VariableDeclarator) -> bool {
    declarator
        .init(ast)
        .is_none_or(|expr| Value::of(ast, expr).is_some())
}

/// The length of a constant substitution in a template, at most: the code
/// generator can print a number shorter than `reduce::cost` counts, as
/// `1e5` for `100000` or `.5` for `0.5`.
fn substitution_length(value: Value<'_>, booleans: bool) -> usize {
    let length = reduce::cost(value, booleans).unwrap_or(usize::MAX / 4);
    let Value::Number(number) = value else {
        return length;
    };
    if !number.is_finite() {
        return length;
    }
    let mut buffer = zmij_ecma::Buffer::new();
    let text = buffer.format_finite(number.abs());
    let zeros = text.len() - text.trim_end_matches('0').len();
    let compact = if let Some(fraction) = text.strip_prefix("0.") {
        fraction.len() + 1
    } else if zeros > 2 && !text.contains(['.', 'e']) {
        text.len() - zeros + 1 + zeros.to_string().len()
    } else {
        text.len()
    };
    length.min(usize::from(number.is_sign_negative()) + compact)
}

/// The length of `text` printed as a string literal, as the code generator
/// prints it: in the quotes that `text` holds fewer of, with escapes for
/// those quotes, backslashes, line breaks, and some other characters.
fn quoted_length(text: &Wtf8) -> usize {
    let bytes = text.as_bytes();
    let count = |byte: u8| bytes.iter().filter(|&&other| other == byte).count();
    let escapes: usize = bytes
        .iter()
        .map(|byte| match byte {
            b'\\' | b'\n' | b'\r' | 0 | 8 | 11 | 12 => 1,
            7 | 27 => 3,
            _ => 0,
        })
        .sum();
    // `\u2028`, `\u2029`, `\uFEFF`, and lone surrogates take three bytes in
    // WTF-8 and print as six-byte `\uXXXX` escapes.
    let separators = bytes
        .windows(3)
        .filter(|window| {
            matches!(
                window,
                [0xe2, 0x80, 0xa8 | 0xa9] | [0xef, 0xbb, 0xbf] | [0xed, 0xa0..=0xbf, 0x80..=0xbf]
            )
        })
        .count();
    bytes.len() + 2 + count(b'"').min(count(b'\'')) + escapes + 3 * separators
}

/// The printed length of `text` as a template literal quasi (without backticks).
fn template_quasi_length(text: &Wtf8) -> usize {
    let bytes = text.as_bytes();
    let mut extra = 0usize;
    for (i, &byte) in bytes.iter().enumerate() {
        extra += match byte {
            b'`' | b'\\' | b'\r' | 8 | 11 | 12 => 1,
            0 => {
                if bytes.get(i + 1).is_some_and(u8::is_ascii_digit) {
                    3
                } else {
                    1
                }
            }
            7 | 27 => 3,
            b'$' if bytes.get(i + 1) == Some(&b'{') => 1,
            _ => 0,
        };
    }
    let escapes = bytes
        .windows(3)
        .filter(|window| {
            matches!(
                window,
                [0xe2, 0x80, 0xa8 | 0xa9] | [0xef, 0xbb, 0xbf] | [0xed, 0xa0..=0xbf, 0x80..=0xbf]
            )
        })
        .count();
    bytes.len() + extra + 3 * escapes
}

fn number(ast: &mut Ast<'_>, span: Span, value: f64) -> Expr {
    Expr::NumericLiteral(ast.numeric_literal(span, value, None))
}

/// Emits `(0, value)` where a bare expression would keep a reference or acquire a name.
fn unbound_value(ast: &mut Ast<'_>, span: Span, value: Expr) -> Expr {
    let zero = number(ast, span, 0.0);
    let expressions = ast.add_sub_range([zero, value]);
    Expr::SequenceExpression(ast.sequence_expression(span, expressions))
}

fn undefined(ast: &mut Ast<'_>, span: Span) -> Expr {
    let zero = number(ast, span, 0.0);
    Expr::UnaryExpression(ast.unary_expression(span, zero, UnaryOperator::Void))
}

fn is_undefined_string(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(ast.expr_data(expr), ExprData::StringLiteral(literal)
        if ast.get_wtf8(literal.value(ast)).as_bytes() == b"undefined")
}

/// The directives of a body without the `"use strict"` directives that have
/// no effect: all of them in `strict` code, and repeated ones otherwise.
/// Returns `None` when none is removed. A directive that a following string
/// statement would replace is kept.
fn redundant_directives(
    ast: &mut Ast<'_>,
    directives: SubRange<Directive>,
    body: SubRange<Stmt>,
    strict: bool,
) -> Option<SubRange<Directive>> {
    let mut seen = strict;
    let mut kept = Vec::new();
    let mut removed = false;
    for id in directives.iter() {
        let directive = ast.get_node_in_sub_range(id);
        if ast.get_utf8(directive.value(ast)) == "use strict" {
            if seen {
                removed = true;
                continue;
            }
            seen = true;
        }
        kept.push(directive);
    }
    if !removed {
        return None;
    }
    // Without directives, a leading string statement would become one.
    if kept.is_empty() && body.get_node(ast, 0).is_some_and(|statement| {
        matches!(ast.kind_data(statement.node_id()), NodeKindData::ExpressionStatement(statement)
                if matches!(ast.expr_data(statement.expression(ast)), ExprData::StringLiteral(_)))
    }) {
        return None;
    }
    Some(ast.add_sub_range(kept))
}

/// The name of the identifier that a shorthand binding property binds.
fn binding_name(ast: &Ast<'_>, pattern: BindingPattern) -> Option<AstUtf8> {
    match ast.binding_pattern_data(pattern) {
        BindingPatternData::BindingIdentifier(binding) => Some(binding.name(ast)),
        BindingPatternData::SimpleAssignmentTarget(target) => {
            match ast.simple_assignment_target_data(target) {
                SimpleAssignmentTargetData::IdentifierReference(reference) => {
                    Some(reference.name(ast))
                }
                _ => None,
            }
        }
        BindingPatternData::AssignmentPattern(pattern) => binding_name(ast, pattern.left(ast)),
        _ => None,
    }
}

/// Updates a property's `shorthand` flag after its key or value may have
/// changed: expands `{ a }` when its value no longer matches its key, and
/// emits `{ a }` for `{ a: a }` when `allow_shorthand` is true (excluding
/// `{ __proto__: __proto__ }`, which sets the prototype).
#[inline]
fn update_shorthand(ast: &mut Ast<'_>, node: ObjectProperty, allow_shorthand: bool) {
    let value = node.value(ast);
    update_shorthand_value(ast, node, value, allow_shorthand);
}

#[inline]
fn update_shorthand_value(
    ast: &mut Ast<'_>,
    node: ObjectProperty,
    value: Expr,
    allow_shorthand: bool,
) {
    let shorthand = node.shorthand(ast);
    if !shorthand && !allow_shorthand {
        return;
    }
    let matching_key = if let ExprData::IdentifierReference(value) = ast.expr_data(value)
        && !node.computed(ast)
        && !node.method(ast)
        && node.kind(ast) == PropertyKind::Init
        && let PropertyKeyData::IdentifierName(key) = ast.property_key_data(node.key(ast))
    {
        let key_name = key.name(ast);
        let value_name = value.name(ast);
        (key_name.len() == value_name.len() && ast.get_utf8(key_name) == ast.get_utf8(value_name))
            .then_some(key_name)
    } else {
        None
    };
    if shorthand {
        if matching_key.is_none() {
            node.set_shorthand(ast, false);
        }
    } else if let Some(key_name) = matching_key
        && (key_name.len() != 9 || ast.get_utf8(key_name) != "__proto__")
    {
        node.set_shorthand(ast, true);
    }
}

/// Whether a shorthand property's key still spells `name`.
fn key_is(ast: &Ast<'_>, key: PropertyKey, name: Option<AstUtf8>) -> bool {
    matches!(ast.property_key_data(key), PropertyKeyData::IdentifierName(key)
    if name.is_some_and(|name| {
        let key_name = key.name(ast);
        name.len() == key_name.len() && ast.get_utf8(name) == ast.get_utf8(key_name)
    }))
}

impl Compressor {
    /// Renames a property key whose name is mangled.
    #[inline]
    fn rename_property(&self, ast: &mut Ast<'_>, key: PropertyKey) {
        let renames = &self.candidates.property_renames;
        if !renames.is_empty() {
            renames.rename_key(ast, key);
        }
    }

    fn global(&mut self, ast: &mut Ast<'_>, node: Expr) -> Option<Expr> {
        if !self.candidates.flags.is_replaced(node.node_id()) {
            return None;
        }
        if self.candidates.this_reads.contains(node.node_id()) {
            // The function now reads `this`, so it cannot become an arrow.
            self.mark_arrow_blocked();
            let span = node.span(ast);
            return Some(ast.expr_this_expression(span));
        }
        if let Some(constant) = self.candidates.inlined.get(&node.node_id()).copied() {
            // `delete a` becomes `false`; see `exit_expr`.
            if self.deleted_reads.contains(node.node_id()) {
                return None;
            }
            let span = node.span(ast);
            let value = constant.value(ast);
            return self.value_expr(ast, span, value);
        }
        if self.deleted_globals.contains(node.node_id()) {
            return None;
        }
        let value = self.candidates.globals.get(&node.node_id())?.value(ast);
        let span = node.span(ast);
        self.value_expr(ast, span, value)
    }

    /// Records `delete` operands that must keep global/inlined reads intact.
    #[inline]
    fn enter_delete_operand(&mut self, ast: &Ast<'_>, mut argument: Expr) {
        let mut data = ast.expr_data(argument);
        while let ExprData::ParenthesizedExpression(parenthesized) = data {
            argument = parenthesized.expression(ast);
            data = ast.expr_data(argument);
        }
        let id = argument.node_id();
        if self.candidates.flags.is_replaced(id) {
            if self.candidates.globals.contains_key(&id) {
                self.deleted_globals.insert(id);
            }
            if self.candidates.inlined.contains_key(&id) {
                self.deleted_reads.insert(id);
            }
        }
        if self.options.evaluate && matches!(data, ExprData::MemberExpression(_)) {
            self.deleted_globals.insert(id);
        }
    }

    /// Returns the branch that replaces a conditional or logical expression,
    /// or the value that replaces an inlined call.
    ///
    /// In a reference position, a reference becomes `(0, a.b)`, so the call
    /// receiver stays `undefined`, `delete` still sees a value, and `typeof`
    /// still throws for an undeclared name.
    fn kept_branch(ast: &mut Ast<'_>, node: Expr, kept: Expr, reference_position: bool) -> Expr {
        if !reference_position || !dead_code::is_reference(ast, kept) {
            return kept;
        }
        unbound_value(ast, node.span(ast), kept)
    }

    /// Returns the expression that replaces a node with `data`, given the
    /// `replacement` from compression. In a `NAMING_POSITION`, an anonymous
    /// function or class that a fold or a moved function leaves, as in
    /// `const a = b ? () => 1 : 0`, becomes `(0, value)`, so it does not take
    /// the name that the source does not give it.
    ///
    /// The fold of a sequence, a conditional, or a logical expression keeps
    /// its value unnamed with all options: ECMA-262 names only an anonymous
    /// function or class that is the value itself, so `(0, function () {})`
    /// gets no name, and folding it to `function () {}` would add one. The
    /// same holds for an inlined wrapper call, such as `identity(class {})`.
    /// Other replacements are guarded only when `keep_fn_names` or
    /// `keep_class_names` keeps names.
    #[inline]
    pub(super) fn keep_unnamed(
        &mut self,
        ast: &mut Ast<'_>,
        data: ExprData,
        replacement: Expr,
        flags: booleans::Flags,
    ) -> Expr {
        if flags & NAMING_POSITION == 0 {
            return replacement;
        }
        self.keep_unnamed_slow(ast, data, replacement)
    }

    #[cold]
    #[inline(never)]
    fn keep_unnamed_slow(&mut self, ast: &mut Ast<'_>, data: ExprData, value: Expr) -> Expr {
        let folded = match data {
            ExprData::SequenceExpression(_)
            | ExprData::ConditionalExpression(_)
            | ExprData::LogicalExpression(_)
            | ExprData::MemberExpression(_) => true,
            _ => self
                .wrapped
                .contains(skip_parentheses(ast, value).node_id()),
        };
        if !crate::mangle::takes_name(
            ast,
            value,
            self.options.keep_fn_names || folded,
            self.options.keep_class_names || folded,
        ) {
            return value;
        }
        let sequence = unbound_value(ast, value.span(ast), value);
        self.unnamed.insert(sequence.node_id());
        sequence
    }

    /// Returns the value that moves into a position with `flags`: a
    /// `(0, value)` sequence from `keep_unnamed` becomes `value` where
    /// nothing gives it a name.
    pub(super) fn move_unnamed(&self, ast: &Ast<'_>, value: Expr, flags: booleans::Flags) -> Expr {
        if self.unnamed.contains(value.node_id())
            && flags & NAMING_POSITION == 0
            && let ExprData::SequenceExpression(sequence) = ast.expr_data(value)
            && let Some(id) = sequence.expressions(ast).iter().next_back()
        {
            return ast.get_node_in_sub_range(id);
        }
        value
    }

    fn conditional(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        conditional: ConditionalExpression,
        reference_position: bool,
    ) -> Option<Expr> {
        let (test, keep_test) = self.kept_test(ast, node.node_id(), conditional.test(ast))?;
        let kept = if test {
            conditional.consequent(ast)
        } else {
            conditional.alternate(ast)
        };
        if keep_test && let Some(effects) = self.test_effects(ast, conditional.test(ast)) {
            let mut items = Vec::new();
            statements::push_expressions(ast, effects, &mut items);
            statements::push_expressions(ast, kept, &mut items);
            return Some(statements::sequence(ast, &items));
        }
        Some(Self::kept_branch(ast, node, kept, reference_position))
    }

    fn logical(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        logical: LogicalExpression,
        reference_position: bool,
    ) -> Option<Expr> {
        let keep_left = if self.fast_flags & FF_HAS_BRANCHES != 0
            && let Some(&keep_left) = self.candidates.branches.get(&node.node_id())
        {
            keep_left
        } else {
            let (operator, left) = (logical.operator(ast), logical.left(ast));
            let left_data = ast.expr_data(left);
            if Self::has_unknown_truthiness(ast, left_data) {
                return None;
            }
            match Value::of_data(ast, left_data) {
                Some(value) => reduce::keeps_left(operator, value)?,
                // `b()` never runs in `a() && false && b()`.
                None if operator != LogicalOperator::NullishCoalescing
                    && Self::always_non_constant(ast, left_data)
                        == Some(operator == LogicalOperator::Or) =>
                {
                    true
                }
                None => return None,
            }
        };
        let kept = if keep_left {
            logical.left(ast)
        } else {
            logical.right(ast)
        };
        Some(Self::kept_branch(ast, node, kept, reference_position))
    }

    /// The boolean value of the test of the branch at `node`, as the
    /// analysis decided it or as the compressed test shows it.
    fn branch_test(&self, ast: &Ast<'_>, node: NodeId, test: Expr) -> Option<bool> {
        if self.fast_flags & FF_HAS_BRANCHES != 0
            && let Some(&test) = self.candidates.branches.get(&node)
        {
            return Some(test);
        }
        Value::to_boolean_of(ast, test)
    }

    /// The truthiness of the test of an `if` statement or a conditional
    /// expression at `node`, and whether the side effects of the test stay.
    fn kept_test(&self, ast: &Ast<'_>, node: NodeId, test: Expr) -> Option<(bool, bool)> {
        if !self.candidates.branches.is_empty()
            && let Some(&value) = self.candidates.branches.get(&node)
        {
            return Some((value, self.candidates.kept_tests.contains(node)));
        }
        let data = ast.expr_data(test);
        if Self::has_unknown_truthiness(ast, data) {
            return None;
        }
        if let Some(value) = Value::of_data(ast, data).and_then(Value::to_boolean) {
            return Some((value, false));
        }
        Self::always_non_constant(ast, data).map(|value| (value, true))
    }

    /// Fast gate for `Value::of_data` and [`Self::always_non_constant`]: most
    /// tests end with an operand that is not a constant.
    #[inline]
    fn has_unknown_truthiness(ast: &Ast<'_>, mut data: ExprData) -> bool {
        loop {
            let next = match data {
                ExprData::LogicalExpression(logical) => {
                    if logical.operator(ast) == LogicalOperator::NullishCoalescing {
                        return true;
                    }
                    logical.right(ast)
                }
                ExprData::UnaryExpression(unary)
                    if unary.operator(ast) == UnaryOperator::LogicalNot =>
                {
                    unary.argument(ast)
                }
                ExprData::BinaryExpression(binary) => {
                    return !Value::is_operand_data(&ast.expr_data(binary.left(ast)));
                }
                ExprData::StringLiteral(_)
                | ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::UnaryExpression(_)
                | ExprData::TemplateLiteral(_)
                | ExprData::ParenthesizedExpression(_)
                | ExprData::ConditionalExpression(_)
                | ExprData::SequenceExpression(_) => return false,
                _ => return true,
            };
            data = ast.expr_data(next);
        }
    }

    /// Fast gate for [`Self::always_truthiness_data`] when `Value::of_data`
    /// already returned no boolean value: only compound expressions, `void`,
    /// `!`, or parenthesized expressions can still have a constant truthiness.
    #[inline]
    fn always_non_constant(ast: &Ast<'_>, data: ExprData) -> Option<bool> {
        match data {
            ExprData::LogicalExpression(_)
            | ExprData::ConditionalExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::ParenthesizedExpression(_) => Self::always_truthiness_data(ast, data),
            ExprData::UnaryExpression(unary) => match unary.operator(ast) {
                UnaryOperator::Void => Some(false),
                UnaryOperator::LogicalNot => {
                    Self::always_truthiness(ast, unary.argument(ast)).map(|value| !value)
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The constant truthiness of a compressed expression, also when its value
    /// is not constant. A constant can reach a test only in the traversal, as
    /// `debug` in `(debug => { if (a() && debug) b() })(false)`; see
    /// `Reduction::truthiness`.
    #[inline]
    fn always_truthiness(ast: &Ast<'_>, expr: Expr) -> Option<bool> {
        Self::always_truthiness_data(ast, ast.expr_data(expr))
    }

    fn always_truthiness_data(ast: &Ast<'_>, data: ExprData) -> Option<bool> {
        let data = match data {
            ExprData::ParenthesizedExpression(parenthesized) => {
                skip_parentheses_data(ast, parenthesized.expression(ast)).1
            }
            data => data,
        };
        match data {
            ExprData::LogicalExpression(logical)
                if logical.operator(ast) != LogicalOperator::NullishCoalescing =>
            {
                // A left operand that decides the result has no right operand
                // anymore, so only the right operand can decide it. The
                // operands of a long chain are not visited again for each
                // operator then.
                let right = Self::always_truthiness(ast, logical.right(ast))?;
                if right == (logical.operator(ast) == LogicalOperator::Or)
                    || Self::always_truthiness(ast, logical.left(ast)) == Some(right)
                {
                    Some(right)
                } else {
                    None
                }
            }
            ExprData::ConditionalExpression(conditional) => {
                let consequent = Self::always_truthiness(ast, conditional.consequent(ast))?;
                (Self::always_truthiness(ast, conditional.alternate(ast)) == Some(consequent))
                    .then_some(consequent)
            }
            ExprData::SequenceExpression(sequence) => {
                let last = sequence.expressions(ast).last().unwrap();
                Self::always_truthiness(ast, ast.get_node_in_sub_range(last))
            }
            ExprData::UnaryExpression(unary) => match unary.operator(ast) {
                UnaryOperator::Void => Some(false),
                UnaryOperator::LogicalNot => {
                    Self::always_truthiness(ast, unary.argument(ast)).map(|value| !value)
                }
                _ => Value::of_data(ast, data)?.to_boolean(),
            },
            _ => Value::of_data(ast, data)?.to_boolean(),
        }
    }

    /// The side effects of the test of a removed branch, whose value is unused
    /// now.
    fn test_effects(&mut self, ast: &mut Ast<'_>, test: Expr) -> Option<Expr> {
        let test = self.compress_moved(ast, test, TRUTHY | UNUSED);
        if !self.options.side_effects {
            return Some(test);
        }
        self.drop_value(ast, test)
    }

    fn remove_if(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: IfStatement,
        test_expr: Expr,
        branch_start: usize,
        branch_middle: usize,
    ) -> Option<Stmt> {
        let (test, keep_test) = self.kept_test(ast, statement.node_id(), test_expr)?;
        let span = node.span(ast);
        let end = self.hoisted.len();
        let (kept, removed) = if test {
            (Some(statement.consequent(ast)), branch_middle..end)
        } else {
            (statement.alternate(ast), branch_start..branch_middle)
        };
        // The analysis removes the statements that a kept jump skips. Without
        // it, `if (test) return a; return b` becomes one `return` statement.
        if keep_test
            && !self.candidates.kept_tests.contains(statement.node_id())
            && kept.is_some_and(|kept| statements::always_jumps(ast, kept))
        {
            return None;
        }
        let hoisted = self.hoist(ast, span, removed, None, Vec::new())?;
        let effects = if keep_test {
            self.test_effects(ast, test_expr).map(|effects| {
                let effects = ast.stmt_expression_statement(effects.span(ast), effects);
                self.drop_statement_values(ast, effects).unwrap_or(effects)
            })
        } else {
            None
        };
        let prefix = hoisted.into_iter().chain(effects);
        Some(dead_code::join(ast, span, prefix, kept))
    }

    fn remove_while(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: WhileStatement,
        test_expr: Expr,
        branch_start: usize,
    ) -> Option<Stmt> {
        if self.branch_test(ast, statement.node_id(), test_expr)? {
            return None;
        }
        let span = node.span(ast);
        let removed = branch_start..self.hoisted.len();
        let hoisted = self.hoist(ast, span, removed, None, Vec::new())?;
        Some(dead_code::join(ast, span, hoisted, None))
    }

    /// Replaces a `for` loop whose test is falsy with its initializer.
    fn remove_for(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: ForStatement,
        test_expr: Expr,
        branch_start: usize,
    ) -> Option<Stmt> {
        if self.branch_test(ast, statement.node_id(), test_expr)? {
            return None;
        }
        let span = node.span(ast);
        let (init, declaration) = match statement
            .init(ast)
            .map(|init| ast.for_statement_init_data(init))
        {
            None => (None, None),
            Some(ForStatementInitData::Expr(init)) => {
                let init = may_have_side_effects(ast, init)
                    .then(|| ast.stmt_expression_statement(init.span(ast), init));
                (init, None)
            }
            Some(ForStatementInitData::VariableDeclaration(declaration))
                if declaration.kind(ast) == VariableKind::Var =>
            {
                (None, Some(declaration))
            }
            // A lexical initializer is scoped to the loop.
            Some(ForStatementInitData::VariableDeclaration(_)) => return None,
        };
        // A `var` initializer still runs; body names join its declaration.
        let prefix = declaration.map_or_else(Vec::new, |declaration| {
            declaration
                .declarators(ast)
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .collect()
        });
        let removed = branch_start..self.hoisted.len();
        let hoisted = self.hoist(ast, span, removed, declaration, prefix)?;
        Some(dead_code::join(ast, span, hoisted, init))
    }

    /// Builds a `var` statement for `prefix` and the used names that the
    /// removed `entries` declare. Returns `Some(None)` when nothing is
    /// declared, and `None` when the entries cannot be removed. With
    /// `hoist_vars`, the names in a function are declared in its body
    /// instead; see `vars::declare`.
    fn hoist(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        entries: std::ops::Range<usize>,
        exclude: Option<VariableDeclaration>,
        mut prefix: Vec<VariableDeclarator>,
    ) -> Option<Option<Stmt>> {
        let bindings =
            dead_code::hoisted_bindings(ast, &self.hoisted[entries.clone()], exclude, |binding| {
                !self.candidates.flags.is_unused(binding.node_id())
            })?;
        if let Some(Some(scope)) = self.var_scopes.last_mut() {
            self.var_names.extend(bindings);
            // The removed code can hold the declaration that the names join.
            if scope.target.is_some_and(|target| {
                self.hoisted[entries.clone()]
                    .iter()
                    .any(|entry| matches!(entry, Hoisted::Var(var) if *var == target))
                    || exclude == Some(target)
            }) {
                scope.target = None;
            }
        } else {
            prefix.extend(dead_code::declarators(ast, &bindings));
        }
        Some((!prefix.is_empty()).then(|| dead_code::var_statement(ast, span, prefix)))
    }

    /// Moves the names of a `var` declaration without initializers to the
    /// innermost function, as its statement list would, and returns whether
    /// the statement can be removed.
    fn hoist_uninitialized_decl(
        &mut self,
        ast: &Ast<'_>,
        declaration: VariableDeclaration,
    ) -> bool {
        if !self.options.join_vars {
            return false;
        }
        let Some(Some(scope)) = self.var_scopes.last() else {
            return false;
        };
        vars::uninitialized(ast, declaration, scope.target, &mut self.var_names)
    }

    /// Records a `for-in` or `for-of` loop whose head declares lexical
    /// bindings, while the innermost function is still looking for a `var`
    /// target.
    fn enter_for_left_lexical(&mut self, ast: &Ast<'_>, node: NodeId, left: ForStatementLeft) {
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && !scope.found
            && scope.lexical.is_none()
            && matches!(
                ast.for_statement_left_data(left),
                ForStatementLeftData::VariableDeclaration(declaration)
                    if declaration.kind(ast) != VariableKind::Var
            )
        {
            scope.lexical = Some(node);
        }
    }

    /// Closes a statement or `catch` clause that `Scope::lexical` holds.
    #[inline]
    fn exit_lexical(&mut self, node: NodeId) {
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && scope.lexical == Some(node)
        {
            scope.lexical = None;
        }
    }

    /// Records a `for (var a in b)` or `for (var a of b)` head whose
    /// declaration can be replaced with its name, which the function body
    /// declares; see `vars::declare`.
    fn hoist_loop_head(&mut self, ast: &Ast<'_>, node: Stmt, left: ForStatementLeft) {
        let Some(binding) = vars::loop_head(ast, left) else {
            return;
        };
        if matches!(self.var_scopes.last(), Some(Some(_))) {
            self.var_names.push(binding);
            self.var_loop_heads.push(node);
        }
    }

    fn compress_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Stmt>) -> Option<SubRange<Stmt>> {
        self.collapse_and_compress(ast, list, false)
    }

    /// Moves values into later reads of a statement list and compresses the
    /// list. With `scope_list`, the list is the body of a program or a class
    /// static block.
    fn collapse_and_compress(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
    ) -> Option<SubRange<Stmt>> {
        if is_inert_statement_list(ast, list) {
            return None;
        }
        let hoist_functions = scope_list && self.options.hoist_funs;
        self.collapse_exposed_block = false;
        let mut collapsed = self.collapse(ast, list, scope_list);
        let mut result = None;
        loop {
            let removed = self.removed_reads.borrow().len();
            let current = collapsed.or(result).unwrap_or(list);
            result = self
                .compress_statements(ast, current, hoist_functions)
                .or(collapsed)
                .or(result);
            collapsed = self.collapse_again(ast, result.unwrap_or(list), scope_list, removed);
            if collapsed.is_none() {
                return result;
            }
        }
    }

    /// Moves values into later reads of a list again when its compression
    /// removed repeated reads, as in `if (a) return a;` joined to
    /// `return a || b`: a value can then move into the remaining read; see
    /// `Collapse::pairs`. `removed` is the number of removed reads before
    /// the compression. Each round that moves a value removes a declaration
    /// or an assignment from the list, so the rounds end.
    pub(super) fn collapse_again(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
        removed: usize,
    ) -> Option<SubRange<Stmt>> {
        if self.removed_reads.borrow().len() == removed {
            return None;
        }
        self.collapse(ast, list, scope_list)
    }

    /// Moves values into later reads of a statement list; see `collapse`.
    fn collapse(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        scope_list: bool,
    ) -> Option<SubRange<Stmt>> {
        if !self.options.collapse_vars {
            return None;
        }
        self.collapse_list(ast, list, scope_list)
    }

    /// Compresses a statement list whose values have moved; see
    /// `StatementList::compress`.
    fn compress_statements(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
        hoist_functions: bool,
    ) -> Option<SubRange<Stmt>> {
        if is_inert_statement_list(ast, list) {
            return None;
        }
        let split = self.split_trailing(ast, list);
        let exposed = std::mem::take(&mut self.collapse_exposed_block) || split.is_some();
        let list = split.unwrap_or(list);
        let async_generator = self.async_generator();
        let hoist_vars = self.set_var_target();
        let this_stable = self.this_stable();
        let branches = Branches {
            booleans: self.options.booleans,
            sequences: self.options.sequences,
            flags: &self.candidates.flags,
            this_stable,
            removed_reads: &self.removed_reads,
            single_writes: &self.candidates.collapse.single_writes,
            keep_names: (self.options.keep_fn_names, self.options.keep_class_names),
        };
        let list = self.statement_list.compress(
            ast,
            &self.options,
            &branches,
            async_generator,
            list,
            hoist_functions,
            hoist_vars,
        );
        self.take_hoisted_names();
        if self.options.collapse_vars
            && let Some(list) = list
            && (exposed || self.statement_list.exposed_sequence_candidate)
        {
            self.collapse_leading_sequences(ast, list);
        }
        list.or(split)
    }

    /// Passes the target of the innermost function's `var` names to the
    /// statement list, and returns whether they move.
    fn set_var_target(&mut self) -> bool {
        match self.var_scopes.last() {
            Some(Some(scope)) => {
                self.statement_list.var_target = scope.target;
                true
            }
            _ => false,
        }
    }

    /// Whether the innermost scope of `var` declarations is a function whose
    /// `var` names move to its body.
    fn hoisting_vars(&self) -> bool {
        matches!(self.var_scopes.last(), Some(Some(_)))
    }

    /// Moves the names of `var` declarations that a statement list replaced
    /// with assignments to the innermost function.
    fn take_hoisted_names(&mut self) {
        let names = &mut self.statement_list.hoisted_names;
        if let Some(Some(scope)) = self.var_scopes.last_mut() {
            self.var_names.append(names);
            scope.target = self.statement_list.var_target;
        }
        debug_assert!(names.is_empty());
    }

    /// Compresses the statement list of a function body, a program, or a
    /// class static block, whose function declarations are initialized when
    /// the scope is entered.
    fn compress_scope_list(
        &mut self,
        ast: &mut Ast<'_>,
        list: SubRange<Stmt>,
    ) -> Option<SubRange<Stmt>> {
        self.collapse_and_compress(ast, list, true)
    }

    /// Whether the innermost open function is an async generator. An async
    /// generator awaits the value of `return a`, even `undefined`, but
    /// `return;` and the end of its body do not await, so a rewrite that
    /// adds or removes a `return` of `undefined` changes when the code after
    /// it runs.
    #[inline(always)]
    fn async_generator(&self) -> bool {
        self.function_flags & FUNCTION_ASYNC_GENERATOR != 0
    }

    /// Whether expressions in the current execution context can suspend with
    /// `await` or `yield` outside nested functions.
    #[inline(always)]
    pub(super) fn can_suspend(&self) -> bool {
        self.function_flags & FUNCTION_CAN_SUSPEND != 0
    }

    /// Whether the current code is in the block of a `try` statement with a
    /// `catch` clause, also in a nested function or static block.
    #[inline(always)]
    pub(super) fn in_try(&self) -> bool {
        self.function_flags & FUNCTION_IN_TRY != 0
    }

    /// Whether `this` is guaranteed to be initialized in the current function
    /// (false inside a derived class constructor and arrows nested in it).
    #[inline(always)]
    pub(super) fn this_stable(&self) -> bool {
        !self.derived_this
    }

    /// Compresses a block that `exit_block_statement` left to the node that
    /// holds it.
    ///
    /// An enclosing list merges the statements of a block without
    /// block-scoped declarations. If the block built its own sequences and
    /// declarator lists first, the enclosing list would copy them again, and
    /// nested blocks would copy them once for each level.
    #[inline]
    fn compress_held_block(&mut self, ast: &mut Ast<'_>, block: BlockStatement) {
        if self.options.blocks {
            let list = block.body(ast);
            if !is_inert_statement_list(ast, list)
                && !list
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
                && let Some(body) = self.compress_list(ast, list)
            {
                block.set_body(ast, body);
            }
        }
    }

    /// Compresses a block body, and replaces it with its only statement.
    fn compress_body(&mut self, ast: &mut Ast<'_>, body: Stmt) -> Stmt {
        if let NodeKindData::BlockStatement(block) = ast.kind_data(body.node_id()) {
            self.compress_held_block(ast, block);
        }
        statements::unwrap_block(ast, body)
    }

    /// Compresses the body of the loop `node` as `compress_body` does.
    fn compress_loop_body(&mut self, ast: &mut Ast<'_>, node: Stmt, body: Stmt) -> Stmt {
        if let NodeKindData::BlockStatement(block) = ast.kind_data(body.node_id()) {
            self.compress_held_loop_block(ast, node, block);
        }
        statements::unwrap_block(ast, body)
    }

    /// Compresses the block that is the body of the loop `node`. The loop
    /// tail rewrite ran before, so when an `if` that the list swapped exposed
    /// statements at its end, the rewrite runs again and the block is
    /// compressed again; see `statements::swap_exit_if`.
    fn compress_held_loop_block(&mut self, ast: &mut Ast<'_>, node: Stmt, block: BlockStatement) {
        let mut swaps = self.statement_list.swapped_exit_ifs;
        self.compress_held_block(ast, block);
        if !self.options.if_return {
            return;
        }
        for _ in 0..MAX_TAIL_ROUNDS {
            if self.statement_list.swapped_exit_ifs == swaps {
                break;
            }
            swaps = self.statement_list.swapped_exit_ifs;
            self.compress_loop_tail(ast, node);
            self.compress_held_block(ast, block);
        }
    }

    /// Enters a function, or a class static block when `function` is false.
    #[inline]
    fn enter_function_scope(&mut self, function: bool) -> usize {
        let hoisted_start = self.hoisted.len();
        let hoist_vars = self.options.join_vars || self.options.hoist_vars;
        let names_start = self.var_names.len();
        let loop_heads_start = self.var_loop_heads.len();
        self.var_scopes.push(
            (function && hoist_vars).then(|| vars::Scope::new(names_start, loop_heads_start)),
        );
        hoisted_start
    }

    #[inline]
    fn exit_function_scope(&mut self, hoisted_start: usize) {
        if self.options.dead_code {
            self.hoisted.truncate(hoisted_start);
        }
        if let Some(Some(scope)) = self.var_scopes.pop() {
            self.var_names.truncate(scope.names_start);
            self.var_loop_heads.truncate(scope.loop_heads_start);
        }
    }

    /// Runs the single-pass bottom-up compression and mangling traversal over
    /// `program`.
    fn walk_program(&mut self, ast: &mut Ast<'_>, program: Program) {
        self.nesting.push(program.node_id());
        self.walk_stmt_list(ast, program.body(ast));
        // Forward uses can precede their declarations. Patch recorded handles on
        // exit; this worklist never visits a node or walks its children again.
        for rewrite in std::mem::take(&mut self.pending_typeofs) {
            if !self.primitive_bindings.contains(rewrite.binding) {
                continue;
            }
            // A later rewrite may have negated the comparison.
            let operator = match rewrite.binary.operator(ast) {
                BinaryOperator::LessThan => BinaryOperator::StrictEqual,
                BinaryOperator::GreaterThan => BinaryOperator::StrictNotEqual,
                _ => continue,
            };
            let span = rewrite.binary.left(ast).span(ast);
            let undefined = undefined(ast, span);
            rewrite.binary.set_right(ast, undefined);
            rewrite.binary.set_left(ast, rewrite.argument);
            rewrite.binary.set_operator(ast, operator);
        }
        if self.options.directives {
            let strict = ast.source_type() == SourceType::Module;
            if let Some(directives) =
                redundant_directives(ast, program.directives(ast), program.body(ast), strict)
            {
                program.set_directives(ast, directives);
            }
        }
        if let Some(body) = self.compress_scope_list(ast, program.body(ast)) {
            program.set_body(ast, body);
        }
        self.nesting.pop();
    }

    #[inline]
    fn walk_stmt_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Stmt>) {
        for slot in list.iter() {
            let stmt = ast.get_node_in_sub_range(slot);
            if let Some(replacement) = self.walk_stmt(ast, stmt) {
                list.replace_slot(ast, slot, replacement);
            }
        }
    }

    #[inline]
    fn walk_expr_list(&mut self, ast: &mut Ast<'_>, list: SubRange<Expr>) {
        for slot in list.iter() {
            let expr = ast.get_node_in_sub_range(slot);
            if let Some(replacement) = self.traverse_expr_hot(ast, expr, 0) {
                list.replace_slot(ast, slot, replacement);
            }
        }
    }

    #[inline(never)]
    fn walk_arguments(&mut self, ast: &mut Ast<'_>, args: SubRange<Argument>) -> bool {
        let mut has_flattenable = false;
        for slot in args.iter() {
            let arg = ast.get_node_in_sub_range(slot);
            match ast.argument_data(arg) {
                ArgumentData::Expr(expr) => {
                    if let Some(replacement) = self.traverse_expr_hot(ast, expr, 0) {
                        args.replace_slot(ast, slot, Argument::Expr(replacement));
                    }
                }
                ArgumentData::SpreadElement(spread) => {
                    if self.walk_spread_argument(ast, spread) {
                        has_flattenable = true;
                    }
                }
            }
        }
        has_flattenable
    }

    #[cold]
    #[inline(never)]
    fn walk_spread_argument(&mut self, ast: &mut Ast<'_>, spread: SpreadElement) -> bool {
        let expr = spread.argument(ast);
        if let Some(replacement) = self.traverse_expr_hot(ast, expr, 0) {
            spread.set_argument(ast, replacement);
        }
        self.options.evaluate
            && self.options.pristine_globals
            && !self.candidates.array_prototype_used
            && is_dense_array_literal(ast, spread.argument(ast))
    }

    #[cold]
    #[inline(never)]
    fn walk_decorators(&mut self, ast: &mut Ast<'_>, decorators: SubRange<Decorator>) {
        for slot in decorators.iter() {
            let decorator = ast.get_node_in_sub_range(slot);
            let expr = decorator.expression(ast);
            if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                decorator.set_expression(ast, replacement);
            }
        }
    }

    #[inline(never)]
    fn walk_stmt(&mut self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        // Code after a jump never runs; the analysis counts its reads as
        // removed.
        if self.fast_flags & FF_HAS_UNREACHABLE != 0
            && self.candidates.unreachable.contains(node.node_id())
        {
            return self.walk_unreachable_stmt(ast, node);
        }
        match ast.kind_data(node.node_id()) {
            NodeKindData::ExpressionStatement(statement) => self.walk_expr_stmt(ast, statement),
            NodeKindData::VariableDeclaration(decl) => self.walk_var_decl_stmt(ast, decl),
            NodeKindData::IfStatement(statement) => self.walk_if_stmt(ast, statement),
            NodeKindData::ReturnStatement(statement) => self.walk_return_stmt(ast, statement),
            NodeKindData::Function(function) => self.walk_function_stmt(ast, function),
            NodeKindData::ForStatement(statement) => self.walk_for_stmt(ast, node, statement),
            NodeKindData::WhileStatement(statement) => self.walk_while_stmt(ast, node, statement),
            NodeKindData::DoWhileStatement(statement) => {
                self.walk_do_while_stmt(ast, node, statement)
            }
            NodeKindData::SwitchStatement(statement) => self.walk_switch_stmt(ast, node, statement),
            NodeKindData::TryStatement(statement) => self.walk_try_stmt(ast, node, statement),
            _ => self.walk_other_stmt(ast, node),
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_unreachable_stmt(&self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        self.candidates
            .unreachable
            .contains(node.node_id())
            .then(|| Stmt::EmptyStatement(ast.empty_statement(node.span(ast))))
    }

    #[cold]
    #[inline(never)]
    fn drop_expr_stmt_values(
        &self,
        ast: &mut Ast<'_>,
        statement: ExpressionStatement,
    ) -> Option<Stmt> {
        self.drop_statement_values(ast, Stmt::ExpressionStatement(statement))
    }

    #[inline(never)]
    fn walk_expr_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        statement: ExpressionStatement,
    ) -> Option<Stmt> {
        let mut expr = statement.expression(ast);
        let mut expr_data = ast.expr_data(expr);
        let ctx = if self.fast_flags & FF_OPT_TRUTHY_CTX != 0 {
            TRUTHY | UNUSED
        } else {
            0
        };
        let replacement = match expr_data {
            ExprData::CallExpression(call) => self.walk_call_expr(ast, call, ctx),
            ExprData::AssignmentExpression(assign) => {
                Some(self.walk_assignment_expr(ast, assign, ctx)?)
            }
            _ => self.traverse_expr_data_hot(ast, expr, expr_data, ctx),
        };
        if let Some(replacement) = replacement {
            statement.set_expression(ast, replacement);
            expr = replacement;
            expr_data = ast.expr_data(expr);
        }
        if self.fast_flags & FF_OPT_DROP_STMT_VALUES != 0
            && !match expr_data {
                ExprData::AssignmentExpression(_)
                | ExprData::UpdateExpression(_)
                | ExprData::AwaitExpression(_)
                | ExprData::YieldExpression(_)
                | ExprData::TaggedTemplateExpression(_)
                | ExprData::ChainExpression(_)
                | ExprData::ThisExpression(_)
                | ExprData::Super(_)
                | ExprData::ImportExpression(_) => true,
                ExprData::MemberExpression(_) => self.listed_literal(ast, expr).is_none(),
                ExprData::CallExpression(call) => {
                    !call.pure(ast)
                        && self.fast_flags & (FF_HAS_PURE_COMMENTS | FF_HAS_PURE_FUNCS) == 0
                        && !matches!(
                            ast.expr_data(call.callee(ast)),
                            ExprData::Function(_) | ExprData::ParenthesizedExpression(_)
                        )
                        && self.listed_literal(ast, expr).is_none()
                }
                ExprData::NewExpression(new) => {
                    !new.pure(ast)
                        && self.fast_flags & FF_HAS_PURE_COMMENTS == 0
                        && !self.creates_empty_collection(ast, new)
                }
                _ => false,
            }
        {
            return self.drop_expr_stmt_values(ast, statement);
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn compress_return_undefined(
        ast: &mut Ast<'_>,
        statement: ReturnStatement,
        arg: Expr,
    ) -> Option<Stmt> {
        conditionals::return_undefined(ast, Stmt::ReturnStatement(statement), statement, arg)
    }

    #[inline(never)]
    fn walk_return_stmt(&mut self, ast: &mut Ast<'_>, statement: ReturnStatement) -> Option<Stmt> {
        let arg = statement.argument(ast)?;
        let arg_data = ast.expr_data(arg);
        match arg_data {
            ExprData::IdentifierReference(_)
                if self.arrow_track != ARROW_TRACK_CLEAN
                    && !self.ident_action_contains(arg.node_id()) =>
            {
                return None;
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::PrivateIdentifier(_) => return None,
            ExprData::ThisExpression(_) | ExprData::Super(_) => {
                self.mark_arrow_blocked();
                return None;
            }
            ExprData::MemberExpression(member)
                if self.fast_flags & (FF_HAS_REPLACED_MEMBERS | FF_HAS_PROPERTY_RENAMES) == 0
                    && !member.computed(ast) =>
            {
                let obj = member.object(ast);
                match ast.expr_data(obj) {
                    ExprData::IdentifierReference(_)
                        if self.arrow_track != ARROW_TRACK_CLEAN
                            && !self.ident_action_contains(obj.node_id()) =>
                    {
                        return None;
                    }
                    ExprData::ThisExpression(_) | ExprData::Super(_) => {
                        self.mark_arrow_blocked();
                        return None;
                    }
                    ExprData::NumericLiteral(_)
                    | ExprData::BigIntLiteral(_)
                    | ExprData::NullLiteral(_)
                    | ExprData::RegExpLiteral(_)
                    | ExprData::PrivateIdentifier(_) => return None,
                    _ => {}
                }
            }
            _ => {}
        }
        self.walk_return_stmt_slow(ast, statement, arg, arg_data)
    }

    #[inline(never)]
    fn walk_return_stmt_slow(
        &mut self,
        ast: &mut Ast<'_>,
        statement: ReturnStatement,
        mut arg: Expr,
        mut arg_data: ExprData,
    ) -> Option<Stmt> {
        if let Some(replacement) = self.traverse_expr_data_hot(ast, arg, arg_data, 0) {
            statement.set_argument(ast, Some(replacement));
            arg = replacement;
            arg_data = ast.expr_data(arg);
        }
        if self.fast_flags & FF_OPT_IF_RETURN != 0
            && !self.async_generator()
            && matches!(
                arg_data,
                ExprData::UnaryExpression(_)
                    | ExprData::SequenceExpression(_)
                    | ExprData::ParenthesizedExpression(_)
            )
        {
            return Self::compress_return_undefined(ast, statement, arg);
        }
        None
    }

    #[inline(never)]
    fn walk_function_stmt(&mut self, ast: &mut Ast<'_>, function: Function) -> Option<Stmt> {
        // A moved function may have lost its name already.
        if self
            .candidates
            .moved
            .is_moved_declaration(function.node_id())
            || function
                .id(ast)
                .is_some_and(|binding| self.candidates.flags.is_removed_function(binding.node_id()))
        {
            return Some(ast.stmt_empty_statement(function.span(ast)));
        }
        self.walk_function(ast, function);
        None
    }

    #[inline(never)]
    fn walk_other_stmt(&mut self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        match ast.kind_data(node.node_id()) {
            NodeKindData::BlockStatement(block) => {
                self.walk_block_statement(ast, block);
                None
            }
            NodeKindData::BreakStatement(_)
            | NodeKindData::ContinueStatement(_)
            | NodeKindData::EmptyStatement(_)
            | NodeKindData::ImportDeclaration(_)
            | NodeKindData::ExportAllDeclaration(_)
            | NodeKindData::TsNamespaceExportDeclaration(_)
            | NodeKindData::TsTypeAliasDeclaration(_)
            | NodeKindData::TsInterfaceDeclaration(_)
            | NodeKindData::TsGlobalDeclaration(_)
            | NodeKindData::TsImportEqualsDeclaration(_) => None,
            NodeKindData::ForInStatement(statement) => self.walk_for_in_stmt(ast, node, statement),
            NodeKindData::ForOfStatement(statement) => self.walk_for_of_stmt(ast, node, statement),
            NodeKindData::ThrowStatement(statement) => {
                let arg = statement.argument(ast);
                if let Some(replacement) = self.traverse_expr_hot(ast, arg, 0) {
                    statement.set_argument(ast, replacement);
                }
                None
            }
            NodeKindData::Class(class) => {
                self.walk_class(ast, class);
                self.extract_class(ast, node, class)
                    .map(|replacement| self.finish_extracted_stmt(ast, replacement))
            }
            NodeKindData::LabeledStatement(statement) => {
                self.walk_labeled_stmt(ast, statement);
                None
            }
            NodeKindData::WithStatement(statement) => {
                self.walk_with_stmt(ast, statement);
                None
            }
            NodeKindData::DebuggerStatement(_) => self
                .options
                .drop_debugger
                .then(|| ast.stmt_empty_statement(node.span(ast))),
            NodeKindData::ExportNamedDeclaration(export) => {
                self.walk_export_named_decl(ast, export);
                None
            }
            NodeKindData::ExportDefaultDeclaration(export) => {
                self.walk_export_default_decl(ast, export);
                None
            }
            NodeKindData::TsExportAssignment(export) => {
                let expr = export.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                    export.set_expression(ast, replacement);
                }
                None
            }
            NodeKindData::TsFunction(_)
            | NodeKindData::TsEnumDeclaration(_)
            | NodeKindData::TsModuleDeclaration(_) => {
                self.walk_ts_stmt(ast, node);
                None
            }
            _ => {
                self.mark_arrow_blocked();
                None
            }
        }
    }

    #[inline(never)]
    fn walk_var_decl_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        var_decl: VariableDeclaration,
    ) -> Option<Stmt> {
        let node = Stmt::Declaration(Decl::VariableDeclaration(var_decl));
        let mut kind = var_decl.kind(ast);
        let original = var_decl.declarators(ast);
        if original.len() == 1
            && matches!(
                kind,
                VariableKind::Var | VariableKind::Let | VariableKind::Const
            )
        {
            let is_var = kind == VariableKind::Var;
            let declarator = ast.get_node_in_sub_range(original.first().unwrap());
            let id = declarator.id(ast);
            let binding_ident = match ast.kind_data(id.node_id()) {
                NodeKindData::BindingIdentifier(binding) => Some(binding),
                _ => None,
            };
            let binding_id = binding_ident.map(BindingIdentifier::node_id);
            let init = declarator.init(ast);
            let binding_bits = binding_id.map_or(0, |binding| self.candidates.flags.raw(binding));
            let (is_removable, is_extractable) = if binding_id.is_some() {
                if binding_bits & BIND_CONSTANT != 0 {
                    (true, false)
                } else if binding_bits & BIND_UNUSED != 0 {
                    if self.unused_declarator_is_removable(ast, declarator) {
                        (true, false)
                    } else {
                        let extractable = init.is_some_and(|init| {
                            !crate::mangle::takes_name(
                                ast,
                                init,
                                self.options.keep_fn_names,
                                self.options.keep_class_names,
                            )
                        });
                        (false, extractable)
                    }
                } else {
                    (false, false)
                }
            } else {
                (false, false)
            };
            if is_var
                && !is_removable
                && !is_extractable
                && !var_decl.declare(ast)
                && let Some(Some(scope)) = self.var_scopes.last_mut()
                && scope.target.is_none()
                && !scope.found
                && scope.lexical.is_none()
            {
                scope.target = Some(var_decl);
                scope.found = true;
            }
            if is_var
                && self.fast_flags & FF_HAS_TYPEOFS != 0
                && let Some(binding) = binding_id
                && self.candidates.typeofs.tracks_binding(binding)
                && init.is_none_or(|expr| Value::of(ast, expr).is_some())
            {
                self.primitive_bindings.insert(binding);
            }
            if is_removable {
                // Keep a barrier against turning a following string into a directive.
                let span = node.span(ast);
                return Some(Stmt::EmptyStatement(ast.empty_statement(span)));
            }
            if is_var {
                if self.fast_flags & FF_OPT_DEAD_CODE != 0 {
                    self.hoisted.push(Hoisted::Var(var_decl));
                }
            } else if kind == VariableKind::Const
                && self.fast_flags & FF_OPT_CONST_TO_LET != 0
                && !var_decl.declare(ast)
            {
                if binding_id.is_some() {
                    if binding_bits & BIND_KEPT_CONST == 0 {
                        var_decl.set_kind(ast, VariableKind::Let);
                        kind = VariableKind::Let;
                    }
                } else {
                    declarations::const_to_let(
                        ast,
                        var_decl,
                        &self.candidates.flags,
                        &mut self.bindings,
                    );
                    kind = var_decl.kind(ast);
                }
            }
            if let Some(binding) = binding_ident {
                self.note_arrow_binding(ast, binding);
            } else if let Some(replacement) = self.walk_binding_pattern(ast, id) {
                declarator.set_id(ast, replacement);
            }
            if let Some(mut init) = init {
                let init_ctx = if is_extractable {
                    UNUSED
                } else {
                    NAMING_POSITION
                };
                if let Some(replacement) = self.traverse_expr_hot(ast, init, init_ctx) {
                    declarator.set_init(ast, Some(replacement));
                    init = replacement;
                }
                if is_extractable {
                    return Some(self.finish_extractable_single_var(ast, node, init));
                }
                if kind == VariableKind::Let
                    && self.fast_flags & FF_OPT_SIDE_EFFECTS != 0
                    && binding_id.is_some()
                    && Value::is_undefined(ast, init)
                {
                    declarator.set_init(ast, None);
                }
            }
            return None;
        }
        self.walk_var_decl_stmt_multi(ast, node, var_decl, kind, original)
    }

    #[cold]
    #[inline(never)]
    fn finish_extractable_single_var(&mut self, ast: &mut Ast<'_>, node: Stmt, init: Expr) -> Stmt {
        let kept_effect = if self.options.side_effects {
            self.drop_value(ast, init)
        } else {
            Some(init)
        };
        let span = node.span(ast);
        let replacement = match kept_effect {
            None => ast.stmt_empty_statement(span),
            Some(expr) => ast.stmt_expression_statement(span, expr),
        };
        self.finish_extracted_stmt(ast, replacement)
    }

    #[inline(never)]
    fn walk_var_decl_stmt_multi(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        var_decl: VariableDeclaration,
        kind: VariableKind,
        original: SubRange<VariableDeclarator>,
    ) -> Option<Stmt> {
        if let Some(empty) =
            self.enter_var_declaration_stmt_multi(ast, node, var_decl, kind, original)
        {
            return Some(empty);
        }
        self.walk_variable_declaration(ast, var_decl);
        if self.extracted_len == 0 && self.trailing.is_empty() {
            return None;
        }
        self.extract_unused_var(ast, node, var_decl)
            .map(|replacement| self.finish_extracted_stmt(ast, replacement))
    }

    #[inline(never)]
    fn walk_if_stmt(&mut self, ast: &mut Ast<'_>, statement: IfStatement) -> Option<Stmt> {
        let node = Stmt::IfStatement(statement);
        if self.fast_flags & FF_HAS_NULLISH_REWRITES != 0
            && let Some(replacement) = self.try_nullish_if_rewrite(ast, node)
        {
            return Some(replacement);
        }
        let branch_start = self.hoisted.len();
        let mut test = statement.test(ast);
        let mut test_data = ast.expr_data(test);
        let test_ctx = if self.fast_flags & FF_OPT_TRUTHY_CTX != 0 {
            TRUTHY
        } else {
            0
        };
        if let Some(replacement) = self.traverse_expr_data_hot(ast, test, test_data, test_ctx) {
            statement.set_test(ast, replacement);
            test = replacement;
            test_data = ast.expr_data(test);
        }
        let mut consequent = statement.consequent(ast);
        if let Some(replacement) = self.walk_stmt(ast, consequent) {
            statement.set_consequent(ast, replacement);
            consequent = replacement;
        }
        let branch_middle = self.hoisted.len();
        let mut alternate = statement.alternate(ast);
        if let Some(alt) = alternate
            && let Some(replacement) = self.walk_stmt(ast, alt)
        {
            statement.set_alternate(ast, Some(replacement));
            alternate = Some(replacement);
        }
        if self.fast_flags & FF_OPT_DEAD_CODE != 0
            && (self.fast_flags & FF_HAS_BRANCHES != 0
                || !Self::has_unknown_truthiness(ast, test_data))
            && let Some(replacement) =
                self.remove_if(ast, node, statement, test, branch_start, branch_middle)
        {
            return Some(replacement);
        }
        if self.fast_flags & FF_OPT_BLOCKS != 0 {
            if let NodeKindData::BlockStatement(block) = ast.kind_data(consequent.node_id()) {
                self.compress_held_block(ast, block);
            }
            if let Some(alt) = alternate
                && let NodeKindData::BlockStatement(block) = ast.kind_data(alt.node_id())
            {
                self.compress_held_block(ast, block);
            }
            statements::unwrap_if(ast, statement);
        }
        if self.fast_flags & FF_OPT_CONDITIONALS != 0
            && let Some(replacement) = self.compress_if_stmt(ast, node, statement)
        {
            let replacement = if self.fast_flags & FF_OPT_DROP_STMT_VALUES != 0
                && matches!(
                    ast.kind_data(replacement.node_id()),
                    NodeKindData::ExpressionStatement(_)
                ) {
                self.drop_compressed_statement_values::<true>(ast, replacement)
                    .unwrap_or(replacement)
            } else {
                replacement
            };
            return Some(replacement);
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn try_nullish_if_rewrite(&mut self, ast: &mut Ast<'_>, node: Stmt) -> Option<Stmt> {
        let rewrite = self.candidates.nullish_rewrites.remove(&node.node_id())?;
        let span = node.span(ast);
        let value = rewrite.apply(ast, span);
        let replacement = ast.stmt_return_statement(span, Some(value));
        Some(self.walk_stmt(ast, replacement).unwrap_or(replacement))
    }

    #[inline(never)]
    fn walk_for_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: ForStatement,
    ) -> Option<Stmt> {
        let branch_start = self.hoisted.len();
        let mark_contexts = self.options.booleans || self.options.conditionals;
        let unused_ctx = if mark_contexts { TRUTHY | UNUSED } else { 0 };
        let truthy_ctx = if mark_contexts { TRUTHY } else { 0 };
        if let Some(init) = statement.init(ast) {
            match ast.for_statement_init_data(init) {
                ForStatementInitData::Expr(expr) => {
                    if let Some(replacement) = self.traverse_expr(ast, expr, unused_ctx) {
                        statement.set_init(ast, Some(ForStatementInit::Expr(replacement)));
                    }
                }
                ForStatementInitData::VariableDeclaration(declaration) => {
                    if let Some(Some(scope)) = self.var_scopes.last_mut()
                        && !scope.found
                        && scope.target.is_none()
                        && scope.lexical.is_none()
                    {
                        let kind = declaration.kind(ast);
                        if kind == VariableKind::Var {
                            if !declaration.declare(ast) {
                                scope.target = Some(declaration);
                                scope.found = true;
                            }
                        } else {
                            scope.lexical = Some(node.node_id());
                        }
                    }
                    self.walk_variable_declaration(ast, declaration);
                }
            }
        }
        let mut test = statement.test(ast);
        if let Some(t) = test
            && let Some(replacement) = self.traverse_expr(ast, t, truthy_ctx)
        {
            statement.set_test(ast, Some(replacement));
            test = Some(replacement);
        }
        if let Some(update) = statement.update(ast)
            && let Some(replacement) = self.traverse_expr(ast, update, unused_ctx)
        {
            statement.set_update(ast, Some(replacement));
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        self.exit_lexical(node.node_id());
        if self.options.dead_code
            && let Some(test_expr) = test
            && let Some(replacement) =
                self.remove_for(ast, node, statement, test_expr, branch_start)
        {
            return Some(replacement);
        }
        if self.options.side_effects
            && let Some(replacement) = self.drop_statement_values(ast, node)
        {
            return Some(replacement);
        }
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.blocks {
            let body = self.compress_loop_body(ast, node, statement.body(ast));
            statement.set_body(ast, body);
        }
        if self.options.loops {
            return self.compress_loop(ast, node);
        }
        None
    }

    #[inline(never)]
    fn walk_while_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: WhileStatement,
    ) -> Option<Stmt> {
        let branch_start = self.hoisted.len();
        let mut test = statement.test(ast);
        let test_ctx = if self.options.booleans || self.options.conditionals {
            TRUTHY
        } else {
            0
        };
        if let Some(replacement) = self.traverse_expr_hot(ast, test, test_ctx) {
            statement.set_test(ast, replacement);
            test = replacement;
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        if self.options.dead_code
            && let Some(replacement) = self.remove_while(ast, node, statement, test, branch_start)
        {
            return Some(replacement);
        }
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.blocks {
            let body = self.compress_loop_body(ast, node, statement.body(ast));
            statement.set_body(ast, body);
        }
        if self.options.loops {
            return self.compress_loop(ast, node);
        }
        None
    }

    #[inline(never)]
    fn walk_do_while_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: DoWhileStatement,
    ) -> Option<Stmt> {
        let test = statement.test(ast);
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        let test_ctx = if self.options.booleans || self.options.conditionals {
            TRUTHY
        } else {
            0
        };
        if let Some(replacement) = self.traverse_expr(ast, test, test_ctx) {
            statement.set_test(ast, replacement);
        }
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        // `do{a()}while(x)` is not longer than `do a();while(x)`, and
        // some engines misparse a `do` body without braces.
        if self.options.blocks
            && let NodeKindData::BlockStatement(block) =
                ast.kind_data(statement.body(ast).node_id())
        {
            self.compress_held_loop_block(ast, node, block);
        }
        if self.options.loops {
            return self.compress_loop(ast, node);
        }
        None
    }

    #[inline(never)]
    fn walk_for_in_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: ForInStatement,
    ) -> Option<Stmt> {
        let left = statement.left(ast);
        self.enter_for_left_lexical(ast, node.node_id(), left);
        self.walk_for_left(ast, left);
        let right = statement.right(ast);
        if let Some(replacement) = self.traverse_expr(ast, right, 0) {
            statement.set_right(ast, replacement);
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        self.exit_lexical(node.node_id());
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.hoist_vars && self.hoisting_vars() {
            self.hoist_loop_head(ast, node, statement.left(ast));
        }
        if self.options.blocks {
            let body = self.compress_loop_body(ast, node, statement.body(ast));
            statement.set_body(ast, body);
        }
        None
    }

    #[inline(never)]
    fn walk_for_of_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: ForOfStatement,
    ) -> Option<Stmt> {
        let left = statement.left(ast);
        self.enter_for_left_lexical(ast, node.node_id(), left);
        self.walk_for_left(ast, left);
        let right = statement.right(ast);
        if let Some(replacement) = self.traverse_expr(ast, right, 0) {
            statement.set_right(ast, replacement);
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        self.exit_lexical(node.node_id());
        if self.options.if_return {
            self.compress_loop_tail(ast, node);
        }
        if self.options.hoist_vars && self.hoisting_vars() {
            self.hoist_loop_head(ast, node, statement.left(ast));
        }
        if self.options.blocks {
            let body = self.compress_loop_body(ast, node, statement.body(ast));
            statement.set_body(ast, body);
        }
        None
    }

    #[inline]
    fn walk_for_left(&mut self, ast: &mut Ast<'_>, left: ForStatementLeft) {
        match ast.for_statement_left_data(left) {
            ForStatementLeftData::VariableDeclaration(decl) => {
                self.walk_variable_declaration(ast, decl);
            }
            ForStatementLeftData::AssignmentTarget(target) => {
                self.walk_assignment_target(ast, target);
            }
        }
    }

    #[inline(never)]
    fn walk_switch_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: SwitchStatement,
    ) -> Option<Stmt> {
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && !scope.found
            && scope.lexical.is_none()
            && statement.cases(ast).iter().any(|id| {
                let case = ast.get_node_in_sub_range(id);
                case.consequent(ast)
                    .iter()
                    .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
            })
        {
            scope.lexical = Some(node.node_id());
        }
        let discriminant = statement.discriminant(ast);
        if let Some(replacement) = self.traverse_expr(ast, discriminant, 0) {
            statement.set_discriminant(ast, replacement);
        }
        for slot in statement.cases(ast).iter() {
            let case = ast.get_node_in_sub_range(slot);
            if let Some(test) = case.test(ast)
                && let Some(replacement) = self.traverse_expr(ast, test, 0)
            {
                case.set_test(ast, Some(replacement));
            }
            let consequent = case.consequent(ast);
            self.walk_stmt_list(ast, consequent);
            if let Some(consequent) = self.compress_list(ast, consequent) {
                case.set_consequent(ast, consequent);
            }
        }
        self.exit_lexical(node.node_id());
        loop {
            let mut changed = false;
            if self.options.if_return {
                changed |= tails::trim_switch_break(ast, node);
            }
            if self.options.dead_code || self.options.if_return {
                changed |= tails::trim_trailing_empty_cases(
                    ast,
                    statement,
                    &self.candidates.flags,
                    &mut self.removed_reads.borrow_mut(),
                );
            }
            if !changed {
                break;
            }
        }
        if self.options.if_return
            && tails::merge_switch_cases(
                ast,
                node,
                &self.candidates.flags,
                &mut self.removed_reads.borrow_mut(),
            )
        {
            tails::trim_trailing_empty_cases(
                ast,
                statement,
                &self.candidates.flags,
                &mut self.removed_reads.borrow_mut(),
            );
        }
        self.simplify_switch(ast, node, statement)
    }

    #[inline(never)]
    fn walk_try_stmt(
        &mut self,
        ast: &mut Ast<'_>,
        node: Stmt,
        statement: TryStatement,
    ) -> Option<Stmt> {
        let block = statement.block(ast);
        let prev_function_flags = self.function_flags;
        let block_flags = if statement.handler(ast).is_some() {
            prev_function_flags | FUNCTION_IN_TRY
        } else {
            prev_function_flags
        };
        self.function_flags = block_flags;
        self.walk_block_statement(ast, block);
        self.function_flags = prev_function_flags;
        if let Some(handler) = statement.handler(ast) {
            // `catch (a) {}` becomes `catch {}` when `a` is unused. A pattern
            // can run code, so it is kept.
            if let Some(param) = handler.param(ast)
                && let BindingPatternData::BindingIdentifier(binding) =
                    ast.binding_pattern_data(param)
                && self
                    .candidates
                    .flags
                    .is_unused_catch_param(binding.node_id())
            {
                handler.set_param(ast, None);
            }
            if let Some(Some(scope)) = self.var_scopes.last_mut()
                && !scope.found
                && scope.lexical.is_none()
                && handler.param(ast).is_some()
            {
                scope.lexical = Some(handler.node_id());
            }
            if let Some(param) = handler.param(ast) {
                self.walk_binding_pattern(ast, param);
            }
            self.walk_block_statement(ast, handler.body(ast));
            self.exit_lexical(handler.node_id());
        }
        if let Some(finalizer) = statement.finalizer(ast) {
            self.walk_block_statement(ast, finalizer);
        }
        if self.options.blocks {
            self.function_flags = block_flags;
            self.compress_held_block(ast, block);
            self.function_flags = prev_function_flags;
            if let Some(handler) = statement.handler(ast) {
                self.compress_held_block(ast, handler.body(ast));
            }
            if let Some(finalizer) = statement.finalizer(ast) {
                self.compress_held_block(ast, finalizer);
            }
        }
        self.simplify_try(ast, node.span(ast), statement)
    }

    #[inline(never)]
    fn walk_labeled_stmt(&mut self, ast: &mut Ast<'_>, statement: LabeledStatement) {
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
    }

    #[inline(never)]
    fn walk_with_stmt(&mut self, ast: &mut Ast<'_>, statement: WithStatement) {
        let object = statement.object(ast);
        if let Some(replacement) = self.traverse_expr(ast, object, 0) {
            statement.set_object(ast, replacement);
        }
        let body = statement.body(ast);
        if let Some(replacement) = self.walk_stmt(ast, body) {
            statement.set_body(ast, replacement);
        }
        if self.options.blocks {
            let body = self.compress_body(ast, statement.body(ast));
            statement.set_body(ast, body);
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_export_named_decl(&mut self, ast: &mut Ast<'_>, export: ExportNamedDeclaration) {
        self.mark_arrow_blocked();
        if let Some(decl) = export.declaration(ast) {
            self.walk_decl(ast, decl);
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_export_default_decl(&mut self, ast: &mut Ast<'_>, export: ExportDefaultDeclaration) {
        self.mark_arrow_blocked();
        match ast.export_default_declaration_kind_data(export.declaration(ast)) {
            ExportDefaultDeclarationKindData::Expr(value) => {
                if let Some(replacement) = self.traverse_expr(ast, value, NAMING_POSITION) {
                    export.set_declaration(ast, ExportDefaultDeclarationKind::Expr(replacement));
                }
            }
            ExportDefaultDeclarationKindData::Function(function) => {
                self.walk_function(ast, function);
            }
            ExportDefaultDeclarationKindData::Class(class) => {
                self.walk_class(ast, class);
            }
            ExportDefaultDeclarationKindData::TsFunction(ts_fn) => {
                self.walk_ts_function(ast, ts_fn);
            }
            ExportDefaultDeclarationKindData::TsInterfaceDeclaration(_) => {}
        }
    }

    fn walk_decl(&mut self, ast: &mut Ast<'_>, declaration: Decl) {
        match ast.decl_data(declaration) {
            DeclData::VariableDeclaration(decl) => self.walk_variable_declaration(ast, decl),
            DeclData::Function(function) => self.walk_function(ast, function),
            DeclData::Class(class) => self.walk_class(ast, class),
            _ => self.walk_ts_decl(ast, declaration),
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_stmt(&mut self, ast: &mut Ast<'_>, node: Stmt) {
        self.mark_arrow_blocked();
        match ast.kind_data(node.node_id()) {
            NodeKindData::TsFunction(ts_fn) => self.walk_ts_function(ast, ts_fn),
            NodeKindData::TsEnumDeclaration(ts_enum) => {
                for slot in ts_enum.body(ast).members(ast).iter() {
                    let member = ast.get_node_in_sub_range(slot);
                    if let TsEnumMemberNameData::TemplateLiteral(template) =
                        ast.ts_enum_member_name_data(member.id(ast))
                    {
                        self.walk_expr_list(ast, template.expressions(ast));
                    }
                    if let Some(init) = member.initializer(ast)
                        && let Some(replacement) = self.traverse_expr(ast, init, 0)
                    {
                        member.set_initializer(ast, Some(replacement));
                    }
                }
            }
            NodeKindData::TsModuleDeclaration(module) => {
                self.walk_ts_module_declaration(ast, module);
            }
            _ => {}
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_decl(&mut self, ast: &mut Ast<'_>, declaration: Decl) {
        self.walk_ts_stmt(ast, Stmt::Declaration(declaration));
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_function(&mut self, ast: &mut Ast<'_>, ts_fn: TsFunction) {
        self.walk_formal_parameters(ast, ts_fn.params(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_ts_module_declaration(&mut self, ast: &mut Ast<'_>, module: TsModuleDeclaration) {
        if let Some(body) = module.body(ast) {
            match ast.ts_module_body_data(body) {
                TsModuleBodyData::TsModuleBlock(block) => self.walk_stmt_list(ast, block.body(ast)),
                TsModuleBodyData::TsModuleDeclaration(nested) => {
                    self.walk_ts_module_declaration(ast, nested);
                }
            }
        }
    }

    fn walk_block_statement(&mut self, ast: &mut Ast<'_>, block: BlockStatement) {
        let body = block.body(ast);
        if body.is_empty() {
            return;
        }
        let mut entered_lexical = false;
        let mut pre_checked = false;
        if let Some(Some(scope)) = self.var_scopes.last_mut()
            && !scope.found
            && scope.lexical.is_none()
        {
            pre_checked = true;
            if body
                .iter()
                .any(|id| dead_code::is_lexical(ast, ast.get_node_in_sub_range(id)))
            {
                scope.lexical = Some(block.node_id());
                entered_lexical = true;
            }
        }
        let check_lexical = self.fast_flags & FF_OPT_BLOCKS != 0;
        let mut has_lexical = false;
        for slot in body.iter() {
            let stmt = ast.get_node_in_sub_range(slot);
            if let Some(replacement) = self.walk_stmt(ast, stmt) {
                body.replace_slot(ast, slot, replacement);
                if check_lexical && !has_lexical && dead_code::is_lexical(ast, replacement) {
                    has_lexical = true;
                }
            } else if check_lexical && !has_lexical {
                if !pre_checked || entered_lexical {
                    if dead_code::is_lexical(ast, stmt) {
                        has_lexical = true;
                    }
                } else if let NodeKindData::LabeledStatement(labeled) =
                    ast.kind_data(stmt.node_id())
                    && dead_code::is_lexical(ast, labeled.body(ast))
                {
                    has_lexical = true;
                }
            }
        }
        if entered_lexical {
            self.exit_lexical(block.node_id());
        }
        // A block without block-scoped declarations is compressed by the
        // node that holds it; see `compress_held_block`.
        if (!check_lexical || has_lexical)
            && let Some(body) = self.compress_list(ast, body)
        {
            block.set_body(ast, body);
        }
    }

    fn walk_function_body(&mut self, ast: &mut Ast<'_>, node: FunctionBody) {
        let mut body = node.body(ast);
        if !body.is_empty() {
            self.walk_stmt_list(ast, body);
        }
        if self.options.directives {
            let directives = node.directives(ast);
            if !directives.is_empty() {
                let strict = self.candidates.flags.is_strict_body(node.node_id());
                if let Some(directives) = redundant_directives(ast, directives, body, strict) {
                    node.set_directives(ast, directives);
                }
            }
        }
        if body.is_empty() {
            return;
        }
        // Values move first: the tail rewrite depends on the statements that
        // remain.
        self.collapse_exposed_block = false;
        if let Some(new_body) = self.collapse(ast, body, true) {
            node.set_body(ast, new_body);
            body = new_body;
        }
        let mut removed = self.removed_reads.borrow().len();
        let swaps = self.statement_list.swapped_exit_ifs;
        if self.options.if_return
            && let Some(new_body) = self.compress_tail(ast, body, tails::Jump::Return)
        {
            node.set_body(ast, new_body);
            body = new_body;
            self.collapse_exposed_block = true;
        }
        body = self.compress_function_statements(ast, node, body);
        if self.options.if_return {
            body = self.compress_swapped_tail(ast, node, body, swaps);
        }
        while let Some(new_body) = self.collapse_again(ast, body, true, removed) {
            node.set_body(ast, new_body);
            body = new_body;
            removed = self.removed_reads.borrow().len();
            body = self.compress_function_statements(ast, node, body);
        }
        if let Some(Some(scope)) = self.var_scopes.last_mut() {
            vars::declare(
                ast,
                node,
                scope,
                &mut self.var_names,
                &mut self.var_loop_heads,
            );
        }
    }

    #[inline(always)]
    fn mark_arrow_blocked(&mut self) {
        // Branchless transition: OFF(0) -> 0, CLEAN(1) -> BLOCKED(2), BLOCKED(2) -> 2.
        self.arrow_track += self.arrow_track & 1;
    }

    #[inline(always)]
    fn note_arrow_ident(&mut self, ast: &Ast<'_>, ident: IdentifierReference) {
        if self.arrow_track == ARROW_TRACK_CLEAN {
            self.note_arrow_ident_slow(ast, ident);
        }
    }

    #[inline(never)]
    fn note_arrow_ident_slow(&mut self, ast: &Ast<'_>, ident: IdentifierReference) {
        let name = ident.name(ast);
        if matches!(name.len(), 4 | 5 | 9)
            && matches!(ast.get_utf8(name), "arguments" | "await" | "yield" | "eval")
        {
            self.arrow_track = ARROW_TRACK_BLOCKED;
        }
    }

    #[inline(always)]
    fn note_arrow_binding(&mut self, ast: &Ast<'_>, binding: BindingIdentifier) {
        if self.arrow_track == ARROW_TRACK_CLEAN {
            self.note_arrow_binding_slow(ast, binding);
        }
    }

    #[inline(never)]
    fn note_arrow_binding_slow(&mut self, ast: &Ast<'_>, binding: BindingIdentifier) {
        let name = binding.name(ast);
        // Include `arguments` and `eval` too because `hoist_vars` can rewrite
        // a binding such as `var arguments = 1` into an `IdentifierReference`.
        if matches!(name.len(), 4 | 5 | 9)
            && matches!(ast.get_utf8(name), "arguments" | "await" | "yield" | "eval")
        {
            self.arrow_track = ARROW_TRACK_BLOCKED;
        }
    }

    #[inline(never)]
    fn note_simple_params_arrow(&mut self, ast: &Ast<'_>, params: FormalParameters) {
        for slot in params.items(ast).iter() {
            match ast.formal_parameter_item_data(ast.get_node_in_sub_range(slot)) {
                FormalParameterItemData::FormalParameter(param) => {
                    match ast.formal_parameter_pattern_data(param.pattern(ast)) {
                        FormalParameterPatternData::BindingIdentifier(binding) => {
                            self.note_arrow_binding_slow(ast, binding);
                        }
                        _ => self.arrow_track = ARROW_TRACK_BLOCKED,
                    }
                }
                FormalParameterItemData::TsParameterProperty(_) => {
                    self.arrow_track = ARROW_TRACK_BLOCKED;
                }
            }
            if self.arrow_track != ARROW_TRACK_CLEAN {
                return;
            }
        }
        if let Some(rest) = params.rest(ast) {
            match ast.formal_parameter_pattern_data(rest.argument(ast)) {
                FormalParameterPatternData::BindingIdentifier(binding) => {
                    self.note_arrow_binding_slow(ast, binding);
                }
                _ => self.arrow_track = ARROW_TRACK_BLOCKED,
            }
        }
    }

    #[inline]
    fn walk_function(&mut self, ast: &mut Ast<'_>, node: Function) {
        self.walk_function_with_derived(ast, node, false, false);
    }

    #[inline(never)]
    fn walk_function_with_derived(
        &mut self,
        ast: &mut Ast<'_>,
        node: Function,
        is_derived_ctor: bool,
        track_arrow: bool,
    ) -> bool {
        match node.function_type(ast) {
            FunctionType::FunctionExpression => {
                if node
                    .id(ast)
                    .is_some_and(|id| self.candidates.flags.is_unused_name(id.node_id()))
                {
                    node.set_id(ast, None);
                }
            }
            FunctionType::FunctionDeclaration => {
                if self.options.dead_code {
                    self.hoisted.push(Hoisted::Function);
                }
            }
        }
        if self.fast_flags & FF_HAS_PARAMETERS != 0
            && self.call_param_filter.may_contain(node.node_id())
            && let Some(&kept) = self.candidates.parameters.get(&node.node_id())
        {
            parameters::trim(ast, node.params(ast), kept);
        }
        let hoisted_start = self.enter_function_scope(true);
        let prev_function_flags = self.function_flags;
        let prev_arrow_track = self.arrow_track;
        let is_async = node.r#async(ast);
        let is_generator = node.generator(ast);
        let mut flags = 0;
        if is_async && is_generator {
            flags |= FUNCTION_ASYNC_GENERATOR;
        }
        if is_async || is_generator {
            flags |= FUNCTION_CAN_SUSPEND;
        }
        self.function_flags = flags | (prev_function_flags & FUNCTION_IN_TRY);
        self.arrow_track = if track_arrow
            && node.id(ast).is_none()
            && !is_generator
            && !(is_async && self.options.target < 2017)
        {
            ARROW_TRACK_CLEAN
        } else {
            ARROW_TRACK_OFF
        };
        let prev_derived_this = self.derived_this;
        self.derived_this = is_derived_ctor;
        self.nesting.push(node.node_id());
        let has_complex_params = self.fast_flags & FF_HAS_COMPLEX_PARAMS != 0;
        if has_complex_params || self.arrow_track == ARROW_TRACK_CLEAN {
            let params = node.params(ast);
            if has_complex_params && self.needs_walk_params(params) {
                self.walk_formal_parameters(ast, params);
            } else if self.arrow_track == ARROW_TRACK_CLEAN {
                self.note_simple_params_arrow(ast, params);
            }
        }
        self.walk_function_body(ast, node.body(ast));
        self.nesting.pop();
        self.exit_function_scope(hoisted_start);
        let arrow_clean = self.arrow_track == ARROW_TRACK_CLEAN;
        if arrow_clean {
            self.last_clean_arrow_fn = Some(node.node_id());
        }
        self.arrow_track = prev_arrow_track;
        self.function_flags = prev_function_flags;
        self.derived_this = prev_derived_this;
        arrow_clean
    }

    #[inline(never)]
    fn walk_class(&mut self, ast: &mut Ast<'_>, class: Class) {
        if class.class_type(ast) == ClassType::ClassExpression
            && class
                .id(ast)
                .is_some_and(|id| self.candidates.flags.is_unused_name(id.node_id()))
        {
            class.set_id(ast, None);
        }
        let is_derived = class.super_class(ast).is_some();
        let decorators = class.decorators(ast);
        if !decorators.is_empty() {
            self.walk_decorators(ast, decorators);
        }
        if let Some(super_class) = class.super_class(ast)
            && let Some(replacement) = self.traverse_expr(ast, super_class, 0)
        {
            class.set_super_class(ast, Some(replacement));
        }
        let drop_static = self.options.blocks || self.options.unused;
        let drop_ctor = self.options.unused && !is_derived;
        let class_body = class.body(ast);
        let elements = class_body.body(ast);
        let mut has_removable = false;
        // Push the class container only for the body; decorators and
        // `super_class` can be evaluated in or extracted into the enclosing
        // scope.
        self.nesting.push(class.node_id());
        for slot in elements.iter() {
            match ast.class_element_data(ast.get_node_in_sub_range(slot)) {
                ClassElementData::MethodDefinition(method) => {
                    let decorators = method.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    if method.computed(ast) {
                        let key = method.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            method.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    let is_derived_ctor =
                        is_derived && method.kind(ast) == MethodDefinitionKind::Constructor;
                    self.walk_function_with_derived(ast, method.value(ast), is_derived_ctor, false);
                    self.rename_property(ast, method.key(ast));
                    if self.options.properties {
                        properties::method_definition(ast, method);
                    }
                    if drop_ctor && is_empty_class_constructor(ast, method) {
                        has_removable = true;
                    }
                }
                ClassElementData::PropertyDefinition(prop) => {
                    let value = prop.value(ast);
                    let decorators = prop.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    if prop.computed(ast) {
                        let key = prop.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            prop.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    if let Some(val) = value {
                        let prev_arrow_track = self.arrow_track;
                        self.arrow_track = ARROW_TRACK_OFF;
                        if let Some(replacement) = self.traverse_expr(ast, val, NAMING_POSITION) {
                            prop.set_value(ast, Some(replacement));
                        }
                        self.arrow_track = prev_arrow_track;
                    }
                    self.rename_property(ast, prop.key(ast));
                    if self.options.properties {
                        properties::property_definition(ast, prop);
                    }
                }
                ClassElementData::StaticBlock(block) => {
                    let hoisted_start = self.enter_function_scope(false);
                    let prev_function_flags = self.function_flags;
                    let prev_arrow_track = self.arrow_track;
                    self.function_flags = prev_function_flags & FUNCTION_IN_TRY;
                    self.arrow_track = ARROW_TRACK_OFF;
                    self.nesting.push(block.node_id());
                    self.walk_stmt_list(ast, block.body(ast));
                    if let Some(body) = self.compress_scope_list(ast, block.body(ast)) {
                        block.set_body(ast, body);
                    }
                    self.nesting.pop();
                    self.exit_function_scope(hoisted_start);
                    self.arrow_track = prev_arrow_track;
                    self.function_flags = prev_function_flags;
                    if drop_static && block.body(ast).is_empty() {
                        has_removable = true;
                    }
                }
                ClassElementData::TsMethodDefinition(method) => {
                    let prev_arrow_track = self.arrow_track;
                    self.arrow_track = ARROW_TRACK_OFF;
                    let decorators = method.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    if method.computed(ast) {
                        let key = method.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            method.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    self.walk_ts_function(ast, method.value(ast));
                    self.arrow_track = prev_arrow_track;
                }
                ClassElementData::TsIndexSignature(_) => {}
            }
        }
        self.nesting.pop();
        if has_removable {
            let kept: Vec<_> = elements
                .iter()
                .map(|id| ast.get_node_in_sub_range(id))
                .filter(|&elem| match ast.class_element_data(elem) {
                    ClassElementData::StaticBlock(sb) if drop_static => !sb.body(ast).is_empty(),
                    ClassElementData::MethodDefinition(method) if drop_ctor => {
                        !is_empty_class_constructor(ast, method)
                    }
                    _ => true,
                })
                .collect();
            let range = ast.add_sub_range(kept);
            class_body.set_body(ast, range);
        }
    }

    fn walk_variable_declaration(&mut self, ast: &mut Ast<'_>, node: VariableDeclaration) {
        let mut kind = node.kind(ast);
        match kind {
            VariableKind::Var if self.options.dead_code => {
                self.hoisted.push(Hoisted::Var(node));
            }
            VariableKind::Const if self.options.const_to_let => {
                declarations::const_to_let(ast, node, &self.candidates.flags, &mut self.bindings);
                kind = node.kind(ast);
            }
            _ => {}
        }
        let is_let = kind == VariableKind::Let;
        let has_extracted = self.extracted_len != 0;
        let has_trailing = !self.trailing.is_empty();
        let mut has_extracted_before = false;
        for slot in node.declarators(ast).iter() {
            let decl = ast.get_node_in_sub_range(slot);
            let decl_id = decl.node_id();
            let is_extracted = has_extracted && self.extracted.contains(decl_id);
            let is_trailing = has_trailing && self.trailing.contains(&decl_id);
            let id = decl.id(ast);
            let is_ident =
                if let NodeKindData::BindingIdentifier(binding) = ast.kind_data(id.node_id()) {
                    self.note_arrow_binding(ast, binding);
                    true
                } else {
                    false
                };
            let init = decl.init(ast);
            if !is_ident && let Some(replacement) = self.walk_binding_pattern(ast, id) {
                decl.set_id(ast, replacement);
            }
            if let Some(mut init) = init {
                let init_ctx = if is_extracted || is_trailing {
                    UNUSED
                } else {
                    NAMING_POSITION
                };
                if let Some(replacement) = self.traverse_expr_hot(ast, init, init_ctx) {
                    decl.set_init(ast, Some(replacement));
                    init = replacement;
                }
                if is_extracted {
                    has_extracted_before = true;
                } else {
                    if is_let
                        && !has_extracted_before
                        && self.options.side_effects
                        && !is_trailing
                        && is_ident
                        && Value::is_undefined(ast, init)
                    {
                        decl.set_init(ast, None);
                    }
                    has_extracted_before = false;
                }
            } else if is_extracted {
                has_extracted_before = true;
            }
        }
    }

    #[inline]
    fn needs_walk_params(&self, params: FormalParameters) -> bool {
        let id = params.node_id();
        id.index() >= self.candidates.scanned_nodes || self.candidates.flags.is_complex_params(id)
    }

    #[inline(never)]
    fn walk_formal_parameters(&mut self, ast: &mut Ast<'_>, params: FormalParameters) {
        for slot in params.items(ast).iter() {
            let item = ast.get_node_in_sub_range(slot);
            match ast.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(param) => {
                    self.walk_formal_parameter(ast, param);
                }
                FormalParameterItemData::TsParameterProperty(prop) => {
                    let decorators = prop.decorators(ast);
                    if !decorators.is_empty() {
                        self.walk_decorators(ast, decorators);
                    }
                    self.walk_formal_parameter(ast, prop.parameter(ast));
                }
            }
        }
        if let Some(rest) = params.rest(ast) {
            let decorators = rest.decorators(ast);
            if !decorators.is_empty() {
                self.walk_decorators(ast, decorators);
            }
            self.walk_formal_parameter_pattern(ast, rest.argument(ast));
        }
    }

    #[inline]
    fn walk_formal_parameter_pattern(
        &mut self,
        ast: &mut Ast<'_>,
        pattern: FormalParameterPattern,
    ) {
        match ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(binding) => {
                self.note_arrow_binding(ast, binding);
            }
            FormalParameterPatternData::ArrayPattern(array) => {
                self.walk_array_pattern(ast, array);
            }
            FormalParameterPatternData::ObjectPattern(object) => {
                self.walk_object_pattern(ast, object);
            }
        }
    }

    #[inline]
    fn walk_formal_parameter(&mut self, ast: &mut Ast<'_>, param: FormalParameter) {
        let decorators = param.decorators(ast);
        if !decorators.is_empty() {
            self.walk_decorators(ast, decorators);
        }
        let initializer = param.initializer(ast);
        self.walk_formal_parameter_pattern(ast, param.pattern(ast));
        if let Some(init) = initializer
            && let Some(replacement) = self.traverse_expr(ast, init, NAMING_POSITION)
        {
            param.set_initializer(ast, Some(replacement));
        }
    }

    #[inline]
    fn walk_binding_pattern(
        &mut self,
        ast: &mut Ast<'_>,
        pattern: BindingPattern,
    ) -> Option<BindingPattern> {
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::BindingIdentifier(binding) => {
                self.note_arrow_binding(ast, binding);
                None
            }
            BindingPatternData::SimpleAssignmentTarget(target) => {
                self.walk_simple_assignment_target(ast, target);
                None
            }
            BindingPatternData::AssignmentPattern(assign) => {
                let mut right = assign.right(ast);
                let mut left = assign.left(ast);
                if let Some(replacement) = self.walk_binding_pattern(ast, left) {
                    assign.set_left(ast, replacement);
                    left = replacement;
                }
                if let Some(replacement) = self.traverse_expr(ast, right, NAMING_POSITION) {
                    assign.set_right(ast, replacement);
                    right = replacement;
                }
                if self.options.side_effects && Value::is_undefined(ast, right) {
                    return Some(left);
                }
                None
            }
            BindingPatternData::BindingRestElement(rest) => {
                if let Some(replacement) = self.walk_binding_pattern(ast, rest.argument(ast)) {
                    rest.set_argument(ast, replacement);
                }
                None
            }
            BindingPatternData::ArrayPattern(array) => {
                self.walk_array_pattern(ast, array);
                None
            }
            BindingPatternData::ObjectPattern(object) => {
                self.walk_object_pattern(ast, object);
                None
            }
        }
    }

    #[inline(never)]
    fn walk_array_pattern(&mut self, ast: &mut Ast<'_>, array: ArrayPattern) {
        let elements = array.elements(ast);
        for slot in elements.iter() {
            if let Some(elem) = ast.get_node_in_sub_range(slot)
                && let Some(replacement) = self.walk_binding_pattern(ast, elem)
            {
                elements.replace_slot(ast, slot, Some(replacement));
            }
        }
        if let Some(rest) = array.rest(ast)
            && let Some(replacement) = self.walk_binding_pattern(ast, rest.argument(ast))
        {
            rest.set_argument(ast, replacement);
        }
    }

    #[inline(never)]
    fn walk_object_pattern(&mut self, ast: &mut Ast<'_>, object: ObjectPattern) {
        for slot in object.properties(ast).iter() {
            let prop = ast.get_node_in_sub_range(slot);
            if prop.computed(ast) {
                let key = prop.key(ast);
                if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                    && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                {
                    prop.set_key(ast, PropertyKey::Expr(replacement));
                }
            }
            if let Some(replacement) = self.walk_binding_pattern(ast, prop.value(ast)) {
                prop.set_value(ast, replacement);
            }
            let renames = &self.candidates.property_renames;
            if !renames.is_empty() {
                renames.rename_key(ast, prop.key(ast));
            }
            if self.options.properties {
                properties::binding_property(ast, prop);
            }
            if prop.shorthand(ast)
                && !key_is(ast, prop.key(ast), binding_name(ast, prop.value(ast)))
            {
                prop.set_shorthand(ast, false);
            }
        }
        if let Some(rest) = object.rest(ast)
            && let Some(replacement) = self.walk_binding_pattern(ast, rest.argument(ast))
        {
            rest.set_argument(ast, replacement);
        }
    }

    #[inline]
    fn walk_assignment_target(&mut self, ast: &mut Ast<'_>, target: AssignmentTarget) {
        match ast.assignment_target_data(target) {
            AssignmentTargetData::SimpleAssignmentTarget(simple) => {
                self.walk_simple_assignment_target(ast, simple);
            }
            AssignmentTargetData::ArrayAssignmentTarget(array) => {
                self.walk_array_pattern(ast, array);
            }
            AssignmentTargetData::ObjectAssignmentTarget(object) => {
                self.walk_object_pattern(ast, object);
            }
        }
    }

    #[inline(never)]
    fn walk_member_assignment_target(&mut self, ast: &mut Ast<'_>, member: MemberExpression) {
        let object = member.object(ast);
        if let Some(replacement) = self.traverse_expr_hot(ast, object, 0) {
            member.set_object(ast, replacement);
        }
        let computed = member.computed(ast);
        if computed {
            let prop = member.property(ast);
            if let PropertyKeyData::Expr(prop_expr) = ast.property_key_data(prop)
                && let Some(replacement) = self.traverse_expr_hot(ast, prop_expr, 0)
            {
                member.set_property(ast, PropertyKey::Expr(replacement));
            }
        }
        let renames = &self.candidates.property_renames;
        if !renames.is_empty() {
            renames.rename_key(ast, member.property(ast));
        }
        if computed && self.options.properties {
            properties::member(ast, member);
        }
    }

    #[inline]
    fn walk_simple_assignment_target(&mut self, ast: &mut Ast<'_>, target: SimpleAssignmentTarget) {
        match ast.simple_assignment_target_data(target) {
            SimpleAssignmentTargetData::IdentifierReference(ident) => {
                self.note_arrow_ident(ast, ident);
            }
            SimpleAssignmentTargetData::MemberExpression(member) => {
                self.walk_member_assignment_target(ast, member);
            }
            SimpleAssignmentTargetData::TsAsExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            SimpleAssignmentTargetData::TsSatisfiesExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            SimpleAssignmentTargetData::TsTypeAssertion(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            SimpleAssignmentTargetData::TsNonNullExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
        }
    }

    #[inline(always)]
    fn ident_action_contains(&self, id: NodeId) -> bool {
        self.candidates.ident_action.contains(id)
    }

    /// Inline leaf fast path for hot expression traversal sites.
    ///
    /// Leaf expressions (`IdentifierReference` without a pending replacement or
    /// moved function, and non-boolean literals in `NodeKind` range `1..=12`)
    /// return inline with no jump table or recursive call. `MetaProperty` is
    /// left to `traverse_expr` so the match stays in `1..=12` (bitmask check).
    #[inline(always)]
    fn traverse_expr_hot(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let data = ast.expr_data(node);
        self.traverse_expr_data_hot(ast, node, data, ctx)
    }

    #[inline(always)]
    fn traverse_expr_data_hot(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        data: ExprData,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        match data {
            ExprData::IdentifierReference(ident) => {
                self.note_arrow_ident(ast, ident);
                if self.ident_action_contains(node.node_id()) {
                    return self.walk_ident_action(ast, node, ident, ctx);
                }
                None
            }
            ExprData::Super(_) | ExprData::ThisExpression(_) => {
                self.mark_arrow_blocked();
                None
            }
            ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::PrivateIdentifier(_) => None,
            _ => self.traverse_expr_data(ast, data, ctx),
        }
    }

    #[inline(never)]
    fn walk_member_expr(
        &mut self,
        ast: &mut Ast<'_>,
        member: MemberExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        if self.fast_flags & (FF_HAS_REPLACED_MEMBERS | FF_HAS_PROPERTY_RENAMES) == 0
            && !member.computed(ast)
        {
            let mut cur_obj = member.object(ast);
            let mut cur_data = ast.expr_data(cur_obj);
            match cur_data {
                ExprData::IdentifierReference(ident) => {
                    if !self.ident_action_contains(cur_obj.node_id()) {
                        self.note_arrow_ident(ast, ident);
                        return None;
                    }
                }
                ExprData::ThisExpression(_) | ExprData::Super(_) => {
                    self.mark_arrow_blocked();
                    return None;
                }
                ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::RegExpLiteral(_)
                | ExprData::PrivateIdentifier(_) => return None,
                _ => {}
            }
            let mut chain = [member; 8];
            let mut len = 1usize;
            while len < chain.len()
                && let ExprData::MemberExpression(inner) = cur_data
                && !inner.computed(ast)
            {
                chain[len] = inner;
                len += 1;
                cur_obj = inner.object(ast);
                cur_data = ast.expr_data(cur_obj);
            }
            let base_rep = match cur_data {
                ExprData::IdentifierReference(ident) => {
                    self.note_arrow_ident(ast, ident);
                    if self.ident_action_contains(cur_obj.node_id()) {
                        self.walk_ident_action(ast, cur_obj, ident, 0)
                    } else {
                        return None;
                    }
                }
                ExprData::ThisExpression(_) | ExprData::Super(_) => {
                    self.mark_arrow_blocked();
                    return None;
                }
                ExprData::NumericLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::RegExpLiteral(_)
                | ExprData::PrivateIdentifier(_) => return None,
                ExprData::StringLiteral(_) => None,
                ExprData::MemberExpression(inner) => self.walk_member_expr(ast, inner, 0),
                _ => self.traverse_expr_data(ast, cur_data, 0),
            };
            if let Some(replacement) = base_rep {
                chain[len - 1].set_object(ast, replacement);
                cur_data = ast.expr_data(replacement);
            }
            if self.fast_flags & FF_OPT_EVALUATE == 0
                || !matches!(
                    cur_data,
                    ExprData::ArrayExpression(_)
                        | ExprData::ObjectExpression(_)
                        | ExprData::StringLiteral(_)
                        | ExprData::ParenthesizedExpression(_)
                )
            {
                return None;
            }
            return self.walk_member_expr_fold(ast, &chain[..len], cur_data, ctx);
        }
        self.walk_member_expr_slow(ast, member, ctx)
    }

    #[cold]
    #[inline(never)]
    fn walk_member_expr_fold(
        &mut self,
        ast: &mut Ast<'_>,
        chain: &[MemberExpression],
        mut cur_data: ExprData,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        for i in (0..chain.len()).rev() {
            if !matches!(
                cur_data,
                ExprData::ArrayExpression(_)
                    | ExprData::ObjectExpression(_)
                    | ExprData::StringLiteral(_)
                    | ExprData::ParenthesizedExpression(_)
            ) {
                return None;
            }
            let m = chain[i];
            if m.optional(ast) {
                return None;
            }
            let m_ctx = if i == 0 { ctx } else { 0 };
            let m_expr = Expr::MemberExpression(m);
            let folded = match cur_data {
                ExprData::ArrayExpression(_) | ExprData::ObjectExpression(_) => {
                    self.fold_member(ast, m_expr, m, m_ctx)
                }
                ExprData::StringLiteral(_) => self.fold_string_member(ast, m_expr, m),
                ExprData::ParenthesizedExpression(_) => self
                    .fold_member(ast, m_expr, m, m_ctx)
                    .or_else(|| self.fold_string_member(ast, m_expr, m)),
                _ => unreachable!(),
            };
            let replacement = folded?;
            let replacement =
                self.keep_unnamed(ast, ExprData::MemberExpression(m), replacement, m_ctx);
            if i == 0 {
                return Some(replacement);
            }
            chain[i - 1].set_object(ast, replacement);
            cur_data = ast.expr_data(replacement);
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn walk_member_expr_slow(
        &mut self,
        ast: &mut Ast<'_>,
        member: MemberExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let node = Expr::MemberExpression(member);
        if self.candidates.has_replaced_members
            && self.candidates.flags.is_replaced(node.node_id())
            && let Some(replacement) = self.global(ast, node)
        {
            return Some(replacement);
        }
        let mut object = member.object(ast);
        if let Some(replacement) = self.traverse_expr_hot(ast, object, 0) {
            member.set_object(ast, replacement);
            object = replacement;
        }
        let computed = member.computed(ast);
        if computed {
            let prop = member.property(ast);
            if let PropertyKeyData::Expr(prop_expr) = ast.property_key_data(prop)
                && let Some(replacement) = self.traverse_expr_hot(ast, prop_expr, 0)
            {
                member.set_property(ast, PropertyKey::Expr(replacement));
            }
        }
        // Renaming first lets `a["my-key"]` become `a.g`.
        let renames = &self.candidates.property_renames;
        if !renames.is_empty() {
            renames.rename_key(ast, member.property(ast));
        }
        if computed && self.options.properties {
            properties::member(ast, member);
        }
        let optional = member.optional(ast);
        let replacement = if self.options.evaluate && !optional {
            match ast.expr_data(object) {
                ExprData::ArrayExpression(_) | ExprData::ObjectExpression(_) => {
                    self.fold_member(ast, node, member, ctx)
                }
                ExprData::StringLiteral(_) => self.fold_string_member(ast, node, member),
                ExprData::ParenthesizedExpression(_) => self
                    .fold_member(ast, node, member, ctx)
                    .or_else(|| self.fold_string_member(ast, node, member)),
                _ => None,
            }
        } else {
            None
        };
        if let Some(replacement) = replacement {
            return Some(self.keep_unnamed(
                ast,
                ExprData::MemberExpression(member),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn walk_ident_action(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ident: IdentifierReference,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let id = node.node_id();
        if self.has_moved_uses {
            return self.walk_moved_function_use(ast, node, ident, id, ctx);
        }
        if let Some(replacement) = self.global(ast, node) {
            return Some(self.keep_unnamed(
                ast,
                ExprData::IdentifierReference(ident),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[inline(always)]
    fn may_compress_member_call(&self, ast: &Ast<'_>, member: MemberExpression) -> bool {
        let receiver = member.object(ast);
        match ast.expr_data(receiver) {
            ExprData::IdentifierReference(ident) => {
                if self.fast_flags & (FF_HAS_MATH_READS | FF_HAS_STATIC_CONSTRUCTORS) == 0 {
                    return false;
                }
                let name_len = ident.name(ast).len();
                (self.fast_flags & FF_HAS_MATH_READS != 0
                    && name_len == 4
                    && self.candidates.math_reads.contains(receiver.node_id()))
                    || (self.fast_flags & FF_HAS_STATIC_CONSTRUCTORS != 0
                        && name_len == 6
                        && self.candidates.constructors.contains(receiver.node_id()))
            }
            ExprData::StringLiteral(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::ArrayExpression(_)
            | ExprData::ParenthesizedExpression(_) => self.fast_flags & FF_OPT_EVALUATE != 0,
            _ => false,
        }
    }

    /// Compresses and mangles `node` in a single bottom-up pass, returning
    /// `Some(replacement)` only when the parent slot must be updated.
    #[inline(never)]
    fn traverse_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        self.traverse_expr_hot(ast, node, ctx)
    }

    #[inline(never)]
    fn traverse_expr_data(
        &mut self,
        ast: &mut Ast<'_>,
        data: ExprData,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        match data {
            ExprData::MemberExpression(member) => self.walk_member_expr(ast, member, ctx),
            ExprData::CallExpression(call) => self.walk_call_expr(ast, call, ctx),
            ExprData::BinaryExpression(binary) => self.walk_binary_expr(ast, binary, ctx),
            ExprData::AssignmentExpression(assignment) => {
                self.walk_assignment_expr(ast, assignment, ctx)
            }
            ExprData::UnaryExpression(unary) => self.walk_unary_expr(ast, unary, ctx),
            ExprData::LogicalExpression(logical) => self.walk_logical_expr(ast, logical, ctx),
            ExprData::ConditionalExpression(conditional) => {
                self.walk_conditional_expr(ast, conditional, ctx)
            }
            ExprData::SequenceExpression(sequence) => self.walk_sequence_expr(ast, sequence, ctx),
            ExprData::NewExpression(new) => self.walk_new_expr(ast, new, ctx),
            ExprData::TemplateLiteral(template) => {
                self.walk_template_literal_expr(ast, template, ctx)
            }
            ExprData::BooleanLiteral(literal) => self.walk_boolean_literal(ast, literal),
            ExprData::IdentifierReference(_)
            | ExprData::NumericLiteral(_)
            | ExprData::StringLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::RegExpLiteral(_)
            | ExprData::ThisExpression(_)
            | ExprData::Super(_)
            | ExprData::PrivateIdentifier(_) => unreachable!(),
            _ => self.walk_other_expr(ast, data, ctx),
        }
    }

    #[inline(never)]
    fn walk_boolean_literal(&mut self, ast: &mut Ast<'_>, literal: BooleanLiteral) -> Option<Expr> {
        if self.fast_flags & FF_OPT_BOOLEANS != 0 {
            let span = literal.span(ast);
            let argument = number(ast, span, if literal.value(ast) { 0.0 } else { 1.0 });
            return Some(Expr::UnaryExpression(ast.unary_expression(
                span,
                argument,
                UnaryOperator::LogicalNot,
            )));
        }
        None
    }

    #[inline(never)]
    fn walk_other_expr(
        &mut self,
        ast: &mut Ast<'_>,
        data: ExprData,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        match data {
            ExprData::ObjectExpression(object) => {
                self.walk_object_expr(ast, object, ctx);
                None
            }
            ExprData::ArrayExpression(array) => {
                self.walk_array_expr(ast, array, ctx);
                None
            }
            ExprData::UpdateExpression(update) => {
                let arg = update.argument(ast);
                if let NodeKindData::IdentifierReference(ident) = ast.kind_data(arg.node_id()) {
                    self.note_arrow_ident(ast, ident);
                } else {
                    self.walk_simple_assignment_target(ast, arg);
                }
                None
            }
            ExprData::Function(function) => {
                let track_arrow =
                    ctx & REFERENCE_POSITION != 0 && self.fast_flags & FF_OPT_ARROWS_ES2015 != 0;
                self.walk_function_with_derived(ast, function, false, track_arrow);
                None
            }
            ExprData::ArrowFunctionExpression(arrow) => {
                self.walk_arrow_function_expr(ast, arrow);
                None
            }
            ExprData::ParenthesizedExpression(parenthesized) => {
                let inner = parenthesized.expression(ast);
                Some(self.traverse_expr_hot(ast, inner, ctx).unwrap_or(inner))
            }
            ExprData::Class(class) => {
                self.walk_class(ast, class);
                None
            }
            ExprData::MetaProperty(_) => {
                self.mark_arrow_blocked();
                None
            }
            ExprData::TaggedTemplateExpression(tagged) => {
                self.walk_tagged_template_expr(ast, tagged);
                None
            }
            ExprData::ChainExpression(chain) => {
                if self.fast_flags & FF_HAS_DROPPED_CALLS != 0
                    && self.candidates.dropped_calls.contains(chain.node_id())
                {
                    return Some(undefined(ast, chain.span(ast)));
                }
                let expr = chain.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                    chain.set_expression(ast, replacement);
                }
                None
            }
            ExprData::AwaitExpression(await_expr) => {
                let arg = await_expr.argument(ast);
                if let Some(replacement) = self.traverse_expr(ast, arg, 0) {
                    await_expr.set_argument(ast, replacement);
                }
                None
            }
            ExprData::YieldExpression(yield_expr) => {
                if let Some(arg) = yield_expr.argument(ast)
                    && let Some(replacement) = self.traverse_expr(ast, arg, 0)
                {
                    yield_expr.set_argument(ast, Some(replacement));
                }
                None
            }
            ExprData::ImportExpression(import_expr) => {
                let source = import_expr.source(ast);
                if let Some(replacement) = self.traverse_expr(ast, source, 0) {
                    import_expr.set_source(ast, replacement);
                }
                if let Some(options) = import_expr.options(ast)
                    && let Some(replacement) = self.traverse_expr(ast, options, 0)
                {
                    import_expr.set_options(ast, Some(replacement));
                }
                None
            }
            _ => {
                self.walk_exotic_expr(ast, data);
                None
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn trim_call_args_if_needed(
        &self,
        ast: &mut Ast<'_>,
        call: CallExpression,
        id: NodeId,
    ) -> SubRange<Argument> {
        if let Some(&trimmed) = self.candidates.trimmed_args.get(&id) {
            parameters::trim_args(ast, call, trimmed);
        }
        call.arguments(ast)
    }

    #[cold]
    #[inline(never)]
    fn try_inline_wrapper_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        id: NodeId,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let &body = self.candidates.wrapper_calls.get(&id)?;
        Some(self.inline_wrapper_call_expr(ast, node, call, body, ctx))
    }

    #[inline(never)]
    fn walk_call_expr(
        &mut self,
        ast: &mut Ast<'_>,
        call: CallExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let id = call.node_id();
        if self.fast_flags & FF_HAS_DROPPED_CALLS != 0 && self.candidates.dropped_calls.contains(id)
        {
            return Some(undefined(ast, call.span(ast)));
        }
        let mut callee = call.callee(ast);
        let mut callee_data = ast.expr_data(callee);
        let mut arguments = call.arguments(ast);
        if self.fast_flags & FF_HAS_TRIMMED_ARGS != 0
            && self.call_param_filter.may_contain(id)
            && !arguments.is_empty()
            && !matches!(callee_data, ExprData::MemberExpression(_))
        {
            arguments = self.trim_call_args_if_needed(ast, call, id);
        }
        let callee_rep = match callee_data {
            ExprData::MemberExpression(member) => {
                self.walk_member_expr(ast, member, REFERENCE_POSITION | KEPT_MEMBER)
            }
            _ => self.traverse_expr_data_hot(
                ast,
                callee,
                callee_data,
                REFERENCE_POSITION | KEPT_MEMBER,
            ),
        };
        if let Some(replacement) = callee_rep {
            call.set_callee(ast, replacement);
            callee = replacement;
            callee_data = ast.expr_data(callee);
        }
        if !arguments.is_empty() && self.walk_arguments(ast, arguments) {
            let flat = flatten_call_arguments(ast, arguments);
            call.set_arguments(ast, flat);
        }
        let mut callee_inner = callee;
        while let ExprData::ParenthesizedExpression(parenthesized) = callee_data {
            callee_inner = parenthesized.expression(ast);
            callee_data = ast.expr_data(callee_inner);
        }
        let node = Expr::CallExpression(call);
        let replacement = match callee_data {
            ExprData::MemberExpression(member) => {
                if self.fast_flags & FF_OPT_PRISTINE_GLOBALS != 0
                    && !call.optional(ast)
                    && !member.optional(ast)
                    && self.may_compress_member_call(ast, member)
                {
                    self.compress_member_call(ast, node, call, member)
                } else {
                    None
                }
            }
            ExprData::IdentifierReference(ident) => {
                if self.fast_flags & FF_HAS_CONSTRUCTORS != 0
                    && ident.name(ast).len() >= 5
                    && self
                        .candidates
                        .constructors
                        .contains(callee_inner.node_id())
                    && !call.optional(ast)
                    && call.type_arguments(ast).is_none()
                {
                    self.compress_builtin_ident_call(
                        ast,
                        node,
                        call,
                        ident,
                        Context::from_flags(ctx),
                    )
                } else if self.fast_flags & FF_HAS_WRAPPER_CALLS != 0
                    && self.call_param_filter.may_contain(id)
                {
                    self.try_inline_wrapper_call(ast, node, call, id, ctx)
                } else {
                    None
                }
            }
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                self.exit_iife_call(ast, node, call, callee_inner, callee_data, ctx)
            }
            ExprData::CallExpression(_) => {
                self.exit_nested_call(ast, node, call, callee, callee_inner, ctx)
            }
            _ => None,
        };
        if let Some(replacement) = replacement {
            return Some(self.keep_unnamed(ast, ExprData::CallExpression(call), replacement, ctx));
        }
        None
    }

    #[inline(never)]
    fn walk_binary_expr(
        &mut self,
        ast: &mut Ast<'_>,
        binary: BinaryExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let mut left = binary.left(ast);
        let mut left_data = ast.expr_data(left);
        if let Some(replacement) = self.traverse_expr_data_hot(ast, left, left_data, 0) {
            binary.set_left(ast, replacement);
            left = replacement;
            left_data = ast.expr_data(left);
        }
        let mut right = binary.right(ast);
        let mut right_data = ast.expr_data(right);
        if let Some(replacement) = self.traverse_expr_data_hot(ast, right, right_data, 0) {
            binary.set_right(ast, replacement);
            right = replacement;
            right_data = ast.expr_data(right);
        }
        let mut operator = binary.operator(ast);
        if self.fast_flags & FF_HAS_PROPERTY_RENAMES != 0 && operator == BinaryOperator::In {
            self.candidates.property_renames.rename_string(ast, left);
        }
        let left_possible_typeof = match left_data {
            ExprData::UnaryExpression(u) => u.operator(ast) == UnaryOperator::Typeof,
            ExprData::ParenthesizedExpression(_) => true,
            _ => false,
        };
        let right_possible_typeof = match right_data {
            ExprData::UnaryExpression(u) => u.operator(ast) == UnaryOperator::Typeof,
            ExprData::ParenthesizedExpression(_) => true,
            _ => false,
        };
        let run_cmp_op = match operator {
            BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual => {
                (self.fast_flags & FF_OPT_COMPARISONS != 0
                    && ((may_have_primitive_type(left_data)
                        && may_have_primitive_type(right_data))
                        || left_possible_typeof))
                    || (self.fast_flags & FF_OPT_TYPEOFS != 0
                        && (left_possible_typeof || right_possible_typeof))
            }
            BinaryOperator::Equal | BinaryOperator::NotEqual => {
                (self.fast_flags & FF_OPT_TYPEOFS != 0
                    && (left_possible_typeof || right_possible_typeof))
                    || (self.fast_flags & FF_OPT_COMPARISONS != 0 && left_possible_typeof)
            }
            BinaryOperator::LessThan | BinaryOperator::GreaterThan => {
                self.fast_flags & FF_OPT_TYPEOFS != 0
                    && (left_possible_typeof || right_possible_typeof)
            }
            _ => false,
        };
        if run_cmp_op && self.compress_binary_with_op_parts(ast, binary, operator, left, right) {
            left = binary.left(ast);
            right = binary.right(ast);
            operator = binary.operator(ast);
            left_data = ast.expr_data(left);
            right_data = ast.expr_data(right);
        }
        let node = Expr::BinaryExpression(binary);
        let data = ExprData::BinaryExpression(binary);
        if self.fast_flags & FF_OPT_EVALUATE != 0 {
            if Value::may_be_constant(left_data) {
                if let Some(replacement) =
                    self.exit_binary_eval(ast, node, operator, left, right, ctx)
                {
                    return Some(replacement);
                }
            } else if matches!(
                operator,
                BinaryOperator::Add
                    | BinaryOperator::Multiply
                    | BinaryOperator::Divide
                    | BinaryOperator::Subtract
                    | BinaryOperator::BitwiseOr
                    | BinaryOperator::BitwiseXor
                    | BinaryOperator::BitwiseAnd
                    | BinaryOperator::LeftShift
                    | BinaryOperator::RightShift
            ) {
                if Value::may_be_constant(right_data)
                    && let Some(replacement) =
                        self.fold_binary_without_left(ast, node, operator, left, right)
                {
                    return Some(self.keep_unnamed(ast, data, replacement, ctx));
                }
            } else if self.fast_flags & FF_OPT_COMPARISONS != 0
                && matches!(
                    operator,
                    BinaryOperator::Equal
                        | BinaryOperator::NotEqual
                        | BinaryOperator::StrictEqual
                        | BinaryOperator::StrictNotEqual
                )
                && match right_data {
                    ExprData::BooleanLiteral(_)
                    | ExprData::BinaryExpression(_)
                    | ExprData::ParenthesizedExpression(_) => true,
                    ExprData::UnaryExpression(u) => u.operator(ast) == UnaryOperator::LogicalNot,
                    _ => false,
                }
                && let Some(replacement) =
                    self.exit_binary_bool_cmp(ast, data, operator, left, right, ctx)
            {
                return Some(replacement);
            }
        } else if self.fast_flags & FF_OPT_COMPARISONS != 0
            && matches!(
                operator,
                BinaryOperator::Equal
                    | BinaryOperator::NotEqual
                    | BinaryOperator::StrictEqual
                    | BinaryOperator::StrictNotEqual
            )
            && let Some(replacement) = fold_bool_comparison(ast, operator, left, right)
        {
            return Some(self.keep_unnamed(ast, data, replacement, ctx));
        }
        None
    }

    #[inline(never)]
    fn walk_assignment_expr(
        &mut self,
        ast: &mut Ast<'_>,
        assignment: AssignmentExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let left = assignment.left(ast);
        let mut right = assignment.right(ast);
        let op = assignment.operator(ast);
        let mut right_ctx = 0;
        let mut lhs_ident = None;
        match ast.kind_data(left.node_id()) {
            NodeKindData::IdentifierReference(ident) => {
                self.note_arrow_ident(ast, ident);
                lhs_ident = Some(ident);
                // Only an assignment to a name names the value.
                if matches!(
                    op,
                    AssignmentOperator::Assign
                        | AssignmentOperator::LogicalAndAssign
                        | AssignmentOperator::LogicalOrAssign
                        | AssignmentOperator::NullishAssign
                ) {
                    right_ctx = NAMING_POSITION;
                }
            }
            NodeKindData::MemberExpression(member) => {
                self.walk_member_assignment_target(ast, member);
            }
            NodeKindData::ArrayPattern(array) => {
                self.walk_array_pattern(ast, array);
            }
            NodeKindData::ObjectPattern(object) => {
                self.walk_object_pattern(ast, object);
            }
            _ => {
                self.walk_assignment_target(ast, left);
            }
        }
        let dropped = self.fast_flags & FF_HAS_DROPPED_WRITES != 0
            && self
                .candidates
                .dropped_writes
                .contains(assignment.node_id());
        if dropped {
            right_ctx = ctx & UNUSED;
        }
        let mut right_data = ast.expr_data(right);
        if let Some(replacement) = self.traverse_expr_data_hot(ast, right, right_data, right_ctx) {
            assignment.set_right(ast, replacement);
            right = replacement;
            right_data = ast.expr_data(right);
        }
        if dropped {
            return Some(right);
        }
        if op == AssignmentOperator::Assign
            && let Some(lhs) = lhs_ident
            && matches!(
                right_data,
                ExprData::BinaryExpression(_)
                    | ExprData::LogicalExpression(_)
                    | ExprData::ParenthesizedExpression(_)
            )
        {
            self.compress_self_assignment(ast, assignment, lhs, right);
        }
        None
    }

    #[inline(never)]
    fn walk_unary_expr(
        &mut self,
        ast: &mut Ast<'_>,
        unary: UnaryExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let operator = unary.operator(ast);
        let mut argument = unary.argument(ast);
        let arg_ctx = match operator {
            UnaryOperator::LogicalNot => {
                if self.fast_flags & FF_OPT_TRUTHY_CTX != 0 {
                    TRUTHY | NEGATED
                } else {
                    0
                }
            }
            UnaryOperator::Delete => {
                self.enter_delete_operand(ast, argument);
                REFERENCE_POSITION | KEPT_MEMBER
            }
            UnaryOperator::Typeof => REFERENCE_POSITION | TYPEOF_MEMBER,
            _ => 0,
        };
        let mut arg_data = ast.expr_data(argument);
        if let Some(replacement) = self.traverse_expr_data_hot(ast, argument, arg_data, arg_ctx) {
            unary.set_argument(ast, replacement);
            argument = replacement;
            arg_data = ast.expr_data(argument);
        }
        match operator {
            UnaryOperator::LogicalNot => match arg_data {
                ExprData::NumericLiteral(lit) if self.fast_flags & FF_OPT_BOOLEANS != 0 => {
                    let v = lit.value(ast);
                    if v == 0.0 || v == 1.0 {
                        return None;
                    }
                }
                ExprData::UnaryExpression(_)
                | ExprData::LogicalExpression(_)
                | ExprData::BinaryExpression(_)
                | ExprData::NumericLiteral(_)
                | ExprData::StringLiteral(_)
                | ExprData::BigIntLiteral(_)
                | ExprData::BooleanLiteral(_)
                | ExprData::NullLiteral(_)
                | ExprData::TemplateLiteral(_)
                | ExprData::ParenthesizedExpression(_) => {}
                _ => return None,
            },
            UnaryOperator::Negate => {
                if self.fast_flags & FF_OPT_EVALUATE == 0 || !Value::may_be_constant(arg_data) {
                    return None;
                }
                if let ExprData::NumericLiteral(lit) = arg_data {
                    let v = lit.value(ast);
                    if v.is_finite() && !v.is_sign_negative() {
                        return None;
                    }
                }
            }
            UnaryOperator::Typeof | UnaryOperator::BitwiseNot => {
                if self.fast_flags & FF_OPT_EVALUATE == 0 || !Value::may_be_constant(arg_data) {
                    return None;
                }
            }
            UnaryOperator::Void => {
                if let ExprData::NumericLiteral(lit) = arg_data {
                    let v = lit.value(ast);
                    if v == 0.0 && !v.is_sign_negative() {
                        return None;
                    }
                }
            }
            _ => {}
        }
        let context = if operator == UnaryOperator::LogicalNot {
            Context::from_flags(ctx)
        } else {
            Context::default()
        };
        let node = Expr::UnaryExpression(unary);
        if let Some(replacement) = self.compress_unary(ast, node, unary, operator, context) {
            return Some(self.keep_unnamed(
                ast,
                ExprData::UnaryExpression(unary),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[inline(never)]
    fn walk_logical_expr(
        &mut self,
        ast: &mut Ast<'_>,
        logical: LogicalExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let (left_ctx, right_ctx) = if ctx & TRUTHY != 0 {
            let operator = logical.operator(ast);
            let and_bit = if operator != LogicalOperator::Or {
                AND_OPERAND
            } else {
                0
            };
            // The left operand of `??` is used for more than its truthiness.
            let left = if operator != LogicalOperator::NullishCoalescing {
                TRUTHY | and_bit
            } else {
                and_bit
            };
            let right = if ctx & UNUSED != 0 {
                TRUTHY | UNUSED | and_bit
            } else {
                TRUTHY | and_bit
            };
            (left, right)
        } else {
            (0, 0)
        };
        let mut left = logical.left(ast);
        let mut left_data = ast.expr_data(left);
        if let Some(replacement) = self.traverse_expr_data_hot(ast, left, left_data, left_ctx) {
            logical.set_left(ast, replacement);
            left = replacement;
            left_data = ast.expr_data(left);
        }
        let mut right = logical.right(ast);
        let mut right_data = ast.expr_data(right);
        if let Some(replacement) = self.traverse_expr_data_hot(ast, right, right_data, right_ctx) {
            logical.set_right(ast, replacement);
            right = replacement;
            right_data = ast.expr_data(right);
        }
        let may_dead = self.fast_flags & FF_OPT_DEAD_CODE != 0
            && (self.fast_flags & FF_HAS_BRANCHES != 0
                || !Self::has_unknown_truthiness(ast, left_data));
        let may_right = matches!(
            right_data,
            ExprData::LogicalExpression(_)
                | ExprData::AssignmentExpression(_)
                | ExprData::IdentifierReference(_)
                | ExprData::BinaryExpression(_)
                | ExprData::ParenthesizedExpression(_)
        );
        let may_flip = self.fast_flags & FF_OPT_BOOLEANS != 0 && ctx & UNUSED != 0;
        if !may_dead && !may_right && !may_flip {
            return None;
        }
        let context = Context::from_flags(ctx);
        let node = Expr::LogicalExpression(logical);
        if let Some(replacement) =
            self.compress_logical_expr(ast, node, logical, context, ctx & REFERENCE_POSITION != 0)
        {
            return Some(self.keep_unnamed(
                ast,
                ExprData::LogicalExpression(logical),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn try_nullish_conditional_rewrite(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let rewrite = self.candidates.nullish_rewrites.remove(&node.node_id())?;
        let replacement = rewrite.apply(ast, node.span(ast));
        let replacement = if ctx & REFERENCE_POSITION != 0 {
            Self::kept_branch(ast, node, replacement, true)
        } else {
            replacement
        };
        let next_ctx = ctx & !(KEPT_MEMBER | TYPEOF_MEMBER);
        Some(
            self.traverse_expr(ast, replacement, next_ctx)
                .unwrap_or(replacement),
        )
    }

    #[inline(never)]
    fn walk_conditional_expr(
        &mut self,
        ast: &mut Ast<'_>,
        conditional: ConditionalExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let node = Expr::ConditionalExpression(conditional);
        if self.fast_flags & FF_HAS_NULLISH_REWRITES != 0
            && let Some(replacement) = self.try_nullish_conditional_rewrite(ast, node, ctx)
        {
            return Some(replacement);
        }
        let test_ctx = if self.fast_flags & FF_OPT_TRUTHY_CTX != 0 {
            TRUTHY
        } else {
            0
        };
        let branch_ctx = if ctx & UNUSED != 0 {
            TRUTHY | UNUSED
        } else if ctx & TRUTHY != 0 {
            TRUTHY
        } else {
            0
        };
        let mut test = conditional.test(ast);
        let mut test_data = ast.expr_data(test);
        if let Some(replacement) = self.traverse_expr_data_hot(ast, test, test_data, test_ctx) {
            conditional.set_test(ast, replacement);
            test = replacement;
            test_data = ast.expr_data(test);
        }
        let consequent = conditional.consequent(ast);
        if let Some(replacement) = self.traverse_expr_hot(ast, consequent, branch_ctx) {
            conditional.set_consequent(ast, replacement);
        }
        let alternate = conditional.alternate(ast);
        if let Some(replacement) = self.traverse_expr_hot(ast, alternate, branch_ctx) {
            conditional.set_alternate(ast, replacement);
        }
        let reference_position = ctx & REFERENCE_POSITION != 0;
        let removed = if self.fast_flags & FF_OPT_DEAD_CODE != 0
            && (self.fast_flags & FF_HAS_BRANCHES != 0
                || !Self::has_unknown_truthiness(ast, test_data))
        {
            self.conditional(ast, node, conditional, reference_position)
        } else {
            None
        };
        let replacement = removed.or_else(|| {
            (self.fast_flags & FF_OPT_CONDITIONALS != 0)
                .then(|| {
                    let context = Context::from_flags(ctx);
                    self.compress_conditional(ast, node, conditional, context, reference_position)
                })
                .flatten()
        });
        if let Some(replacement) = replacement {
            return Some(self.keep_unnamed(
                ast,
                ExprData::ConditionalExpression(conditional),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[inline(never)]
    fn walk_sequence_expr(
        &mut self,
        ast: &mut Ast<'_>,
        sequence: swc_next_ecma_ast::SequenceExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let items = sequence.expressions(ast);
        let mark = self.fast_flags & FF_OPT_TRUTHY_CTX != 0;
        let non_last_ctx = if mark { TRUTHY | UNUSED } else { UNUSED };
        let last_ctx = if ctx & UNUSED != 0 {
            TRUTHY | UNUSED
        } else if ctx & TRUTHY != 0 {
            TRUTHY
        } else {
            0
        };
        let count = items.len();
        for (index, slot) in items.iter().enumerate() {
            let expr = ast.get_node_in_sub_range(slot);
            let item_ctx = if index + 1 < count {
                non_last_ctx
            } else {
                last_ctx
            };
            if let Some(replacement) = self.traverse_expr_hot(ast, expr, item_ctx) {
                items.replace_slot(ast, slot, replacement);
            }
        }
        let context = Context::from_flags(ctx);
        let node = Expr::SequenceExpression(sequence);
        if let Some(replacement) =
            self.compress_sequence_expr(ast, node, context, ctx & REFERENCE_POSITION != 0)
        {
            return Some(self.keep_unnamed(
                ast,
                ExprData::SequenceExpression(sequence),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn walk_moved_function_use(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        ident: IdentifierReference,
        id: NodeId,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        // The moved function is visited here, where it now is; its
        // declaration is removed without a visit.
        if let Some(function) = self.candidates.moved.moved_use(id) {
            if let ExprData::Function(function) = ast.expr_data(function)
                && function.function_type(ast) == FunctionType::FunctionDeclaration
            {
                function.set_function_type(ast, FunctionType::FunctionExpression);
                // The name of a function expression is visible only inside
                // it and through `name`.
                if !self.options.keep_fn_names
                    && !self.candidates.moved.is_recursive(function.node_id())
                {
                    function.set_id(ast, None);
                }
            }
            let result = self
                .traverse_expr(ast, function, ctx & REFERENCE_POSITION)
                .unwrap_or(function);
            // A moved value takes the position of its read.
            return Some(self.keep_unnamed(ast, ExprData::IdentifierReference(ident), result, ctx));
        }
        if self.candidates.flags.is_replaced(id)
            && let Some(replacement) = self.global(ast, node)
        {
            return Some(self.keep_unnamed(
                ast,
                ExprData::IdentifierReference(ident),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[cold]
    #[inline(never)]
    fn inline_wrapper_call_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        body: reduce::WrapperBody,
        ctx: booleans::Flags,
    ) -> Expr {
        let context = Context::from_flags(ctx);
        let value = self.inline_wrapper_call(ast, call, body);
        let value = self.compress_moved(ast, value, context.flags());
        Self::kept_branch(ast, node, value, ctx & REFERENCE_POSITION != 0)
    }

    #[inline(never)]
    fn exit_iife_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        callee_inner: Expr,
        callee_data: ExprData,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let callee_arrow_clean = self.last_clean_arrow_fn == Some(callee_inner.node_id());
        if callee_arrow_clean {
            self.last_clean_arrow_fn = None;
        }
        let replacement = if self.options.inline {
            let context = Context::from_flags(ctx);
            self.compress_call(ast, node, call, context, ctx & REFERENCE_POSITION != 0)
        } else {
            None
        };
        if replacement.is_some() {
            if !callee_arrow_clean && matches!(callee_data, ExprData::Function(_)) {
                self.mark_arrow_blocked();
            }
        } else if self.options.arrows && self.options.target >= 2015 {
            self.iife_to_arrow(ast, call, callee_arrow_clean);
        }
        replacement
    }

    #[inline(never)]
    fn exit_nested_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        callee: Expr,
        callee_inner: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        if self.options.pristine_globals && !call.optional(ast) {
            self.unwrap_object_call(ast, call, callee, callee_inner);
        }
        let replacement = if self.options.inline {
            let context = Context::from_flags(ctx);
            self.compress_call(ast, node, call, context, ctx & REFERENCE_POSITION != 0)
        } else {
            None
        };
        if replacement.is_some() {
            self.mark_arrow_blocked();
        } else if self.options.arrows && self.options.target >= 2015 {
            self.iife_to_arrow(ast, call, false);
        }
        replacement
    }

    #[inline(never)]
    fn walk_array_expr(&mut self, ast: &mut Ast<'_>, array: ArrayExpression, ctx: booleans::Flags) {
        let unused = ctx & UNUSED;
        let elements = array.elements(ast);
        let elem_ctx = if unused != 0
            && !elements.iter().any(|slot| {
                ast.get_node_in_sub_range(slot).is_some_and(|arg| {
                    matches!(ast.argument_data(arg), ArgumentData::SpreadElement(_))
                })
            }) {
            UNUSED
        } else {
            0
        };
        let flatten_spreads = self.fast_flags & (FF_OPT_EVALUATE | FF_OPT_PRISTINE_GLOBALS)
            == (FF_OPT_EVALUATE | FF_OPT_PRISTINE_GLOBALS)
            && !self.candidates.array_prototype_used;
        let mut has_flattenable = false;
        for slot in elements.iter() {
            let Some(arg) = ast.get_node_in_sub_range(slot) else {
                continue;
            };
            match ast.argument_data(arg) {
                ArgumentData::Expr(expr) => {
                    if let Some(replacement) = self.traverse_expr_hot(ast, expr, elem_ctx) {
                        elements.replace_slot(ast, slot, Some(Argument::Expr(replacement)));
                    }
                }
                ArgumentData::SpreadElement(spread) => {
                    let expr = spread.argument(ast);
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        spread.set_argument(ast, replacement);
                    }
                    if flatten_spreads && is_dense_array_literal(ast, spread.argument(ast)) {
                        has_flattenable = true;
                    }
                }
            }
        }
        if has_flattenable {
            let mut flat = Vec::with_capacity(elements.len());
            for slot in elements.iter() {
                let Some(arg) = ast.get_node_in_sub_range(slot) else {
                    flat.push(None);
                    continue;
                };
                if let ArgumentData::SpreadElement(spread) = ast.argument_data(arg)
                    && let ExprData::ArrayExpression(inner) =
                        ast.expr_data(skip_parentheses(ast, spread.argument(ast)))
                    && is_dense_array(ast, inner)
                {
                    for el_slot in inner.elements(ast).iter() {
                        flat.push(ast.get_node_in_sub_range(el_slot));
                    }
                } else {
                    flat.push(Some(arg));
                }
            }
            let range = ast.add_sub_range(flat);
            array.set_elements(ast, range);
        }
    }

    #[inline(never)]
    fn walk_object_expr(
        &mut self,
        ast: &mut Ast<'_>,
        object: ObjectExpression,
        ctx: booleans::Flags,
    ) {
        let unused = ctx & UNUSED;
        let value_ctx = if unused != 0
            && object.properties(ast).iter().all(|slot| {
                let ObjectPropertyKindData::ObjectProperty(prop) =
                    ast.object_property_kind_data(ast.get_node_in_sub_range(slot))
                else {
                    return false;
                };
                if let PropertyKeyData::Expr(key) = ast.property_key_data(prop.key(ast))
                    && Value::of(ast, key).is_none()
                {
                    return false;
                }
                !(prop.kind(ast) == PropertyKind::Init
                    && !prop.method(ast)
                    && self.keeps_discarded_named_value(ast, prop.value(ast)))
            }) {
            UNUSED
        } else {
            NAMING_POSITION
        };
        let mut has_flattenable = false;
        let has_renames = self.fast_flags & FF_HAS_PROPERTY_RENAMES != 0;
        let allow_shorthand = self.options.target >= 2015;
        let check_method_arrow =
            self.fast_flags & FF_OPT_ARROWS_ES2015 != 0 && self.options.keep_fargs;
        let opt_properties = self.options.properties;
        for slot in object.properties(ast).iter() {
            match ast.object_property_kind_data(ast.get_node_in_sub_range(slot)) {
                ObjectPropertyKindData::ObjectProperty(prop) => {
                    let mut value = prop.value(ast);
                    if prop.computed(ast) {
                        let key = prop.key(ast);
                        if let PropertyKeyData::Expr(key_expr) = ast.property_key_data(key)
                            && let Some(replacement) = self.traverse_expr(ast, key_expr, 0)
                        {
                            prop.set_key(ast, PropertyKey::Expr(replacement));
                        }
                    }
                    let data = ast.expr_data(value);
                    if let Some(replacement) = self.traverse_expr_hot(ast, value, value_ctx) {
                        // A class with effects keeps an unused object if the
                        // key names it.
                        let replacement =
                            self.keep_unnamed(ast, data, replacement, NAMING_POSITION);
                        prop.set_value(ast, replacement);
                        value = replacement;
                    }
                    // The value may have been replaced or renamed.
                    if has_renames {
                        self.candidates
                            .property_renames
                            .rename_key(ast, prop.key(ast));
                    }
                    // Without `keep_fargs`, the unused parameters of an arrow function
                    // are removed, but not those of a method. Run before uncomputing so
                    // `{ ["__proto__"]() { return 1 } }` still becomes `["__proto__"]:()=>1`.
                    if check_method_arrow && prop.method(ast) {
                        method_to_arrow(ast, prop, self.options.target);
                        value = prop.value(ast);
                    }
                    if opt_properties {
                        properties::object_property(ast, prop);
                    }
                    update_shorthand_value(ast, prop, value, allow_shorthand);
                }
                ObjectPropertyKindData::SpreadElement(spread) => {
                    let expr = spread.argument(ast);
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        spread.set_argument(ast, replacement);
                    }
                    if self.fast_flags & FF_OPT_EVALUATE != 0
                        && is_flattenable_object_spread(ast, spread.argument(ast))
                    {
                        has_flattenable = true;
                    }
                }
            }
        }
        if has_flattenable {
            let props = object.properties(ast);
            let mut flat = Vec::with_capacity(props.len());
            for slot in props.iter() {
                let kind = ast.get_node_in_sub_range(slot);
                if let ObjectPropertyKindData::SpreadElement(spread) =
                    ast.object_property_kind_data(kind)
                {
                    let arg = skip_parentheses(ast, spread.argument(ast));
                    if is_noop_object_spread(ast, arg) {
                        continue;
                    }
                    if let ExprData::ObjectExpression(inner) = ast.expr_data(arg)
                        && is_flattenable_object(ast, inner)
                    {
                        for inner_slot in inner.properties(ast).iter() {
                            flat.push(ast.get_node_in_sub_range(inner_slot));
                        }
                        continue;
                    }
                }
                flat.push(kind);
            }
            let range = ast.add_sub_range(flat);
            object.set_properties(ast, range);
        }
    }

    #[inline(never)]
    fn walk_arrow_function_expr(&mut self, ast: &mut Ast<'_>, arrow: ArrowFunctionExpression) {
        if self.fast_flags & FF_HAS_PARAMETERS != 0
            && self.call_param_filter.may_contain(arrow.node_id())
            && let Some(&kept) = self.candidates.parameters.get(&arrow.node_id())
        {
            parameters::trim(ast, arrow.params(ast), kept);
        }
        let hoisted_start = self.enter_function_scope(true);
        let prev_function_flags = self.function_flags;
        self.function_flags = (prev_function_flags & FUNCTION_IN_TRY)
            | if arrow.r#async(ast) {
                FUNCTION_CAN_SUSPEND
            } else {
                0
            };
        self.nesting.push(arrow.node_id());
        let has_complex_params = self.fast_flags & FF_HAS_COMPLEX_PARAMS != 0;
        if has_complex_params || self.arrow_track == ARROW_TRACK_CLEAN {
            let params = arrow.params(ast);
            if has_complex_params && self.needs_walk_params(params) {
                self.walk_formal_parameters(ast, params);
            } else if self.arrow_track == ARROW_TRACK_CLEAN {
                self.note_simple_params_arrow(ast, params);
            }
        }
        match ast.arrow_function_body_data(arrow.body(ast)) {
            ArrowFunctionBodyData::FunctionBody(body) => {
                self.walk_function_body(ast, body);
            }
            ArrowFunctionBodyData::Expr(expr) => {
                if let Some(replacement) = self.traverse_expr_hot(ast, expr, 0) {
                    arrow.set_body(ast, ArrowFunctionBody::Expr(replacement));
                }
            }
        }
        if self.options.arrows {
            concise_arrow_body(ast, arrow);
        }
        self.nesting.pop();
        self.exit_function_scope(hoisted_start);
        self.function_flags = prev_function_flags;
    }

    #[inline(never)]
    fn walk_new_expr(
        &mut self,
        ast: &mut Ast<'_>,
        new: NewExpression,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let callee = new.callee(ast);
        if let Some(replacement) = self.traverse_expr_hot(ast, callee, 0) {
            new.set_callee(ast, replacement);
        }
        let arguments = new.arguments(ast);
        if !arguments.is_empty() && self.walk_arguments(ast, arguments) {
            let flat = flatten_call_arguments(ast, arguments);
            new.set_arguments(ast, flat);
        }
        if self.fast_flags & FF_OPT_PRISTINE_GLOBALS != 0
            && let Some(replacement) = self.compress_new(ast, Expr::NewExpression(new), new)
        {
            return Some(self.keep_unnamed(ast, ExprData::NewExpression(new), replacement, ctx));
        }
        None
    }

    #[inline(never)]
    fn walk_template_literal_expr(
        &mut self,
        ast: &mut Ast<'_>,
        template: TemplateLiteral,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let expressions = template.expressions(ast);
        if !expressions.is_empty() {
            self.walk_expr_list(ast, expressions);
        }
        if self.fast_flags & FF_OPT_EVALUATE != 0
            && let Some(replacement) =
                self.compress_template(ast, Expr::TemplateLiteral(template), template)
        {
            return Some(self.keep_unnamed(
                ast,
                ExprData::TemplateLiteral(template),
                replacement,
                ctx,
            ));
        }
        None
    }

    #[inline(never)]
    fn walk_tagged_template_expr(&mut self, ast: &mut Ast<'_>, tagged: TaggedTemplateExpression) {
        let tag = tagged.tag(ast);
        if let Some(replacement) = self.traverse_expr(ast, tag, REFERENCE_POSITION | KEPT_MEMBER) {
            tagged.set_tag(ast, replacement);
        }
        self.walk_expr_list(ast, tagged.quasi(ast).expressions(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_exotic_expr(&mut self, ast: &mut Ast<'_>, data: ExprData) {
        self.mark_arrow_blocked();
        match data {
            ExprData::TsAsExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsSatisfiesExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsTypeAssertion(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsNonNullExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::TsInstantiationExpression(expr) => {
                let inner = expr.expression(ast);
                if let Some(replacement) = self.traverse_expr(ast, inner, 0) {
                    expr.set_expression(ast, replacement);
                }
            }
            ExprData::JsxElement(el) => self.walk_jsx_element(ast, el),
            ExprData::JsxFragment(frag) => self.walk_jsx_fragment(ast, frag),
            _ => {}
        }
    }

    #[cold]
    #[inline(never)]
    fn walk_jsx_element(&mut self, ast: &mut Ast<'_>, el: JsxElement) {
        for slot in el.opening_element(ast).attributes(ast).iter() {
            match ast.jsx_attribute_item_data(ast.get_node_in_sub_range(slot)) {
                JsxAttributeItemData::JsxAttribute(attr) => {
                    if let Some(value) = attr.value(ast) {
                        match ast.jsx_attribute_value_data(value) {
                            JsxAttributeValueData::JsxExpressionContainer(container) => {
                                if let JsxExpressionData::Expr(expr) =
                                    ast.jsx_expression_data(container.expression(ast))
                                    && let Some(replacement) = self.traverse_expr(ast, expr, 0)
                                {
                                    container.set_expression(ast, JsxExpression::Expr(replacement));
                                }
                            }
                            JsxAttributeValueData::JsxElement(nested) => {
                                self.walk_jsx_element(ast, nested);
                            }
                            JsxAttributeValueData::JsxFragment(nested) => {
                                self.walk_jsx_fragment(ast, nested);
                            }
                            JsxAttributeValueData::StringLiteral(_) => {}
                        }
                    }
                }
                JsxAttributeItemData::JsxSpreadAttribute(spread) => {
                    let arg = spread.argument(ast);
                    if let Some(replacement) = self.traverse_expr(ast, arg, 0) {
                        spread.set_argument(ast, replacement);
                    }
                }
            }
        }
        self.walk_jsx_children(ast, el.children(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_jsx_fragment(&mut self, ast: &mut Ast<'_>, frag: JsxFragment) {
        self.walk_jsx_children(ast, frag.children(ast));
    }

    #[cold]
    #[inline(never)]
    fn walk_jsx_children(&mut self, ast: &mut Ast<'_>, children: SubRange<JsxChild>) {
        for slot in children.iter() {
            match ast.jsx_child_data(ast.get_node_in_sub_range(slot)) {
                JsxChildData::JsxExpressionContainer(container) => {
                    if let JsxExpressionData::Expr(expr) =
                        ast.jsx_expression_data(container.expression(ast))
                        && let Some(replacement) = self.traverse_expr(ast, expr, 0)
                    {
                        container.set_expression(ast, JsxExpression::Expr(replacement));
                    }
                }
                JsxChildData::JsxSpreadChild(spread) => {
                    let expr = spread.expression(ast);
                    if let Some(replacement) = self.traverse_expr(ast, expr, 0) {
                        spread.set_expression(ast, replacement);
                    }
                }
                JsxChildData::JsxElement(nested) => self.walk_jsx_element(ast, nested),
                JsxChildData::JsxFragment(nested) => self.walk_jsx_fragment(ast, nested),
                JsxChildData::JsxText(_) => {}
            }
        }
    }

    #[inline(never)]
    fn exit_binary_eval(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        operator: BinaryOperator,
        left: Expr,
        right: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let data = ast.expr_data(node);
        if let Some(left_const) = Value::of(ast, left) {
            let right_val = Value::of(ast, right);
            if let Some(replacement) =
                self.fold_binary_with_left(ast, node, operator, left, right, left_const, right_val)
            {
                return Some(self.keep_unnamed(ast, data, replacement, ctx));
            }
            if self.options.comparisons
                && let Value::Boolean(flag) = left_const
                && right_val.is_none()
                && matches!(
                    operator,
                    BinaryOperator::Equal
                        | BinaryOperator::NotEqual
                        | BinaryOperator::StrictEqual
                        | BinaryOperator::StrictNotEqual
                )
                && let Some(replacement) = fold_bool_comparison_operand(ast, operator, right, flag)
            {
                return Some(self.keep_unnamed(ast, data, replacement, ctx));
            }
        } else {
            let right_data = ast.expr_data(right);
            if Value::may_be_constant(right_data) {
                if let Some(replacement) =
                    self.fold_binary_without_left(ast, node, operator, left, right)
                {
                    return Some(self.keep_unnamed(ast, data, replacement, ctx));
                }
                if self.options.comparisons
                    && matches!(
                        operator,
                        BinaryOperator::Equal
                            | BinaryOperator::NotEqual
                            | BinaryOperator::StrictEqual
                            | BinaryOperator::StrictNotEqual
                    )
                    && let Some(Value::Boolean(flag)) = Value::of_data(ast, right_data)
                    && let Some(replacement) =
                        fold_bool_comparison_operand(ast, operator, left, flag)
                {
                    return Some(self.keep_unnamed(ast, data, replacement, ctx));
                }
            }
        }
        None
    }

    #[inline(never)]
    fn exit_binary_bool_cmp(
        &mut self,
        ast: &mut Ast<'_>,
        data: ExprData,
        operator: BinaryOperator,
        left: Expr,
        right: Expr,
        ctx: booleans::Flags,
    ) -> Option<Expr> {
        let Some(Value::Boolean(flag)) = Value::of(ast, right) else {
            return None;
        };
        let replacement = fold_bool_comparison_operand(ast, operator, left, flag)?;
        Some(self.keep_unnamed(ast, data, replacement, ctx))
    }

    /// Rewrites a comparison whose operands are final in place.
    fn compress_binary(&mut self, ast: &mut Ast<'_>, node: BinaryExpression) {
        let left = node.left(ast);
        let right = node.right(ast);
        self.compress_binary_with_op_parts(ast, node, node.operator(ast), left, right);
    }

    /// Rewrites `x = x <op> y` as `x <op>= y` for local bindings, and
    /// `x = x || y` / `x = x && y` / `x = x ?? y` as `x ||= y` / `x &&= y` /
    /// `x ??= y` for writable local bindings at ES2021+.
    #[inline(never)]
    fn compress_self_assignment(
        &self,
        ast: &mut Ast<'_>,
        assignment: swc_next_ecma_ast::AssignmentExpression,
        lhs: IdentifierReference,
        right: Expr,
    ) {
        let right = skip_parentheses(ast, right);
        match ast.expr_data(right) {
            ExprData::BinaryExpression(binary) if self.options.evaluate => {
                let op = match binary.operator(ast) {
                    BinaryOperator::Add => AssignmentOperator::AddAssign,
                    BinaryOperator::Subtract => AssignmentOperator::SubtractAssign,
                    BinaryOperator::Multiply => AssignmentOperator::MultiplyAssign,
                    BinaryOperator::Divide => AssignmentOperator::DivideAssign,
                    BinaryOperator::Modulo => AssignmentOperator::ModuloAssign,
                    BinaryOperator::Exponent if self.options.target >= 2016 => {
                        AssignmentOperator::ExponentAssign
                    }
                    BinaryOperator::LeftShift => AssignmentOperator::LeftShiftAssign,
                    BinaryOperator::RightShift => AssignmentOperator::RightShiftAssign,
                    BinaryOperator::UnsignedRightShift => {
                        AssignmentOperator::UnsignedRightShiftAssign
                    }
                    BinaryOperator::BitwiseOr => AssignmentOperator::BitwiseOrAssign,
                    BinaryOperator::BitwiseXor => AssignmentOperator::BitwiseXorAssign,
                    BinaryOperator::BitwiseAnd => AssignmentOperator::BitwiseAndAssign,
                    _ => return,
                };
                let rhs_left = skip_parentheses(ast, binary.left(ast));
                if !booleans::same_read(
                    ast,
                    &self.candidates.flags,
                    Expr::IdentifierReference(lhs),
                    rhs_left,
                ) {
                    return;
                }
                assignment.set_operator(ast, op);
                assignment.set_right(ast, binary.right(ast));
                self.removed_reads.borrow_mut().push(rhs_left.node_id());
            }
            ExprData::LogicalExpression(logical)
                if self.options.conditionals && self.options.target >= 2021 =>
            {
                let rhs_left = skip_parentheses(ast, logical.left(ast));
                let bindings = &self.candidates.stable_bindings;
                let Some(&symbol) = bindings.get(&lhs.node_id()) else {
                    return;
                };
                if bindings.get(&rhs_left.node_id()) != Some(&symbol)
                    || !self.candidates.writable_bindings.contains(symbol)
                {
                    return;
                }
                let rhs_right = logical.right(ast);
                // `x = x || function(){}` leaves `.name === ""`, whereas
                // `x ||= function(){}` infers `.name === "x"`.
                if crate::mangle::takes_name(ast, rhs_right, true, true) {
                    return;
                }
                let op = match logical.operator(ast) {
                    LogicalOperator::And => AssignmentOperator::LogicalAndAssign,
                    LogicalOperator::Or => AssignmentOperator::LogicalOrAssign,
                    LogicalOperator::NullishCoalescing => AssignmentOperator::NullishAssign,
                };
                assignment.set_operator(ast, op);
                assignment.set_right(ast, rhs_right);
                self.removed_reads.borrow_mut().push(rhs_left.node_id());
            }
            _ => {}
        }
    }

    fn compress_binary_with_op_parts(
        &mut self,
        ast: &mut Ast<'_>,
        node: BinaryExpression,
        operator: BinaryOperator,
        left: Expr,
        right: Expr,
    ) -> bool {
        let is_possible_typeof = |expr: Expr| {
            matches!(
                ast.expr_data(expr),
                ExprData::UnaryExpression(_) | ExprData::ParenthesizedExpression(_)
            )
        };
        match operator {
            BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual => {
                let left_possible_typeof = is_possible_typeof(left);
                if self.options.typeofs
                    && (left_possible_typeof || is_possible_typeof(right))
                    && self.compress_typeof_undefined(ast, node)
                {
                    return true;
                }
                if self.options.comparisons {
                    let loosened = self.loosen_equality_parts(ast, node, operator, left, right);
                    let ordered = left_possible_typeof && comparisons::order_operands(ast, node);
                    return loosened || ordered;
                }
                false
            }
            BinaryOperator::Equal | BinaryOperator::NotEqual => {
                let left_possible_typeof = is_possible_typeof(left);
                if self.options.typeofs
                    && (left_possible_typeof || is_possible_typeof(right))
                    && self.compress_typeof_undefined(ast, node)
                {
                    return true;
                }
                if self.options.comparisons && left_possible_typeof {
                    return comparisons::order_operands(ast, node);
                }
                false
            }
            BinaryOperator::LessThan | BinaryOperator::GreaterThan
                if self.options.typeofs
                    && (is_possible_typeof(left) || is_possible_typeof(right)) =>
            {
                self.compress_typeof_undefined(ast, node)
            }
            _ => false,
        }
    }

    /// Compresses a function body again when an `if` that a statement list
    /// of the body swapped exposed statements at its end, where the tail
    /// rewrite applies to them, or when joining its trailing returns made a
    /// list that ends in an `if` to swap; see `statements::swap_exit_if`.
    /// `swaps` is the number of swapped `if` statements before the body was
    /// compressed.
    fn compress_swapped_tail(
        &mut self,
        ast: &mut Ast<'_>,
        node: FunctionBody,
        mut body: SubRange<Stmt>,
        mut swaps: u32,
    ) -> SubRange<Stmt> {
        for _ in 0..MAX_TAIL_ROUNDS {
            let swapped = self.statement_list.swapped_exit_ifs != swaps;
            swaps = self.statement_list.swapped_exit_ifs;
            let tail = if swapped {
                self.compress_tail(ast, body, tails::Jump::Return)
            } else {
                None
            };
            if let Some(new_body) = tail {
                node.set_body(ast, new_body);
                body = new_body;
            } else if !(self.options.conditionals
                && self.options.blocks
                && statements::ends_in_exit_if(ast, body))
            {
                break;
            }
            body = self.compress_function_statements(ast, node, body);
        }
        body
    }

    /// Compresses the statement list of a function body, and joins the
    /// returns that end it.
    fn compress_function_statements(
        &mut self,
        ast: &mut Ast<'_>,
        node: FunctionBody,
        mut body: SubRange<Stmt>,
    ) -> SubRange<Stmt> {
        if let Some(new_body) = self.compress_statements(ast, body, self.options.hoist_funs) {
            node.set_body(ast, new_body);
            body = new_body;
        }
        if self.options.if_return
            && let Some(new_body) = self.join_tail_returns(ast, body)
        {
            node.set_body(ast, new_body);
            body = new_body;
        }
        if self.options.if_return
            && !self.async_generator()
            && let Some(new_body) = conditionals::conditional_tail(ast, body)
        {
            node.set_body(ast, new_body);
            body = new_body;
        }
        body
    }

    fn compress_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        // A call that `collapse_vars` gives a function is compressed again
        // here too. The reference position mark of a call that stays is
        // kept: substituting an outer call's argument can make the call
        // inlinable when its ancestors are compressed again.
        let value = if !self.candidates.wrapper_calls.is_empty()
            && self.call_param_filter.may_contain(call.node_id())
            && let Some(&body) = self.candidates.wrapper_calls.get(&call.node_id())
        {
            self.inline_wrapper_call(ast, call, body)
        } else {
            let value = self.inline_call(ast, call, context.flags() & UNUSED != 0)?;
            // The value takes the place of the call, also for
            // `collapse_vars`, which finds the reads that follow a value by
            // their spans.
            let span = node.span(ast);
            value.set_span(ast, span);
            value
        };
        // The value takes the context of the call, such as a test where
        // only its truthiness is used. In a reference position, a
        // reference becomes `(0, a.b)`.
        let value = self.compress_moved(ast, value, context.flags());
        Some(Self::kept_branch(ast, node, value, reference_position))
    }

    /// Replaces a direct call to a trivial local wrapper function
    /// with its returned argument (preserving leading argument side effects)
    /// or compile-time constant (`#1328`). A returned argument keeps its span,
    /// which connects it to a `/* #__PURE__ */` before it. The other values
    /// have the span of the call; see `compress_call`.
    fn inline_wrapper_call(
        &mut self,
        ast: &mut Ast<'_>,
        call: CallExpression,
        body: reduce::WrapperBody,
    ) -> Expr {
        let span = call.span(ast);
        let mut kept_effects = Vec::new();
        let mut returned = None;
        for (position, id) in call.arguments(ast).iter().enumerate() {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                continue;
            };
            match body.argument(position) {
                reduce::WrapperArgument::Returned => returned = Some(arg),
                // Only a suffix of pure arguments can be dropped.
                reduce::WrapperArgument::Dropped => break,
                reduce::WrapperArgument::Effects => {
                    if self.options.side_effects {
                        if let Some(effect) = self.drop_value(ast, arg) {
                            kept_effects.push(effect);
                        }
                    } else if effects::may_run_code(ast, arg) {
                        kept_effects.push(arg);
                    }
                }
            }
        }
        let value = match body {
            reduce::WrapperBody::Param { .. } => returned,
            reduce::WrapperBody::Constant(constant) => {
                self.value_expr(ast, span, constant.value(ast))
            }
        }
        .unwrap_or_else(|| undefined(ast, span));
        if crate::mangle::takes_name(ast, value, true, true) {
            self.wrapped.insert(skip_parentheses(ast, value).node_id());
        }
        if kept_effects.is_empty() {
            value
        } else {
            kept_effects.push(value);
            let sequence = statements::sequence(ast, &kept_effects);
            sequence.set_span(ast, span);
            sequence
        }
    }

    fn compress_unary(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        unary: UnaryExpression,
        operator: UnaryOperator,
        context: Context,
    ) -> Option<Expr> {
        match operator {
            // Deleting a declared binding does nothing and returns false.
            UnaryOperator::Delete => {
                if self
                    .deleted_reads
                    .remove(skip_parentheses(ast, unary.argument(ast)).node_id())
                {
                    let span = node.span(ast);
                    return self.value_expr(ast, span, Value::Boolean(false));
                }
                None
            }
            UnaryOperator::Void => {
                if self.options.side_effects
                    && let Some(replacement) = self.drop_void_operand(ast, node, unary)
                {
                    return Some(replacement);
                }
                if self.options.evaluate {
                    self.fold_unary(ast, node, unary, operator)
                } else {
                    None
                }
            }
            UnaryOperator::LogicalNot => {
                let raw_arg = unary.argument(ast);
                let (_, arg_data) = skip_parentheses_data(ast, raw_arg);
                match arg_data {
                    ExprData::UnaryExpression(_) | ExprData::LogicalExpression(_) => {
                        if self.options.booleans
                            && let Some(replacement) =
                                self.compress_not_arg(ast, node, arg_data, context)
                        {
                            return Some(replacement);
                        }
                        if self.options.evaluate && matches!(arg_data, ExprData::UnaryExpression(_))
                        {
                            self.fold_unary_arg(ast, node, raw_arg, arg_data, operator)
                        } else {
                            None
                        }
                    }
                    ExprData::BinaryExpression(binary) => {
                        if self.options.comparisons
                            && let Some(negated) = comparisons::negated_comparison(ast, binary)
                        {
                            binary.set_operator(ast, negated);
                            return Some(raw_arg);
                        }
                        if self.options.evaluate {
                            self.fold_unary_arg(ast, node, raw_arg, arg_data, operator)
                        } else {
                            None
                        }
                    }
                    ExprData::NumericLiteral(_)
                    | ExprData::StringLiteral(_)
                    | ExprData::BigIntLiteral(_)
                    | ExprData::BooleanLiteral(_)
                    | ExprData::NullLiteral(_)
                    | ExprData::TemplateLiteral(_) => {
                        if self.options.evaluate {
                            self.fold_unary_arg(ast, node, raw_arg, arg_data, operator)
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
            _ => {
                if self.options.evaluate {
                    let arg = unary.argument(ast);
                    let arg_data = ast.expr_data(arg);
                    if operator == UnaryOperator::Positive
                        || matches!(
                            arg_data,
                            ExprData::StringLiteral(_)
                                | ExprData::NumericLiteral(_)
                                | ExprData::BigIntLiteral(_)
                                | ExprData::BooleanLiteral(_)
                                | ExprData::NullLiteral(_)
                                | ExprData::UnaryExpression(_)
                                | ExprData::BinaryExpression(_)
                                | ExprData::TemplateLiteral(_)
                                | ExprData::ParenthesizedExpression(_)
                        )
                    {
                        self.fold_unary_arg(ast, node, arg, arg_data, operator)
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
        }
    }

    fn compress_sequence_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        if !(self.options.side_effects || self.options.collapse_vars) {
            return None;
        }
        // A sequence that keeps a reference from being called or
        // deleted as one keeps its items.
        let trimmed = if self.options.side_effects {
            self.trim_sequence(ast, node, reference_position)
        } else {
            None
        };
        if reference_position || !self.options.collapse_vars {
            trimmed
        } else {
            self.collapse_sequence(ast, trimmed.unwrap_or(node), context)
                .or(trimmed)
        }
    }

    fn compress_conditional_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        conditional: ConditionalExpression,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        let removed = if self.options.dead_code {
            self.conditional(ast, node, conditional, reference_position)
        } else {
            None
        };
        removed.or_else(|| {
            self.options
                .conditionals
                .then(|| {
                    self.compress_conditional(ast, node, conditional, context, reference_position)
                })
                .flatten()
        })
    }

    fn compress_logical_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        logical: LogicalExpression,
        context: Context,
        reference_position: bool,
    ) -> Option<Expr> {
        if self.options.dead_code
            && let Some(removed) = self.logical(ast, node, logical, reference_position)
        {
            return Some(removed);
        }
        let operator = logical.operator(ast);
        let mut right = skip_parentheses(ast, logical.right(ast));
        let mut right_data = ast.expr_data(right);
        if let ExprData::LogicalExpression(right_logical) = right_data
            && (self.options.booleans || self.options.conditionals)
            && right_logical.operator(ast) == operator
        {
            flatten_logical_right(ast, logical);
            right = skip_parentheses(ast, logical.right(ast));
            right_data = ast.expr_data(right);
        }
        match right_data {
            ExprData::AssignmentExpression(_)
                if self.options.conditionals && self.options.target >= 2021 =>
            {
                if let Some(expr) = self.logical_assignment(ast, logical) {
                    return Some(expr);
                }
            }
            ExprData::IdentifierReference(_)
                if self.options.booleans || self.options.conditionals =>
            {
                if let Some(expr) =
                    self.compress_duplicate_logical(ast, node, logical, right, reference_position)
                {
                    return Some(expr);
                }
            }
            ExprData::BinaryExpression(right_binary)
                if self.options.comparisons && operator != LogicalOperator::NullishCoalescing =>
            {
                let right_op = right_binary.operator(ast);
                if matches!(
                    right_op,
                    BinaryOperator::Equal
                        | BinaryOperator::NotEqual
                        | BinaryOperator::StrictEqual
                        | BinaryOperator::StrictNotEqual
                        | BinaryOperator::LessThan
                        | BinaryOperator::GreaterThan
                ) && let Some(expr) = self.compress_logical_binary(
                    ast,
                    logical,
                    operator,
                    right_binary,
                    right_op,
                    context,
                ) {
                    return Some(expr);
                }
            }
            _ => {}
        }
        if self.options.booleans && context.unused && operator != LogicalOperator::NullishCoalescing
        {
            return booleans::flip_unused_logical(ast, node, logical);
        }
        None
    }

    /// Simplifies duplicate local reads in `x && x`, `x || x`, `x ?? x`, and
    /// left-associated chains such as `a && x && x` -> `a && x`.
    fn compress_duplicate_logical(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        logical: LogicalExpression,
        right: Expr,
        reference_position: bool,
    ) -> Option<Expr> {
        if !self.candidates.flags.is_local_ref(right.node_id()) {
            return None;
        }
        let left = logical.left(ast);
        let left_inner = skip_parentheses(ast, left);
        if booleans::same_read(ast, &self.candidates.flags, left_inner, right)
            && !self.candidates.flags.is_two_use_func(left_inner.node_id())
        {
            self.removed_reads.borrow_mut().push(right.node_id());
            return Some(Self::kept_branch(ast, node, left, reference_position));
        }
        if let ExprData::LogicalExpression(prev) = ast.expr_data(left_inner)
            && prev.operator(ast) == logical.operator(ast)
        {
            let prev_right = skip_parentheses(ast, prev.right(ast));
            if booleans::same_read(ast, &self.candidates.flags, prev_right, right)
                && !self.candidates.flags.is_two_use_func(prev_right.node_id())
            {
                self.removed_reads.borrow_mut().push(right.node_id());
                return Some(left);
            }
        }
        None
    }

    /// Compresses an expression whose children are final, and whose value
    /// is used as `context` says. Returns the expression that replaces it,
    /// if any.
    fn compress_expr(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        context: Context,
        flags: booleans::Flags,
    ) -> Option<Expr> {
        let reference_position = flags & REFERENCE_POSITION != 0;
        match ast.expr_data(node) {
            ExprData::CallExpression(call) => {
                let callee = call.callee(ast);
                let mut callee_inner = callee;
                let mut callee_data = ast.expr_data(callee_inner);
                while let ExprData::ParenthesizedExpression(parenthesized) = callee_data {
                    callee_inner = parenthesized.expression(ast);
                    callee_data = ast.expr_data(callee_inner);
                }
                match callee_data {
                    ExprData::MemberExpression(member) => {
                        if self.options.pristine_globals
                            && !call.optional(ast)
                            && !member.optional(ast)
                        {
                            self.compress_member_call(ast, node, call, member)
                        } else {
                            None
                        }
                    }
                    ExprData::IdentifierReference(ident) => {
                        if self.options.pristine_globals
                            && ident.name(ast).len() >= 5
                            && !call.optional(ast)
                            && call.type_arguments(ast).is_none()
                            && self
                                .candidates
                                .constructors
                                .contains(callee_inner.node_id())
                        {
                            self.compress_builtin_ident_call(ast, node, call, ident, context)
                        } else if self.options.inline
                            && !self.candidates.wrapper_calls.is_empty()
                            && self.call_param_filter.may_contain(call.node_id())
                            && let Some(&body) = self.candidates.wrapper_calls.get(&call.node_id())
                        {
                            let value = self.inline_wrapper_call(ast, call, body);
                            let value = self.compress_moved(ast, value, context.flags());
                            Some(Self::kept_branch(ast, node, value, reference_position))
                        } else {
                            None
                        }
                    }
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => {
                        let replacement = if self.options.inline {
                            self.compress_call(ast, node, call, context, reference_position)
                        } else {
                            None
                        };
                        if replacement.is_some() {
                            self.mark_arrow_blocked();
                        } else if self.options.arrows && self.options.target >= 2015 {
                            self.iife_to_arrow(ast, call, false);
                        }
                        replacement
                    }
                    ExprData::CallExpression(_) => {
                        if self.options.pristine_globals && !call.optional(ast) {
                            self.unwrap_object_call(ast, call, callee, callee_inner);
                        }
                        let replacement = if self.options.inline {
                            self.compress_call(ast, node, call, context, reference_position)
                        } else {
                            None
                        };
                        if replacement.is_some() {
                            self.mark_arrow_blocked();
                        } else if self.options.arrows && self.options.target >= 2015 {
                            self.iife_to_arrow(ast, call, false);
                        }
                        replacement
                    }
                    _ => None,
                }
            }
            ExprData::IdentifierReference(_) => self.global(ast, node),
            ExprData::MemberExpression(member) => {
                if self.candidates.has_replaced_members
                    && let Some(replacement) = self.global(ast, node)
                {
                    Some(replacement)
                } else if self.options.evaluate && !member.optional(ast) {
                    self.fold_member(ast, node, member, flags)
                        .or_else(|| self.fold_string_member(ast, node, member))
                } else {
                    None
                }
            }
            ExprData::UnaryExpression(unary) => {
                let operator = unary.operator(ast);
                self.compress_unary(ast, node, unary, operator, context)
            }
            ExprData::SequenceExpression(_) => {
                self.compress_sequence_expr(ast, node, context, reference_position)
            }
            ExprData::ConditionalExpression(conditional) => {
                self.compress_conditional_expr(ast, node, conditional, context, reference_position)
            }
            ExprData::LogicalExpression(logical) => {
                self.compress_logical_expr(ast, node, logical, context, reference_position)
            }
            ExprData::BinaryExpression(binary) if self.options.evaluate => {
                self.fold_binary(ast, node, binary)
            }
            ExprData::TemplateLiteral(template) if self.options.evaluate => {
                self.compress_template(ast, node, template)
            }
            ExprData::NewExpression(new) if self.options.pristine_globals => {
                self.compress_new(ast, node, new)
            }
            ExprData::BooleanLiteral(literal) if self.options.booleans => {
                let span = node.span(ast);
                let argument = number(ast, span, if literal.value(ast) { 0.0 } else { 1.0 });
                Some(Expr::UnaryExpression(ast.unary_expression(
                    span,
                    argument,
                    UnaryOperator::LogicalNot,
                )))
            }
            _ => None,
        }
    }
}

/// Whether `types::primitive_type_data(ast, data)` can ever return `Some(_)`.
#[inline(always)]
fn may_have_primitive_type(data: ExprData) -> bool {
    matches!(
        data,
        ExprData::StringLiteral(_)
            | ExprData::TemplateLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::UnaryExpression(_)
            | ExprData::BinaryExpression(_)
            | ExprData::LogicalExpression(_)
            | ExprData::ConditionalExpression(_)
            | ExprData::SequenceExpression(_)
            | ExprData::AssignmentExpression(_)
            | ExprData::ParenthesizedExpression(_)
    )
}

#[cold]
#[inline(never)]
fn flatten_call_arguments(ast: &mut Ast<'_>, args: SubRange<Argument>) -> SubRange<Argument> {
    let mut flat = Vec::with_capacity(args.len());
    for slot in args.iter() {
        let arg = ast.get_node_in_sub_range(slot);
        if let ArgumentData::SpreadElement(spread) = ast.argument_data(arg)
            && let ExprData::ArrayExpression(inner) =
                ast.expr_data(skip_parentheses(ast, spread.argument(ast)))
            && is_dense_array(ast, inner)
        {
            for el_slot in inner.elements(ast).iter() {
                if let Some(el) = ast.get_node_in_sub_range(el_slot) {
                    flat.push(el);
                }
            }
        } else {
            flat.push(arg);
        }
    }
    ast.add_sub_range(flat)
}

/// Whether a statement list cannot be changed by `collapse_list`,
/// `split_trailing`, or `StatementList::compress`.
#[inline]
fn is_inert_statement_list(ast: &Ast<'_>, list: SubRange<Stmt>) -> bool {
    match list.len() {
        0 => true,
        1 => !matches!(
            ast.node_kind(ast.get_node_in_sub_range(list.first().unwrap()).node_id()),
            NodeKind::BlockStatement
                | NodeKind::EmptyStatement
                | NodeKind::VariableDeclaration
                | NodeKind::IfStatement
                | NodeKind::ForStatement
        ),
        _ => false,
    }
}

/// Rotates right-associated logical chains `a && (b && c)` into left-associated
/// `(a && b) && c` (and similarly for `||` and `??`), dropping redundant
/// parentheses while preserving evaluation order and results.
fn flatten_logical_right(ast: &mut Ast<'_>, logical: LogicalExpression) {
    let operator = logical.operator(ast);
    while let ExprData::LogicalExpression(right) =
        ast.expr_data(skip_parentheses(ast, logical.right(ast)))
        && right.operator(ast) == operator
    {
        let a = logical.left(ast);
        let b = right.left(ast);
        let c = right.right(ast);
        right.set_left(ast, a);
        right.set_right(ast, b);
        right.set_span(ast, logical.span(ast));
        flatten_logical_right(ast, right);
        logical.set_left(ast, Expr::LogicalExpression(right));
        logical.set_right(ast, c);
    }
}

fn is_empty_class_constructor(ast: &Ast<'_>, method: swc_next_ecma_ast::MethodDefinition) -> bool {
    method.kind(ast) == MethodDefinitionKind::Constructor
        && !method.computed(ast)
        && !method.r#static(ast)
        && method.decorators(ast).is_empty()
        && {
            let func = method.value(ast);
            let params = func.params(ast);
            params.items(ast).is_empty()
                && params.rest(ast).is_none()
                && func.body(ast).body(ast).is_empty()
        }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::{
        Ast, AstNode, CallExpression, DUMMY_SP, Expr, ExprData, GetSpan, NodeId, NodeKindData,
        Program, SetSpan, StmtData, UnaryOperator,
    };
    use swc_next_ecma_codegen::{Comments, Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    /// Parser options for a script, whose top-level bindings other code can
    /// see, so that test functions are kept.
    fn script_options() -> Options {
        Options {
            source_type: swc_next_ecma_ast::SourceType::Script,
            ..Options::default()
        }
    }

    pub(super) fn parse<'a>(allocator: &'a Allocator, source: &'a str) -> Ast<'a> {
        let result = Parser::init(allocator, source, script_options(), NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        unsafe { result.ast.into_ast() }
    }

    pub(super) fn expression(ast: &Ast<'_>) -> Expr {
        let statement =
            ast.get_node_in_sub_range(ast.root_program().body(ast).iter().next().unwrap());
        let StmtData::ExpressionStatement(statement) = ast.stmt_data(statement) else {
            panic!();
        };
        statement.expression(ast)
    }

    #[test]
    fn source_spans() {
        let allocator = Allocator::new();
        let ast = parse(&allocator, "  true;");
        let span = expression(&ast).span(&ast);
        let compress = CompressOptions {
            side_effects: false,
            ..CompressOptions::default()
        };
        let options = MinifierOptions {
            compress: Some(compress),
            ..MinifierOptions::default()
        };
        let mut ast = ast.into();
        Minifier::minify(&mut ast, options);
        // SAFETY: Only handles from the transformed AST are used below.
        let ast = unsafe { ast.into_ast() };
        let ExprData::UnaryExpression(replacement) = ast.expr_data(expression(&ast)) else {
            panic!();
        };
        assert_eq!(replacement.span(&ast), span);
        assert_eq!(replacement.argument(&ast).span(&ast), span);
    }

    #[test]
    fn parenthesized_operands() {
        let allocator = Allocator::new();
        let options = Options {
            preserve_parens: true,
            ..script_options()
        };
        let result = Parser::init(&allocator, "typeof (x);", options, NoTokenParserConfig).parse();
        let mut ast = result.ast;
        Minifier::minify(&mut ast, MinifierOptions::default());
        // SAFETY: Only handles from the transformed AST are used below.
        let ast = unsafe { ast.into_ast() };
        let ExprData::UnaryExpression(unary) = ast.expr_data(expression(&ast)) else {
            panic!();
        };
        assert_eq!(unary.operator(&ast), UnaryOperator::Typeof);
    }

    pub(super) fn minify_with_comments(source: &str) -> String {
        minify_parsed_with_comments(source, script_options())
    }

    fn minify_parsed_with_comments(source: &str, options: Options) -> String {
        let allocator = Allocator::new();
        let result = Parser::init(&allocator, source, options, NoTokenParserConfig).parse();
        let mut ast = result.ast;
        Minifier::minify(&mut ast, MinifierOptions::default());
        let options = GeneratorOptions {
            minify: true,
            comments: Comments::all(),
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    #[test]
    fn parenthesized_eval() {
        let options = Options {
            preserve_parens: true,
            ..script_options()
        };
        let output =
            minify_parsed_with_comments("function f(local){return ((eval))('local')}", options);
        assert!(output.contains("f(local)"));
    }

    fn minify_preserving_parens(source: &str, compress: CompressOptions) -> String {
        let allocator = Allocator::new();
        let parser = Options {
            preserve_parens: true,
            ..script_options()
        };
        let result = Parser::init(&allocator, source, parser, NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        let options = MinifierOptions {
            compress: Some(compress),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        let generator = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, generator).code
    }

    #[test]
    fn parenthesized_expressions() {
        let default = CompressOptions::default();
        let keep_effects = CompressOptions {
            side_effects: false,
            ..CompressOptions::default()
        };
        let no_eval = CompressOptions {
            evaluate: false,
            ..CompressOptions::default()
        };

        let output = minify_preserving_parens(
            "function f(x){if(x&(8|16))return x&(1<<9)}",
            default.clone(),
        );
        assert_eq!(output, "function f(x){if(x&24)return x&512}");
        assert_eq!(minify_preserving_parens(&output, default.clone()), output);

        let output = minify_preserving_parens("function f(a,b,c){return(a+b)*c}", default.clone());
        assert_eq!(output, "function f(a,b,c){return(a+b)*c}");

        let output = minify_preserving_parens("function f(a){return(a?.b).c}", default.clone());
        assert_eq!(output, "function f(a){return(a?.b).c}");

        let output = minify_preserving_parens("({a:1});", keep_effects.clone());
        assert_eq!(output, "({a:1});");

        let output = minify_preserving_parens("(\"use strict\");", keep_effects.clone());
        assert_eq!(output, "(\"use strict\");");

        let output = minify_preserving_parens("function f(){(\"use strict\");}", keep_effects);
        assert_eq!(output, "function f(){(\"use strict\")}");

        let output = minify_preserving_parens("function f(a){return(-a)**2}", default.clone());
        assert_eq!(output, "function f(a){return(-a)**2}");

        let output = minify_preserving_parens("function f(){return(-1)**2}", no_eval);
        assert_eq!(output, "function f(){return(-1)**2}");

        let output = minify_preserving_parens(
            "function f(){const a={};g(a);const b=(Object.keys(a).length)}",
            default.clone(),
        );
        assert_eq!(output, "function f(){g({})}");

        let output = minify_preserving_parens("export const f=()=>({a:1});", default);
        assert_eq!(output, "export const f=()=>({a:1});");
    }

    #[test]
    fn pure_annotations() {
        let output = minify_with_comments("function f(g){var a=/*#__PURE__*/g.h(1);return 1}");
        assert!(output.ends_with("{return 1}"));

        let output = minify_with_comments("function f(g){/*#__PURE__*/g(h(),1);g()}");
        assert!(output.contains("{h(),") && !output.contains("PURE"));

        let output = minify_with_comments("function f(g){var a=/*@__PURE__*/new g(h());return 1}");
        assert!(output.ends_with("{return h(),1}"));

        let output = minify_with_comments("function f(g){var a=/*#__PURE__*/g(...h);return 1}");
        assert!(output.contains("/* #__PURE__ */"));

        let output = minify_with_comments("function f(g){return /*#__PURE__*/g()}");
        assert!(output.contains("return/* #__PURE__ */"));

        let output = minify_with_comments("function f(g){return /*#__PURE__*/(g())}");
        assert!(output.contains("return/* #__PURE__ */_()"));

        let output = minify_with_comments(
            "function f(){function g(a){return a}return g(/*#__PURE__*/h().i())}",
        );
        assert!(output.contains("return/* #__PURE__ */h().i()"));

        let output =
            minify_with_comments("function f(){var a=/*#__PURE__*/(function(){g()})();return 1}");
        assert!(output.ends_with("{return 1}"));

        let output = minify_with_comments("function f(g){var a=/*#__PURE__*/(g(h()));return 1}");
        assert!(output.ends_with("{return h(),1}"));

        let output = minify_with_comments("function f(g,h){return /*#__PURE__*/(g(), h)()}");
        assert!(output.contains("(_(),"));

        let output = minify_with_comments("function f(g){var a=g();/*#__PURE__*/a.b(h())}");
        assert!(output.ends_with("{_(),h()}"));

        let output =
            minify_with_comments("function f(g){var a=g(1);var b=/*#__PURE__*/g.n(a);return g(2)}");
        assert!(output.ends_with("{return n(1),n(2)}"));

        let output = minify_with_comments("function f(g){var a=g(1);/*#__PURE__*/g.n(a);return 1}");
        assert!(output.ends_with("{return n(1),1}"));

        let output =
            minify_with_comments("function f(c,g,k){return !c ? /*#__PURE__*/g(2) : k(1)}");
        assert!(output.contains(":/* #__PURE__ */"));

        let output =
            minify_with_comments("function f(c,G,k){return !c ? /*#__PURE__*/new G() : k()}");
        assert!(output.contains(":/* #__PURE__ */new "));

        let output = minify_with_comments("function f(g){/*#__PURE__*/h() ? g(1) : g(2)}");
        assert!(output.contains("{/* #__PURE__ */h()?"));

        let output = minify_with_comments("function f(G){/*#__PURE__*/h() ? new G(1) : new G(2)}");
        assert!(output.contains("{/* #__PURE__ */h()?new "));

        let output = minify_with_comments("function f(a,b){/*#__PURE__*/h() ? a.m(1) : b.m(1)}");
        assert!(output.contains("{/* #__PURE__ */h()?") && output.contains(".m(1):"));

        let output = minify_with_comments("function f(g){return /*#__PURE__*/h() ? g(1) : g(2)}");
        assert!(output.contains("return/* #__PURE__ */h()?"));

        let output = minify_with_comments("function f(o){return /*#__PURE__*/o?.m().n}");
        assert!(output.contains("?.m().n"));

        let output = minify_with_comments(
            "function f(){function g(a){return a}return g(/*#__PURE__*/h())?.m().n}",
        );
        assert!(output.contains("(/* #__PURE__ */h())?.m().n"));

        let output = minify_with_comments("function f(){return /*#__PURE__*/(g()?.a)}");
        assert_eq!(output, "function f(){return g()?.a}");

        let output = minify_with_comments("function f(){return /*#__PURE__*/((g()).a)}");
        assert_eq!(output, "function f(){return g().a}");

        let output = minify_with_comments("function f(){return /*#__PURE__*/((g()).h())}");
        assert!(output.contains("return/* #__PURE__ */g().h()"));

        let output = minify_with_comments("function f(){return /*#__PURE__*/((g() /* note */) )}");
        assert!(output.contains("return/* #__PURE__ */g()"));

        let output =
            minify_with_comments("function f(){var a=/*#__PURE__*/((g()).a(),1);return 1}");
        assert!(output.contains("g().a()"));

        let options = Options {
            preserve_parens: false,
            ..script_options()
        };
        let output =
            minify_parsed_with_comments("function f(C){(/*#__PURE__*/new C()).m()}", options);
        let output = minify_parsed_with_comments(&output, options);
        assert!(output.contains(".m()"));

        let options = Options {
            preserve_parens: false,
            ..script_options()
        };
        let output = minify_parsed_with_comments("function f(g){(/*#__PURE__*/g()).h(1)}", options);
        let output = minify_parsed_with_comments(&output, options);
        assert!(output.contains(".h(1)"));

        let allocator = Allocator::new();
        let parsed = Parser::init(
            &allocator,
            "new C();g();",
            Options {
                comments: swc_next_ecma_parser::CommentMode::None,
                ..script_options()
            },
            NoTokenParserConfig,
        )
        .parse();
        let mut ast = parsed.ast;
        ast.with_mut(|ast| {
            let stmts = ast.root_program().body(ast);
            let new_expr = stmts
                .get_node(ast, 0)
                .unwrap()
                .as_expression_statement(ast)
                .unwrap()
                .expression(ast)
                .as_new_expression(ast)
                .unwrap();
            new_expr.set_pure(ast, true);
            let call = stmts
                .get_node(ast, 1)
                .unwrap()
                .as_expression_statement(ast)
                .unwrap()
                .expression(ast)
                .as_call_expression(ast)
                .unwrap();
            call.set_pure(ast, true);
        });
        Minifier::minify(&mut ast, MinifierOptions::default());
        let output = generate(
            &ast,
            GeneratorOptions {
                minify: true,
                comments: Comments::none(),
                ..GeneratorOptions::default()
            },
        )
        .code;
        assert_eq!(output, "");
    }

    #[test]
    fn moved_operand_comments() {
        let output = minify_with_comments("x = typeof /*#__PURE__*/ f() === \"string\";");
        assert_eq!(output, "x=\"string\"==typeof/* #__PURE__ */f();");

        let output = minify_with_comments("x = typeof /*#__PURE__*/ f() === \"undefined\";");
        assert_eq!(output, "x=\"u\"<typeof/* #__PURE__ */f();");

        let output = minify_with_comments("x = typeof /*#__PURE__*/ f() > \"u\";");
        assert_eq!(output, "x=\"u\"<typeof/* #__PURE__ */f();");
    }

    #[test]
    fn collapsed_value_comments() {
        let output = minify_with_comments("function f(g, h) { const a = /*#__PURE__*/ h(); g(a) }");
        assert!(output.contains("=/* #__PURE__ */"));

        let output = minify_with_comments("function f(g, h) { let a; a = /*#__PURE__*/h(); g(a) }");
        assert!(output.contains("=/* #__PURE__ */"));

        let output = minify_with_comments(
            "function f(g, h) { const a = import(/* webpackIgnore: true */ h); g(a) }",
        );
        assert!(output.contains("=import(/* webpackIgnore: true */"));

        let output = minify_with_comments(
            "function f(g, h) { let a; a = import(/* @vite-ignore */ h); g(a) }",
        );
        assert!(output.contains("=import(/* @vite-ignore */"));

        let output = minify_with_comments(
            "function f(g) { /* #__NO_SIDE_EFFECTS__ */ const a = () => g(); a() }",
        );
        assert!(output.contains("/* #__NO_SIDE_EFFECTS__ */let "));
    }

    #[test]
    fn noinline_annotation() {
        let output = minify_with_comments("function f(){function g(){h()}/*@__NOINLINE__*/g()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* @__NOINLINE__ */n()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/* #__NOINLINE__ */g()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* #__NOINLINE__ */n()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/*@__NOINLINE__*/g?.()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* @__NOINLINE__ */n?.()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/*@__NOINLINE__*/(g)()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* @__NOINLINE__ */n()}"
        );

        let output =
            minify_with_comments("function f(){function g(){h()}/* #__NOINLINE__ */(g())}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* #__NOINLINE__ */n()}"
        );

        let output = minify_with_comments(
            "function f(){function g(){return 1}return/* #__NOINLINE__ */(g())}",
        );
        assert_eq!(
            output,
            "function f(){function n(){return 1}return/* #__NOINLINE__ */n()}"
        );

        let output =
            minify_with_comments("function f(){function g(){h()}let a=g;/*@__NOINLINE__*/a()}");
        assert_eq!(
            output,
            "function f(){function n(){h()}/* @__NOINLINE__ */n()}"
        );

        let output =
            minify_with_comments("function f(){const g=()=>h();return/*@__NOINLINE__*/g()}");
        assert_eq!(
            output,
            "function f(){let n=()=>h();return/* @__NOINLINE__ */n()}"
        );

        let output =
            minify_with_comments("function f(){const g=function(){h()};/*@__NOINLINE__*/g()}");
        assert_eq!(
            output,
            "function f(){let n=function(){h()};/* @__NOINLINE__ */n()}"
        );

        let output = minify_with_comments("function f(){function g(){h()}/* note */g()}");
        assert_eq!(output, "function f(){/* note */h()}");

        let output = minify_with_comments(
            "function f(){function g(){return false}if(/*@__NOINLINE__*/g())h()}",
        );
        assert_eq!(
            output,
            "function f(){function n(){return!1}/* @__NOINLINE__ */n()&&h()}"
        );

        let output = minify_with_comments(
            "function f(){function g(){i();return false}if(/*@__NOINLINE__*/g())h();if(g())h()}",
        );
        assert_eq!(
            output,
            "function f(){function n(){return i(),!1}/* @__NOINLINE__ */n()&&h(),n()}"
        );

        let output = minify_with_comments("function f(){return/*@__NOINLINE__*/(()=>1)()}");
        assert_eq!(output, "function f(){return/* @__NOINLINE__ */(()=>1)()}");
    }

    #[test]
    fn moved_function_comments() {
        let output =
            minify_with_comments("function f(g){function h(){return /*#__PURE__*/i()}g(h)}");
        assert!(output.contains("{return/* #__PURE__ */i()}"));

        // The annotation of the removed call is removed too. The kept arrow
        // stays unnamed, as in the conditional.
        let output =
            minify_with_comments("function f(g){const h=false?/*#__PURE__*/i():()=>1;g(h)}");
        assert!(output.contains("=(0,()=>1);"));

        let output =
            minify_with_comments("function f(g){/*#__NO_SIDE_EFFECTS__*/function h(){i()}g(h)}");
        assert!(output.contains("/* #__NO_SIDE_EFFECTS__ */function"));
    }

    /// Minifies `source` with `drop_console` after the `console` call gets
    /// the span of the first call, as a call that a transform generates can.
    fn drop_console_spans(source: &str) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, script_options(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The handles below come from this AST.
        let tree: &mut Ast<'_> = unsafe { ast.ast_mut() };
        let mut calls: Vec<_> = (0..tree.node_count())
            .map(NodeId::from_usize)
            .filter_map(|node| match tree.kind_data(node) {
                NodeKindData::CallExpression(call) => Some(call),
                _ => None,
            })
            .collect();
        calls.sort_by_key(|call| call.span(tree).start);
        let console = calls
            .iter()
            .position(|call| source[call.span(tree).start as usize..].starts_with("console"))
            .unwrap();
        let span = calls[0].span(tree);
        CallExpression::set_span(calls[console], tree, span);
        let compress = CompressOptions {
            drop_console: true,
            ..CompressOptions::default()
        };
        let options = MinifierOptions {
            compress: Some(compress),
            ..MinifierOptions::default()
        };
        Minifier::minify(&mut ast, options);
        let options = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    #[test]
    fn drop_console() {
        let output = drop_console_spans("function f(){const a=\"x\";g(a);console.log(1)}f();");
        assert_eq!(output, "function f(){g(\"x\")}f();");
    }

    /// Minifies `source` after every node loses its source span, as in an
    /// AST from a transform.
    fn minify_spanless(source: &str) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, script_options(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The handles below come from this AST, and a span can be set
        // through a handle of any kind.
        let tree: &mut Ast<'_> = unsafe { ast.ast_mut() };
        for index in 0..tree.node_count() {
            let node = unsafe { Program::from_node_id_unchecked(NodeId::from_usize(index)) };
            node.set_span(tree, DUMMY_SP);
        }
        Minifier::minify(&mut ast, MinifierOptions::default());
        let options = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    #[test]
    fn spanless_dead_code() {
        // The dead branch keeps the live read of `payload`.
        let output = minify_spanless(
            "function read(input) { var payload = [input]; if (false) payload; return payload; }",
        );
        assert!(output.contains("var "));
    }

    /// Minifies `source` without mangling, after `edit` changes the AST as a
    /// transform would.
    fn minify_edited(source: &str, edit: impl FnOnce(&mut Ast<'_>)) -> String {
        let allocator = Allocator::new();
        let result =
            Parser::init(&allocator, source, script_options(), NoTokenParserConfig).parse();
        let mut ast = result.ast;
        // SAFETY: The edit uses only handles from this AST.
        edit(unsafe { ast.ast_mut() });
        let options = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };
        Minifier::minify(&mut ast, options);
        let options = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    /// Replaces each `if` statement in a function body with its consequent.
    /// The `if` statement stays in the arena, detached from the tree.
    fn replace_ifs(ast: &mut Ast<'_>) {
        for index in 0..ast.node_count() {
            let NodeKindData::FunctionBody(body) = ast.kind_data(NodeId::from_usize(index)) else {
                continue;
            };
            let statements = body.body(ast);
            for slot in statements.iter() {
                if let StmtData::IfStatement(statement) =
                    ast.stmt_data(ast.get_node_in_sub_range(slot))
                {
                    let consequent = statement.consequent(ast);
                    statements.replace_slot(ast, slot, consequent);
                }
            }
        }
    }

    /// Gives every read of `name` the span of the first one, as a clone of
    /// a node keeps its span.
    fn share_read_spans(ast: &mut Ast<'_>, name: &str) {
        let mut reads = Vec::new();
        for index in 0..ast.node_count() {
            let node = NodeId::from_usize(index);
            if let NodeKindData::IdentifierReference(read) = ast.kind_data(node)
                && ast.get_utf8(read.name(ast)) == name
            {
                reads.push(read);
            }
        }
        reads.sort_by_key(|read| read.span(ast).start);
        let span = reads[0].span(ast);
        for read in reads {
            read.set_span(ast, span);
        }
    }

    #[test]
    fn edited_dead_code() {
        // The detached `if` statement does not make its consequent dead.
        let output = minify_edited(
            "function read() { var config = [7]; if (false) console.log(config); } read();",
            replace_ifs,
        );
        assert!(output.contains("[7]"));

        // The read in the kept branch is live, though a skipped read has its
        // span.
        let output = minify_edited(
            "function f() { var result = [7]; return false ? result : result[0]; } console.log(f());",
            |ast| share_read_spans(ast, "result"),
        );
        assert!(output.contains("[7]"));

        // Removing the declarator in the dead branch keeps the live read,
        // though the skipped read has its span.
        let output = minify_edited(
            "function f() { var payload = [7]; if (false) { let unused = consume(payload); } return payload[0]; } console.log(f());",
            |ast| share_read_spans(ast, "payload"),
        );
        assert!(output.contains("[7]"));

        // Removing a live declarator that lost its use keeps the live read,
        // though a read in the declarator has its span.
        let output = minify_edited(
            "function f() { var payload = [7]; let unused = () => payload; if (false) unused(); return payload[0]; } console.log(f());",
            |ast| share_read_spans(ast, "payload"),
        );
        assert!(output.contains("[7]"));
    }

    /// Swaps the first two statements of each function body. The statements
    /// keep their spans.
    fn swap_statements(ast: &mut Ast<'_>) {
        for index in 0..ast.node_count() {
            let NodeKindData::FunctionBody(body) = ast.kind_data(NodeId::from_usize(index)) else {
                continue;
            };
            let statements = body.body(ast);
            let slots: Vec<_> = statements.iter().take(2).collect();
            let first = ast.get_node_in_sub_range(slots[0]);
            let second = ast.get_node_in_sub_range(slots[1]);
            statements.replace_slot(ast, slots[0], second);
            statements.replace_slot(ast, slots[1], first);
        }
    }

    #[test]
    fn edited_statement_order() {
        // The read runs before the `var` in the block, though its source
        // offset follows it.
        let output = minify_edited(
            "function f() { { var value = 1; } console.log(value); } f();",
            swap_statements,
        );
        assert!(output.contains("var "));

        let output = minify_edited(
            "function f() { if (1) { var value = 1; } console.log(value); } f();",
            swap_statements,
        );
        assert!(output.contains("var "));

        // The moved statement has no source span.
        let output = minify_edited(
            "function f() { { var value = 1; } console.log(value); } f();",
            |ast| {
                swap_statements(ast);
                clear_first_statement_spans(ast);
            },
        );
        assert!(output.contains("var "));
    }

    /// Removes the span of the first statement of each function body.
    fn clear_first_statement_spans(ast: &mut Ast<'_>) {
        for index in 0..ast.node_count() {
            let NodeKindData::FunctionBody(body) = ast.kind_data(NodeId::from_usize(index)) else {
                continue;
            };
            if let Some(slot) = body.body(ast).iter().next() {
                let statement = ast.get_node_in_sub_range(slot);
                statement.set_span(ast, DUMMY_SP);
            }
        }
    }

    pub(super) fn minify_compress_once(
        source: &str,
        source_type: swc_next_ecma_ast::SourceType,
        compress: CompressOptions,
        preserve_parens: bool,
    ) -> String {
        let allocator = Allocator::new();
        let parse_options = Options {
            source_type,
            preserve_parens,
            comments: swc_next_ecma_parser::CommentMode::Annotations,
            ..Options::default()
        };
        let result = Parser::init(&allocator, source, parse_options, NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        let options = MinifierOptions {
            compress: Some(compress),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                comments: Comments::none(),
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    pub(super) fn minify_compress_source(
        source: &str,
        source_type: swc_next_ecma_ast::SourceType,
        compress: CompressOptions,
    ) -> String {
        let output = minify_compress_once(source, source_type, compress.clone(), false);
        assert_eq!(
            minify_compress_once(&output, source_type, compress, false),
            output
        );
        output
    }

    pub(super) fn minify_compress_with(source: &str, compress: CompressOptions) -> String {
        minify_compress_source(source, swc_next_ecma_ast::SourceType::Script, compress)
    }

    pub(super) fn minify_compress(source: &str) -> String {
        minify_compress_with(source, CompressOptions::default())
    }

    pub(super) fn minify_no_mangle(source: &str) -> String {
        minify_with_compress(source, CompressOptions::default())
    }

    pub(super) fn minify_with_compress(source: &str, compress: CompressOptions) -> String {
        let output = minify_compress_once(
            source,
            swc_next_ecma_ast::SourceType::Script,
            compress.clone(),
            true,
        );
        assert_eq!(
            minify_compress_once(
                &output,
                swc_next_ecma_ast::SourceType::Script,
                compress,
                true
            ),
            output
        );
        output
    }

    pub(super) fn minify_once(source: &str, options: &MinifierOptions) -> String {
        minify_once_with_source_type(source, swc_next_ecma_ast::SourceType::Script, options)
    }

    fn minify_once_with_source_type(
        source: &str,
        source_type: swc_next_ecma_ast::SourceType,
        options: &MinifierOptions,
    ) -> String {
        let allocator = Allocator::new();
        let parse_options = Options {
            source_type,
            preserve_parens: false,
            comments: swc_next_ecma_parser::CommentMode::Annotations,
            ..Options::default()
        };
        let result = Parser::init(&allocator, source, parse_options, NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        Minifier::minify(&mut ast, options.clone());
        let generator_options = GeneratorOptions {
            minify: true,
            comments: Comments::none(),
            ..GeneratorOptions::default()
        };
        generate(&ast, generator_options).code
    }

    pub(super) fn minify_script_stable(source: &str, options: &MinifierOptions) -> String {
        let output =
            minify_once_with_source_type(source, swc_next_ecma_ast::SourceType::Script, options);
        let repeat = MinifierOptions {
            mangle: None,
            ..options.clone()
        };
        assert_eq!(
            minify_once_with_source_type(&output, swc_next_ecma_ast::SourceType::Script, &repeat),
            output
        );
        output
    }

    /// Like `minify_script_stable`, for a strict script. The output leaves
    /// out the `"use strict"` directive.
    pub(super) fn minify_strict_stable(source: &str, options: &MinifierOptions) -> String {
        const DIRECTIVE: &str = "\"use strict\";";
        let output = minify_script_stable(&format!("{DIRECTIVE}{source}"), options);
        output
            .strip_prefix(DIRECTIVE)
            .unwrap_or_else(|| panic!("the directive is kept: {output}"))
            .to_owned()
    }

    pub(super) fn minify_stable(source: &str, options: &MinifierOptions) -> String {
        let output = minify_once(source, options);
        let repeat = MinifierOptions {
            mangle: None,
            ..options.clone()
        };
        assert_eq!(minify_once(&output, &repeat), output);
        output
    }

    /// Minifies `source` with `compress` (no mangling) and asserts single-pass
    /// stability.
    pub(super) fn minify_compress_stable(source: &str, compress: CompressOptions) -> String {
        minify_compress_source(source, swc_next_ecma_ast::SourceType::Script, compress)
    }

    pub(super) fn no_mangle() -> MinifierOptions {
        MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        }
    }

    #[test]
    fn block_unwrap_module_declarations() {
        let no_mangle = no_mangle();

        let output = minify_stable("a: { export default class C {} }", &no_mangle);
        assert_eq!(output, "a:{export default class C{}}");

        let output = minify_stable("a: { export const x = 1; }", &no_mangle);
        assert_eq!(output, "a:{export const x=1}");
    }

    #[test]
    fn empty_class_elements() {
        let no_mangle = no_mangle();

        let output = minify_stable("class A{constructor(){}m(){}}", &no_mangle);
        assert_eq!(output, "class A{m(){}}");

        let output = minify_stable("class A{constructor(x){}m(){}}", &no_mangle);
        assert_eq!(output, "class A{constructor(x){}m(){}}");

        let output = minify_stable("class A extends B{constructor(){}}", &no_mangle);
        assert_eq!(output, "class A extends B{constructor(){}}");

        let output = minify_stable("class A{static{}m(){}}", &no_mangle);
        assert_eq!(output, "class A{m(){}}");

        let output = minify_stable("class A{static{side()}m(){}}", &no_mangle);
        assert_eq!(output, "class A{static{side()}m(){}}");
    }

    #[test]
    fn logical_flattening() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(a,b,c,d){return a&&(b&&(c&&d))}", &no_mangle);
        assert_eq!(output, "function f(a,b,c,d){return a&&b&&c&&d}");

        let output = minify_stable("function f(a,b,c){return a||(b||c)}", &no_mangle);
        assert_eq!(output, "function f(a,b,c){return a||b||c}");

        let output = minify_stable("function f(a,b,c){return a??(b??c)}", &no_mangle);
        assert_eq!(output, "function f(a,b,c){return a??b??c}");
    }

    #[test]
    fn drop_undefined_defaults_and_let_inits() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(x){let{a=void 0,b=1}=x;return[a,b]}", &no_mangle);
        assert_eq!(output, "function f(x){let{a,b=1}=x;return[a,b]}");

        let output = minify_stable(
            "function f(x){let[a=undefined,[b=void 0]=void 0]=x;return[a,b]}",
            &no_mangle,
        );
        assert_eq!(output, "function f(x){let[a,[b]]=x;return[a,b]}");

        let output = minify_stable("function f(x){let a;({a=void 0}=x);return a}", &no_mangle);
        assert_eq!(output, "function f(x){let a;return{a}=x,a}");

        let output = minify_stable("function f({a=void 0}){return a}", &no_mangle);
        assert_eq!(output, "function f({a}){return a}");

        let output = minify_stable("function f(a=void 0){return a}", &no_mangle);
        assert_eq!(output, "function f(a=void 0){return a}");

        let output = minify_stable("function f(x){let{a=void g()}=x;return a}", &no_mangle);
        assert_eq!(output, "function f(x){let{a=void g()}=x;return a}");

        let output = minify_stable("function f(x){let a=void 0;if(x)a=1;return a}", &no_mangle);
        assert_eq!(output, "function f(x){let a;return x&&(a=1),a}");

        let output = minify_stable(
            "function f(x){for(let i=0;i<2;i++){var a=void 0;if(x)a=1;use(a)}}",
            &no_mangle,
        );
        assert_eq!(
            output,
            "function f(x){for(let i=0;i<2;i++){var a=void 0;x&&(a=1),use(a)}}"
        );

        let output = minify_stable("export const a=void 0;export let b=void 0;", &no_mangle);
        assert_eq!(output, "export const a=void 0;export let b;");
    }

    #[test]
    fn duplicate_logical_operands() {
        let no_mangle = no_mangle();

        let output = minify_stable("function f(x){return x&&x}", &no_mangle);
        assert_eq!(output, "function f(x){return x}");

        let output = minify_stable("function f(x){return x||x}", &no_mangle);
        assert_eq!(output, "function f(x){return x}");

        let output = minify_stable("function f(a,x){return a&&x&&x}", &no_mangle);
        assert_eq!(output, "function f(a,x){return a&&x}");

        let output = minify_stable("function f(){return g&&g}", &no_mangle);
        assert_eq!(output, "function f(){return g&&g}");

        let output = minify_stable("function f(x){return delete(x&&x)}", &no_mangle);
        assert_eq!(output, "function f(x){return delete(0,x)}");
    }

    #[test]
    fn self_assignments() {
        let no_mangle = no_mangle();
        let es2015 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2015,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let es2021 = MinifierOptions {
            compress: Some(CompressOptions {
                target: 2021,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let no_eval = MinifierOptions {
            compress: Some(CompressOptions {
                evaluate: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let output = minify_stable("function f(x,y){x=x+y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x+=y}");

        let output = minify_stable("function f(x){x=x|0;return x}", &no_mangle);
        assert_eq!(output, "function f(x){return x|=0}");

        let output = minify_stable("function f(x){x=x>>>0;return x}", &no_mangle);
        assert_eq!(output, "function f(x){return x>>>=0}");

        let output = minify_stable("function f(x,y){x=x-y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x-=y}");

        let output = minify_stable("function f(x,y){x=x*y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x*=y}");

        let output = minify_stable("function f(x,y){x=x/y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x/=y}");

        let output = minify_stable("function f(x,y){x=x%y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x%=y}");

        let output = minify_stable("function f(x,y){x=x<<y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x<<=y}");

        let output = minify_stable("function f(x,y){x=x>>y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x>>=y}");

        let output = minify_stable("function f(x,y){x=x&y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x&=y}");

        let output = minify_stable("function f(x,y){x=x^y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x^=y}");

        let output = minify_stable("function f(x,y){x=x**y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x**=y}");

        let output = minify_stable("function f(x,y){x=x**y;return x}", &es2015);
        assert_eq!(output, "function f(x,y){return x=x**y}");

        let output = minify_stable("function f(x,y){x=x+y;return x}", &no_eval);
        assert_eq!(output, "function f(x,y){return x=x+y}");

        let output = minify_stable("function f(){g=g+1;return g}", &no_mangle);
        assert_eq!(output, "function f(){return g=g+1,g}");

        let output = minify_stable("function f(x,y){eval('');x=x+y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return eval(\"\"),x=x+y,x}");

        let output = minify_stable("function f(x,y){x=y+x;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x=y+x}");

        let output = minify_stable("function f(x,y){x=x||y;return x}", &es2021);
        assert_eq!(output, "function f(x,y){return x||=y}");

        let output = minify_stable("function f(x,y){x=x&&y;return x}", &es2021);
        assert_eq!(output, "function f(x,y){return x&&=y}");

        let output = minify_stable("function f(x,y){x=x??y;return x}", &es2021);
        assert_eq!(output, "function f(x,y){return x??=y}");

        let output = minify_stable("function f(x,y){x=x||y;return x}", &no_mangle);
        assert_eq!(output, "function f(x,y){return x=x||y}");

        let output = minify_stable("function f(y){const x=1;x=x||y;return x}", &es2021);
        assert_eq!(output, "function f(y){const x=1;return x=x||y,x}");

        let output = minify_stable("function f(x){x=x||function(){};return x}", &es2021);
        assert_eq!(output, "function f(x){return x=x||function(){}}");

        let output = minify_stable("function f(){g=g||1;return g}", &es2021);
        assert_eq!(output, "function f(){return g=g||1,g}");
    }

    #[test]
    fn compression_soundness_and_option_gating() {
        let no_mangle = MinifierOptions {
            mangle: None,
            ..MinifierOptions::default()
        };

        let nested_iife = minify_stable("function f(a){return((x)=>((y)=>y+y)(x))(a)}", &no_mangle);
        assert_eq!(nested_iife, "function f(a){return a+a}");

        let var_iife = minify_stable("function f(){var x=get();return((y)=>y+y)(x)}", &no_mangle);
        assert_eq!(var_iife, "function f(){var x=get();return x+x}");

        let extracted_let = minify_stable(
            "function f(x){let a=sideEffect(),b=void 0;if(x)b=1;return b}",
            &no_mangle,
        );
        assert_eq!(
            extracted_let,
            "function f(x){let b=(sideEffect(),void 0);return x&&(b=1),b}"
        );

        let folded_extracted_let = minify_stable(
            "function f(x){let a=false&&sideEffect(),b=void 0;if(x)b=1;return b}",
            &no_mangle,
        );
        assert_eq!(
            folded_extracted_let,
            "function f(x){let b;return x&&(b=1),b}"
        );

        let string_proto_eval = minify_stable(
            "function patch(){eval(\"\")}String.prototype.trim=function(){return\"hacked\"};console.log(\"  hi  \".trim())",
            &no_mangle,
        );
        assert!(string_proto_eval.contains("\"  hi  \".trim()"));

        let sub_neg_zero = minify_stable("function f(x){return x - -0}", &no_mangle);
        assert_eq!(sub_neg_zero, "function f(x){return x- -0}");

        let eval_only = MinifierOptions {
            compress: Some(CompressOptions {
                evaluate: true,
                ..CompressOptions::disabled()
            }),
            mangle: None,
        };
        let self_add = minify_stable("function f(x,y){x=x+y;return x}", &eval_only);
        assert_eq!(self_add, "function f(x,y){x+=y;return x}");

        let bool_only = MinifierOptions {
            compress: Some(CompressOptions {
                booleans: true,
                ..CompressOptions::disabled()
            }),
            mangle: None,
        };
        let dup_logical = minify_stable("function f(x){return x&&x}", &bool_only);
        assert_eq!(dup_logical, "function f(x){return x}");

        let input = "function outer(log){function secret(a){log(a);return 42}var u=/* #__PURE__ */((a)=>secret(a))(sideEffect())}";
        let pure_iife_var = minify_stable(input, &no_mangle);
        assert_eq!(pure_iife_var, "function outer(log){sideEffect()}");

        let input = "var r=/* #__PURE__ */((x)=>x?a.b:1)(1);";
        let pure_iife_live = minify_stable(input, &no_mangle);
        assert_eq!(pure_iife_live, "var r=a.b;");

        let input = "function outer(log){function secret(a){log(a);return 42}var u=[/* #__PURE__ */((a)=>secret(a))(sideEffect())],v={k:/* #__PURE__ */((a)=>secret(a))(other())}}";
        let pure_iife_nested_unused = minify_stable(input, &no_mangle);
        assert_eq!(
            pure_iife_nested_unused,
            "function outer(log){sideEffect(),other()}"
        );
    }

    #[test]
    fn written_inline_promotion_and_unreachable() {
        let no_mangle = MinifierOptions {
            compress: Some(CompressOptions::default()),
            mangle: None,
        };

        let output = minify_stable(
            "function f(){var flag=false,a=1;if(flag)a=2;var b=a+1;if(a===1)ok1();if(b===2)ok2();return b}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return ok1(),ok2(),2}");

        let output = minify_stable(
            "function f(){var a=1;function dead(){a=2}function g(x){}g(dead);return(function(){function w(){return a}return w()+w()})()}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 2}");

        let output = minify_stable(
            "function f(){var flag=true;if(flag){return 1}dead();return 2}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 1}");

        let output = minify_stable(
            "function f(){switch(1){case 1:return 1}dead();return 2}",
            &no_mangle,
        );
        assert_eq!(output, "function f(){return 1}");
    }
}
