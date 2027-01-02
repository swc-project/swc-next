use swc_next_ecma_ast::{
    Ast, Comment, CommentFlags, DeclData, ExportDefaultDeclarationKindData, Expr, ExprData, NodeId,
    NodeKind, NodeKindData, VariableDeclaration,
};

/// 256-entry lookup table for AST node kinds that can directly receive or
/// forward a leading optimizer annotation (`#__PURE__`, `#__NOINLINE__`,
/// `#__NO_SIDE_EFFECTS__`).
static CANDIDATE_KIND_LUT: [u8; 256] = {
    let mut lut = [0u8; 256];
    lut[NodeKind::CallExpression as usize] = 1;
    lut[NodeKind::NewExpression as usize] = 1;
    lut[NodeKind::TaggedTemplateExpression as usize] = 1;
    lut[NodeKind::Function as usize] = 1;
    lut[NodeKind::ArrowFunctionExpression as usize] = 1;
    lut[NodeKind::ParenthesizedExpression as usize] = 1;
    lut[NodeKind::ChainExpression as usize] = 1;
    lut[NodeKind::MemberExpression as usize] = 1;
    lut[NodeKind::TsAsExpression as usize] = 1;
    lut[NodeKind::TsSatisfiesExpression as usize] = 1;
    lut[NodeKind::TsNonNullExpression as usize] = 1;
    lut[NodeKind::TsTypeAssertion as usize] = 1;
    lut[NodeKind::TsInstantiationExpression as usize] = 1;
    lut[NodeKind::VariableDeclaration as usize] = 1;
    lut[NodeKind::ExportNamedDeclaration as usize] = 1;
    lut[NodeKind::ExportDefaultDeclaration as usize] = 1;
    lut
};

struct AnnotationGroup {
    offset: u32,
    flags: CommentFlags,
    comment_start: u32,
    comment_end: u32,
    /// `(span.end, node_index, node_id)` of the outermost candidate at `offset`.
    target: Option<(u32, u32, NodeId)>,
}

#[inline(always)]
const fn bloom_word_and_mask(offset: u32) -> (usize, u64) {
    let h = offset.wrapping_mul(0x9e37_79b9);
    let word = (h >> 23) as usize; // 9 bits -> 512 words (4 KiB, L1d-resident)
    let bit1 = (h >> 17) & 63;
    let bit2 = (h >> 11) & 63;
    (word, (1u64 << bit1) | (1u64 << bit2))
}

/// Binds `/* #__PURE__ */`, `/* #__NOINLINE__ */`, and
/// `/* #__NO_SIDE_EFFECTS__ */` comments onto their target AST nodes before
/// parenthesized nodes are stripped.
///
/// Runs as a self-contained post-parse pass over the flat SoA node storage so
/// grammar productions carry zero annotation-tracking hooks.
pub(crate) fn bind_annotations(ast: &mut Ast<'_>, comments: &mut [Comment]) {
    let mut groups: Vec<AnnotationGroup> = Vec::new();
    let mut bloom = [0u64; 512]; // 32,768-bit (4 KiB) L1-resident filter
    let mut needs_sort = false;

    for (index, comment) in comments.iter().enumerate() {
        let comment_flags = comment.flags();
        if !comment_flags.is_annotation() {
            continue;
        }
        let offset = comment.attached_to;
        let (word, mask) = bloom_word_and_mask(offset);
        bloom[word] |= mask;

        let idx = index as u32;
        if let Some(last) = groups.last_mut() {
            if last.offset == offset {
                last.flags = last.flags.union(comment_flags);
                last.comment_end = idx + 1;
                continue;
            }
            if offset < last.offset {
                needs_sort = true;
            }
        }
        groups.push(AnnotationGroup {
            offset,
            flags: comment_flags,
            comment_start: idx,
            comment_end: idx + 1,
            target: None,
        });
    }

    if groups.is_empty() {
        return;
    }

    if needs_sort {
        groups.sort_unstable_by_key(|group| group.offset);
        let mut write = 0usize;
        for read in 1..groups.len() {
            if groups[write].offset == groups[read].offset {
                groups[write].flags = groups[write].flags.union(groups[read].flags);
                groups[write].comment_start =
                    groups[write].comment_start.min(groups[read].comment_start);
                groups[write].comment_end = groups[write].comment_end.max(groups[read].comment_end);
            } else {
                write += 1;
                if write != read {
                    groups.swap(write, read);
                }
            }
        }
        groups.truncate(write + 1);
    }

    let spans = ast.node_spans();
    let kinds = ast.node_kinds();
    for (idx, &span) in spans.iter().enumerate() {
        let (word, mask) = bloom_word_and_mask(span.start);
        if (bloom[word] & mask) != mask {
            continue;
        }
        let id = NodeId::from_raw_unchecked(idx as u32);
        if span.end <= span.start || CANDIDATE_KIND_LUT[kinds[id] as usize] == 0 {
            continue;
        }
        if let Ok(pos) = groups.binary_search_by_key(&span.start, |group| group.offset) {
            let group = &mut groups[pos];
            // Prefer the outermost candidate starting at `offset`: larger
            // `span.end`, breaking ties (e.g. `ChainExpression` wrapping
            // `CallExpression`) by larger arena index because outer nodes are
            // allocated after their children.
            let replace = match group.target {
                None => true,
                Some((best_end, best_idx, _)) => {
                    span.end > best_end || (span.end == best_end && (idx as u32) > best_idx)
                }
            };
            if replace {
                group.target = Some((span.end, idx as u32, id));
            }
        }
    }

    for group in groups {
        let Some((_, _, target_id)) = group.target else {
            continue;
        };
        let flags = group.flags;
        let mut bound_pure = false;

        match ast.kind_data(target_id) {
            NodeKindData::VariableDeclaration(var_decl) => {
                if flags.contains(CommentFlags::NO_SIDE_EFFECTS)
                    && let Some(fn_expr) = fn_target_from_var_decl(ast, var_decl)
                {
                    mark_no_side_effects(ast, fn_expr);
                }
            }
            NodeKindData::ExportNamedDeclaration(export) => {
                if flags.contains(CommentFlags::NO_SIDE_EFFECTS)
                    && let Some(decl) = export.declaration(ast)
                {
                    match ast.decl_data(decl) {
                        DeclData::Function(func) => func.set_no_side_effects(ast, true),
                        DeclData::VariableDeclaration(var_decl) => {
                            if let Some(fn_expr) = fn_target_from_var_decl(ast, var_decl) {
                                mark_no_side_effects(ast, fn_expr);
                            }
                        }
                        _ => {}
                    }
                }
            }
            NodeKindData::ExportDefaultDeclaration(export) => {
                if flags.contains(CommentFlags::NO_SIDE_EFFECTS) {
                    match ast.export_default_declaration_kind_data(export.declaration(ast)) {
                        ExportDefaultDeclarationKindData::Function(func) => {
                            func.set_no_side_effects(ast, true);
                        }
                        ExportDefaultDeclarationKindData::Expr(expr) => {
                            if let Some(fn_expr) = unwrap_function_expr(ast, expr) {
                                mark_no_side_effects(ast, fn_expr);
                            }
                        }
                        _ => {}
                    }
                }
            }
            kind_data => {
                let Some(target) = candidate_expr(kind_data) else {
                    continue;
                };
                if flags.intersects(CommentFlags::PURE.union(CommentFlags::NOINLINE))
                    && let Some(resolved) = resolve_expr_target(ast, target)
                {
                    match ast.expr_data(resolved) {
                        ExprData::CallExpression(call) => {
                            if flags.contains(CommentFlags::PURE) {
                                call.set_pure(ast, true);
                                bound_pure = true;
                            }
                            if flags.contains(CommentFlags::NOINLINE) {
                                call.set_noinline(ast, true);
                            }
                        }
                        ExprData::NewExpression(new_expr) if flags.contains(CommentFlags::PURE) => {
                            new_expr.set_pure(ast, true);
                            bound_pure = true;
                        }
                        ExprData::TaggedTemplateExpression(tagged)
                            if flags.contains(CommentFlags::PURE) =>
                        {
                            tagged.set_pure(ast, true);
                            bound_pure = true;
                        }
                        _ => {}
                    }
                }
                if flags.contains(CommentFlags::NO_SIDE_EFFECTS)
                    && let Some(fn_expr) = unwrap_function_expr(ast, target)
                {
                    mark_no_side_effects(ast, fn_expr);
                }
            }
        }

        if bound_pure {
            for comment in &mut comments[group.comment_start as usize..group.comment_end as usize] {
                if comment.attached_to == group.offset
                    && comment.flags().contains(CommentFlags::PURE)
                {
                    comment.mark_pure_bound();
                }
            }
        }
    }
}

#[inline]
fn candidate_expr(kind_data: NodeKindData) -> Option<Expr> {
    Some(match kind_data {
        NodeKindData::CallExpression(e) => Expr::CallExpression(e),
        NodeKindData::NewExpression(e) => Expr::NewExpression(e),
        NodeKindData::TaggedTemplateExpression(e) => Expr::TaggedTemplateExpression(e),
        NodeKindData::Function(e) => Expr::Function(e),
        NodeKindData::ArrowFunctionExpression(e) => Expr::ArrowFunctionExpression(e),
        NodeKindData::ParenthesizedExpression(e) => Expr::ParenthesizedExpression(e),
        NodeKindData::ChainExpression(e) => Expr::ChainExpression(e),
        NodeKindData::MemberExpression(e) => Expr::MemberExpression(e),
        NodeKindData::TsAsExpression(e) => Expr::TsAsExpression(e),
        NodeKindData::TsSatisfiesExpression(e) => Expr::TsSatisfiesExpression(e),
        NodeKindData::TsNonNullExpression(e) => Expr::TsNonNullExpression(e),
        NodeKindData::TsTypeAssertion(e) => Expr::TsTypeAssertion(e),
        NodeKindData::TsInstantiationExpression(e) => Expr::TsInstantiationExpression(e),
        _ => return None,
    })
}

#[inline]
fn mark_no_side_effects(ast: &mut Ast<'_>, fn_expr: Expr) {
    match ast.expr_data(fn_expr) {
        ExprData::Function(func) => func.set_no_side_effects(ast, true),
        ExprData::ArrowFunctionExpression(arrow) => arrow.set_no_side_effects(ast, true),
        _ => unreachable!(),
    }
}

#[inline]
fn unwrap_ts_expr(ast: &Ast<'_>, expr: Expr) -> Option<Expr> {
    match ast.expr_data(expr) {
        ExprData::TsAsExpression(ts) => Some(ts.expression(ast)),
        ExprData::TsSatisfiesExpression(ts) => Some(ts.expression(ast)),
        ExprData::TsNonNullExpression(ts) => Some(ts.expression(ast)),
        ExprData::TsTypeAssertion(ts) => Some(ts.expression(ast)),
        ExprData::TsInstantiationExpression(ts) => Some(ts.expression(ast)),
        _ => None,
    }
}

fn resolve_expr_target(ast: &Ast<'_>, mut expr: Expr) -> Option<Expr> {
    let mut grouped = false;
    loop {
        if let Some(inner) = unwrap_ts_expr(ast, expr) {
            expr = inner;
            continue;
        }
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(paren) => {
                grouped = true;
                expr = paren.expression(ast);
            }
            ExprData::ChainExpression(chain) => {
                let root = chain.expression(ast);
                if matches!(ast.expr_data(root), ExprData::CallExpression(_)) {
                    return Some(root);
                }
                if grouped {
                    return None;
                }
                expr = first_optional_base(ast, root);
            }
            ExprData::MemberExpression(member) if !grouped => {
                expr = member.object(ast);
            }
            _ => return Some(expr),
        }
    }
}

fn unwrap_function_expr(ast: &Ast<'_>, mut expr: Expr) -> Option<Expr> {
    loop {
        if let Some(inner) = unwrap_ts_expr(ast, expr) {
            expr = inner;
            continue;
        }
        match ast.expr_data(expr) {
            ExprData::ParenthesizedExpression(paren) => expr = paren.expression(ast),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) => return Some(expr),
            _ => return None,
        }
    }
}

fn fn_target_from_var_decl(ast: &Ast<'_>, decl: VariableDeclaration) -> Option<Expr> {
    let first = decl.declarators(ast).get_node(ast, 0)?;
    unwrap_function_expr(ast, first.init(ast)?)
}

fn first_optional_base(ast: &Ast<'_>, root: Expr) -> Expr {
    let mut cur = root;
    let mut target = root;
    loop {
        let (inner, optional) = match ast.expr_data(cur) {
            ExprData::MemberExpression(m) => (m.object(ast), m.optional(ast)),
            ExprData::CallExpression(c) => (c.callee(ast), c.optional(ast)),
            _ => match unwrap_ts_expr(ast, cur) {
                Some(inner) => (inner, false),
                None => break,
            },
        };
        cur = inner;
        if optional {
            target = inner;
        }
    }
    target
}
