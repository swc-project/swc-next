#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_program(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.program(
        decode_span(span),
        SubRange::empty(),
        SubRange::empty(),
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_program_get_directives(ctx: &Ast<'static>, node: u32) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { Program::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .directives(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_program_set_directives(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { Program::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_directives(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_program_get_body(ctx: &Ast<'static>, node: u32) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { Program::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_program_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { Program::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_body(ctx, {
        let (start, end) = unpack(value);
        unsafe {
            repr::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_program_get_hashbang(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { Program::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.hashbang(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_program_set_hashbang(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Program::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_hashbang(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            Hashbang::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_super(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.super_(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_this_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.this_expression(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_string_literal(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.string_literal(
        decode_span(span),
        unsafe { repr::wtf8_from_raw(0) },
        unsafe { repr::utf8_from_raw(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_string_literal_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::wtf8_to_raw(
        unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .value(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_string_literal_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe { repr::wtf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_string_literal_get_raw(ctx: &Ast<'static>, node: u32) -> u64 {
    repr::utf8_to_raw(
        unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.raw(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_string_literal_set_raw(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_raw(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_numeric_literal(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.numeric_literal(decode_span(span), 0.0, None)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_numeric_literal_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    (unsafe { NumericLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.value(ctx))
        .to_bits()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_numeric_literal_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { NumericLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, f64::from_bits(value));
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_numeric_literal_get_raw(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    (unsafe { NumericLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.raw(ctx))
        .map_or(u64::MAX, repr::utf8_to_raw)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_numeric_literal_set_raw(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { NumericLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_raw(
        ctx,
        (value != u64::MAX).then(|| unsafe { repr::utf8_from_raw(value) }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_big_int_literal(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.big_int_literal(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_big_int_literal_get_raw(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { BigIntLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.raw(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_big_int_literal_set_raw(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { BigIntLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_raw(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_boolean_literal(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.boolean_literal(decode_span(span), false)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_boolean_literal_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { BooleanLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .value(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_boolean_literal_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BooleanLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_null_literal(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.null_literal(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_reg_exp_literal(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.reg_exp_literal(
        decode_span(span),
        unsafe { repr::utf8_from_raw(0) },
        unsafe { repr::utf8_from_raw(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_reg_exp_literal_get_pattern(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { RegExpLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .pattern(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_reg_exp_literal_set_pattern(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { RegExpLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_pattern(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_reg_exp_literal_get_flags(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { RegExpLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .flags(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_reg_exp_literal_set_flags(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { RegExpLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_flags(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_template_literal(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.template_literal(decode_span(span), SubRange::empty(), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_literal_get_quasis(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TemplateLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .quasis(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_literal_set_quasis(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TemplateLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_quasis(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_literal_get_expressions(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TemplateLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .expressions(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_literal_set_expressions(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TemplateLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expressions(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_template_element(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.template_element(
        decode_span(span),
        unsafe { repr::wtf8_from_raw(0) },
        unsafe { repr::utf8_from_raw(0) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_get_cooked(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::wtf8_to_raw(
        unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .cooked(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_set_cooked(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_cooked(ctx, unsafe { repr::wtf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_get_raw(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .raw(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_set_raw(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_raw(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_get_tail(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .tail(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_set_tail(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_tail(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_get_is_cooked_undefined(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .is_cooked_undefined(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_template_element_set_is_cooked_undefined(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TemplateElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_is_cooked_undefined(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_identifier_reference(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.identifier_reference(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_identifier_reference_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { IdentifierReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .name(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_identifier_reference_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { IdentifierReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_private_identifier(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.private_identifier(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_private_identifier_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { PrivateIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .name(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_private_identifier_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { PrivateIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_binding_identifier(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.binding_identifier(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_identifier_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .name(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_identifier_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_identifier_name(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.identifier_name(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_identifier_name_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .name(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_identifier_name_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_label_identifier(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.label_identifier(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_label_identifier_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { LabelIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .name(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_label_identifier_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { LabelIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_assignment_pattern(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.assignment_pattern(
        decode_span(span),
        unsafe { BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_pattern_get_left(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { AssignmentPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .left(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_pattern_set_left(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { AssignmentPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_left(ctx, unsafe {
            BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_pattern_get_right(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { AssignmentPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .right(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_pattern_set_right(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { AssignmentPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_right(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_binding_rest_element(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.binding_rest_element(decode_span(span), unsafe {
        BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_rest_element_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { BindingRestElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_rest_element_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BindingRestElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_array_pattern(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.array_pattern(decode_span(span), SubRange::empty(), None)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_array_pattern_get_elements(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { ArrayPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .elements(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_array_pattern_set_elements(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ArrayPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_elements(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_array_pattern_get_rest(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { ArrayPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.rest(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_array_pattern_set_rest(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrayPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_rest(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            BindingRestElement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_object_pattern(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.object_pattern(decode_span(span), SubRange::empty(), None)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_pattern_get_properties(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { ObjectPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .properties(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_pattern_set_properties(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ObjectPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_properties(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_pattern_get_rest(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ObjectPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.rest(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_pattern_set_rest(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ObjectPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_rest(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            BindingRestElement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_binding_property(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.binding_property(
        decode_span(span),
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.key(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .value(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe {
            BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_get_shorthand(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .shorthand(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_set_shorthand(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_shorthand(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binding_property_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BindingProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_binary_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.binary_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, BinaryOperator>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binary_expression_get_left(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { BinaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .left(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binary_expression_set_left(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BinaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_left(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binary_expression_get_right(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { BinaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .right(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binary_expression_set_right(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BinaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_right(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binary_expression_get_operator(
    ctx: &Ast<'static>,
    node: u32,
) -> BinaryOperator {
    unsafe { BinaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .operator(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_binary_expression_set_operator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: BinaryOperator,
) {
    unsafe { BinaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_operator(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_logical_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.logical_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, LogicalOperator>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_logical_expression_get_left(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { LogicalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .left(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_logical_expression_set_left(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { LogicalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_left(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_logical_expression_get_right(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { LogicalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .right(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_logical_expression_set_right(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { LogicalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_right(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_logical_expression_get_operator(
    ctx: &Ast<'static>,
    node: u32,
) -> LogicalOperator {
    unsafe { LogicalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .operator(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_logical_expression_set_operator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: LogicalOperator,
) {
    unsafe { LogicalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_operator(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_conditional_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.conditional_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_conditional_expression_get_test(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ConditionalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .test(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_conditional_expression_set_test(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ConditionalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_test(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_conditional_expression_get_consequent(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ConditionalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .consequent(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_conditional_expression_set_consequent(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ConditionalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_consequent(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_conditional_expression_get_alternate(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ConditionalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .alternate(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_conditional_expression_set_alternate(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ConditionalExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_alternate(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_unary_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.unary_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, UnaryOperator>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_unary_expression_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { UnaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_unary_expression_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { UnaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_unary_expression_get_operator(
    ctx: &Ast<'static>,
    node: u32,
) -> UnaryOperator {
    unsafe { UnaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .operator(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_unary_expression_set_operator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: UnaryOperator,
) {
    unsafe { UnaryExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_operator(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_update_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.update_expression(
        decode_span(span),
        unsafe {
            SimpleAssignmentTarget::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
        },
        unsafe { std::mem::transmute::<u8, UpdateOperator>(0) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_update_expression_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { UpdateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_update_expression_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { UpdateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            SimpleAssignmentTarget::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_update_expression_get_operator(
    ctx: &Ast<'static>,
    node: u32,
) -> UpdateOperator {
    unsafe { UpdateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .operator(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_update_expression_set_operator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: UpdateOperator,
) {
    unsafe { UpdateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_operator(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_update_expression_get_prefix(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { UpdateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .prefix(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_update_expression_set_prefix(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { UpdateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_prefix(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_assignment_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.assignment_expression(
        decode_span(span),
        unsafe { AssignmentTarget::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, AssignmentOperator>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_expression_get_left(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { AssignmentExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .left(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_expression_set_left(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { AssignmentExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_left(ctx, unsafe {
            AssignmentTarget::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_expression_get_right(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { AssignmentExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .right(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_expression_set_right(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { AssignmentExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_right(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_expression_get_operator(
    ctx: &Ast<'static>,
    node: u32,
) -> AssignmentOperator {
    unsafe { AssignmentExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .operator(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_assignment_expression_set_operator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: AssignmentOperator,
) {
    unsafe { AssignmentExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_operator(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_variable_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.variable_declaration(
        decode_span(span),
        unsafe { std::mem::transmute::<u8, VariableKind>(0) },
        SubRange::empty(),
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declaration_get_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> VariableKind {
    unsafe { VariableDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declaration_set_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: VariableKind,
) {
    unsafe { VariableDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declaration_get_declarators(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                VariableDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .declarators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declaration_set_declarators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { VariableDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declarators(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declaration_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { VariableDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declaration_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { VariableDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_variable_declarator(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.variable_declarator(
        decode_span(span),
        unsafe { BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .id(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_get_init(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .init(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_set_init(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_init(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_get_definite(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .definite(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_variable_declarator_set_definite(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { VariableDeclarator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_definite(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_if_statement(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.if_statement(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_if_statement_get_test(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { IfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.test(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_if_statement_set_test(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { IfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_test(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_if_statement_get_consequent(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { IfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .consequent(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_if_statement_set_consequent(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { IfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_consequent(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_if_statement_get_alternate(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { IfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .alternate(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_if_statement_set_alternate(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { IfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_alternate(
        ctx,
        (value != u32::MAX)
            .then(|| unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value)) }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_switch_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.switch_statement(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        SubRange::empty(),
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_statement_get_discriminant(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { SwitchStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .discriminant(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_statement_set_discriminant(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { SwitchStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_discriminant(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_statement_get_cases(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { SwitchStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .cases(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_statement_set_cases(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { SwitchStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_cases(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_switch_case(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.switch_case(decode_span(span), None, SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_case_get_test(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { SwitchCase::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.test(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_case_set_test(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { SwitchCase::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_test(
        ctx,
        (value != u32::MAX)
            .then(|| unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value)) }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_case_get_consequent(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { SwitchCase::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .consequent(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_switch_case_set_consequent(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { SwitchCase::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_consequent(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_for_statement(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.for_statement(decode_span(span), None, None, None, unsafe {
        Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_get_init(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.init(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_set_init(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_init(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            ForStatementInit::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_get_test(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.test(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_set_test(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_test(
        ctx,
        (value != u32::MAX)
            .then(|| unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value)) }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_get_update(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.update(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_set_update(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_update(
        ctx,
        (value != u32::MAX)
            .then(|| unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value)) }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_get_body(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_for_in_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.for_in_statement(
        decode_span(span),
        unsafe { ForStatementLeft::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_in_statement_get_left(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ForInStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.left(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_in_statement_set_left(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForInStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_left(ctx, unsafe {
            ForStatementLeft::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_in_statement_get_right(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ForInStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.right(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_in_statement_set_right(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForInStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_right(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_in_statement_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ForInStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_in_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForInStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_for_of_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.for_of_statement(
        decode_span(span),
        unsafe { ForStatementLeft::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_get_left(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.left(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_set_left(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_left(ctx, unsafe {
            ForStatementLeft::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_get_right(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.right(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_set_right(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_right(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_get_await(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#await(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_for_of_statement_set_await(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ForOfStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_await(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_try_statement(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.try_statement(
        decode_span(span),
        unsafe { BlockStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_try_statement_get_block(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TryStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.block(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_try_statement_set_block(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TryStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_block(ctx, unsafe {
            BlockStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_try_statement_get_handler(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TryStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.handler(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_try_statement_set_handler(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TryStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_handler(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            CatchClause::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_try_statement_get_finalizer(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TryStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .finalizer(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_try_statement_set_finalizer(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TryStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_finalizer(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                BlockStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_catch_clause(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.catch_clause(decode_span(span), None, None, unsafe {
        BlockStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_catch_clause_get_param(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { CatchClause::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.param(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_catch_clause_set_param(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CatchClause::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_param(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            BindingPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_catch_clause_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { CatchClause::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_catch_clause_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CatchClause::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_catch_clause_get_body(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { CatchClause::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_catch_clause_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CatchClause::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            BlockStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_break_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.break_statement(decode_span(span), None).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_break_statement_get_label(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { BreakStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.label(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_break_statement_set_label(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { BreakStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_label(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            LabelIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_continue_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.continue_statement(decode_span(span), None)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_continue_statement_get_label(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ContinueStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .label(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_continue_statement_set_label(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ContinueStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_label(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                LabelIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_labeled_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.labeled_statement(
        decode_span(span),
        unsafe { LabelIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_labeled_statement_get_label(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { LabeledStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .label(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_labeled_statement_set_label(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { LabeledStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_label(ctx, unsafe {
            LabelIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_labeled_statement_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { LabeledStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .body(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_labeled_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { LabeledStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.expression_statement(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_expression_statement_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExpressionStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_expression_statement_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExpressionStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_return_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.return_statement(decode_span(span), None)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_return_statement_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ReturnStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_return_statement_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ReturnStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_throw_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.throw_statement(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_throw_statement_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ThrowStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_throw_statement_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ThrowStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_debugger_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.debugger_statement(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_empty_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.empty_statement(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_directive(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.directive(
        decode_span(span),
        unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { repr::utf8_from_raw(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_directive_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { Directive::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.expression(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_directive_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Directive::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_directive_get_value(ctx: &Ast<'static>, node: u32) -> u64 {
    repr::utf8_to_raw(
        unsafe { Directive::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.value(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_directive_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { Directive::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_decorator(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.decorator(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_decorator_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { Decorator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.expression(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_decorator_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Decorator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_class(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.class(
        decode_span(span),
        unsafe { std::mem::transmute::<u8, ClassType>(0) },
        SubRange::empty(),
        None,
        None,
        None,
        None,
        SubRange::empty(),
        unsafe { ClassBody::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_class_type(
    ctx: &Ast<'static>,
    node: u32,
) -> ClassType {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.class_type(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_class_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: ClassType,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_class_type(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_decorators(ctx: &Ast<'static>, node: u32) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .decorators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_decorators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_decorators(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_id(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.id(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_id(ctx: &mut Ast<'static>, node: u32, value: u32) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_id(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_type_parameters(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_super_class(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.super_class(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_super_class(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_super_class(
        ctx,
        (value != u32::MAX)
            .then(|| unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value)) }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_super_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .super_type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_super_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_super_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_implements(ctx: &Ast<'static>, node: u32) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .implements(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_implements(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_implements(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_body(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            ClassBody::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_abstract(ctx: &Ast<'static>, node: u32) -> u32 {
    u32::from(
        unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.r#abstract(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_abstract(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_abstract(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_get_declare(ctx: &Ast<'static>, node: u32) -> u32 {
    u32::from(
        unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Class::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_class_body(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.class_body(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_body_get_body(ctx: &Ast<'static>, node: u32) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { ClassBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .body(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_class_body_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ClassBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_body(ctx, {
        let (start, end) = unpack(value);
        unsafe {
            repr::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_method_definition(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.method_definition(
        decode_span(span),
        SubRange::empty(),
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, MethodDefinitionKind>(0) },
        false,
        false,
        false,
        false,
        false,
        unsafe { std::mem::transmute::<u8, Accessibility>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_decorators(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .decorators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_decorators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_decorators(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.key(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .value(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe {
            Function::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> MethodDefinitionKind {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: MethodDefinitionKind,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_static(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#static(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_static(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_static(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_override(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#override(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_override(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_override(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_abstract(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#abstract(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_abstract(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_abstract(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_get_accessibility(
    ctx: &Ast<'static>,
    node: u32,
) -> Accessibility {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .accessibility(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_method_definition_set_accessibility(
    ctx: &mut Ast<'static>,
    node: u32,
    value: Accessibility,
) {
    unsafe { MethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_accessibility(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_property_definition(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.property_definition(
        decode_span(span),
        SubRange::empty(),
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        false,
        unsafe { std::mem::transmute::<u8, Accessibility>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_decorators(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .decorators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_decorators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_decorators(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .key(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .value(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_static(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#static(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_static(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_static(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_accessor(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .accessor(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_accessor(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_accessor(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_override(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#override(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_override(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_override(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_definite(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .definite(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_definite(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_definite(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_readonly(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .readonly(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_readonly(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_readonly(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_abstract(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#abstract(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_abstract(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_abstract(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_get_accessibility(
    ctx: &Ast<'static>,
    node: u32,
) -> Accessibility {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .accessibility(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_property_definition_set_accessibility(
    ctx: &mut Ast<'static>,
    node: u32,
    value: Accessibility,
) {
    unsafe { PropertyDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_accessibility(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_static_block(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.static_block(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_static_block_get_body(ctx: &Ast<'static>, node: u32) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { StaticBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .body(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_static_block_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { StaticBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_body(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_function(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.function(
        decode_span(span),
        unsafe { std::mem::transmute::<u8, FunctionType>(0) },
        None,
        None,
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        unsafe { FunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_function_type(
    ctx: &Ast<'static>,
    node: u32,
) -> FunctionType {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.function_type(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_function_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: FunctionType,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_function_type(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_id(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.id(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_id(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_this_param(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.this_param(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_this_param(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_this_param(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            TsThisParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_params(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.params(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, unsafe {
            FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.return_type(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_return_type(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_body(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            FunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_generator(ctx: &Ast<'static>, node: u32) -> u32 {
    u32::from(
        unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .generator(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_generator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_generator(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_async(ctx: &Ast<'static>, node: u32) -> u32 {
    u32::from(
        unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.r#async(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_async(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_async(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_get_no_side_effects(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .no_side_effects(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_set_no_side_effects(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { Function::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_no_side_effects(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_function_body(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.function_body(decode_span(span), SubRange::empty(), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_body_get_directives(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { FunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .directives(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_body_set_directives(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { FunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_directives(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_body_get_body(ctx: &Ast<'static>, node: u32) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { FunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .body(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_function_body_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { FunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_body(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_block_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.block_statement(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_block_statement_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { BlockStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .body(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_block_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { BlockStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_body(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_while_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.while_statement(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_while_statement_get_test(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { WhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.test(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_while_statement_set_test(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { WhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_test(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_while_statement_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { WhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_while_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { WhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_do_while_statement(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.do_while_statement(
        decode_span(span),
        unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_do_while_statement_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { DoWhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .body(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_do_while_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { DoWhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_do_while_statement_get_test(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { DoWhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .test(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_do_while_statement_set_test(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { DoWhileStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_test(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_with_statement(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.with_statement(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_with_statement_get_object(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { WithStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.object(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_with_statement_set_object(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { WithStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_object(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_with_statement_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { WithStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.body(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_with_statement_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { WithStatement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            Stmt::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_formal_parameters(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.formal_parameters(decode_span(span), SubRange::empty(), None, unsafe {
        std::mem::transmute::<u8, FormalParameterKind>(0)
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameters_get_items(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .items(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameters_set_items(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_items(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameters_get_rest(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .rest(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameters_set_rest(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_rest(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            FormalParameterRest::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameters_get_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> FormalParameterKind {
    unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameters_set_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: FormalParameterKind,
) {
    unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_formal_parameter(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.formal_parameter(
        decode_span(span),
        SubRange::empty(),
        unsafe {
            FormalParameterPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
        },
        None,
        None,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_get_decorators(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .decorators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_set_decorators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_decorators(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_get_pattern(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .pattern(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_set_pattern(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_pattern(ctx, unsafe {
            FormalParameterPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_get_initializer(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .initializer(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_set_initializer(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_initializer(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_formal_parameter_rest(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.formal_parameter_rest(
        decode_span(span),
        SubRange::empty(),
        unsafe {
            FormalParameterPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
        },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_rest_get_decorators(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                FormalParameterRest::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .decorators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_rest_set_decorators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { FormalParameterRest::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_decorators(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_rest_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { FormalParameterRest::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_rest_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { FormalParameterRest::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            FormalParameterPattern::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_rest_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { FormalParameterRest::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_formal_parameter_rest_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { FormalParameterRest::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_array_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.array_expression(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_array_expression_get_elements(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { ArrayExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .elements(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_array_expression_set_elements(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ArrayExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_elements(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_object_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.object_expression(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_expression_get_properties(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { ObjectExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .properties(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_expression_set_properties(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ObjectExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_properties(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_spread_element(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.spread_element(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_spread_element_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { SpreadElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_spread_element_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { SpreadElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_object_property(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.object_property(
        decode_span(span),
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, PropertyKind>(0) },
        false,
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.key(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.value(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_get_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> PropertyKind {
    unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_set_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: PropertyKind,
) {
    unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_get_method(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .method(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_set_method(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_method(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_get_shorthand(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .shorthand(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_set_shorthand(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_shorthand(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_object_property_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ObjectProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_parenthesized_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.parenthesized_expression(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_parenthesized_expression_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ParenthesizedExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_parenthesized_expression_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ParenthesizedExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_arrow_function_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.arrow_function_expression(
        decode_span(span),
        false,
        false,
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        unsafe { ArrowFunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe {
            ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
        }
        .expression(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_get_async(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe {
            ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
        }
        .r#async(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_set_async(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_async(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .params(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, unsafe {
            FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .return_type(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_return_type(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .body(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            ArrowFunctionBody::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_get_no_side_effects(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe {
            ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
        }
        .no_side_effects(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_arrow_function_expression_set_no_side_effects(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ArrowFunctionExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_no_side_effects(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_sequence_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.sequence_expression(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_sequence_expression_get_expressions(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { SequenceExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .expressions(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_sequence_expression_set_expressions(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { SequenceExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expressions(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_member_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.member_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_get_object(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .object(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_set_object(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_object(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_get_property(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .property(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_set_property(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_property(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_member_expression_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_call_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.call_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        SubRange::empty(),
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_get_callee(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .callee(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_set_callee(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_callee(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_get_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .arguments(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_set_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_arguments(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_get_pure(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .pure(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_set_pure(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_pure(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_get_noinline(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .noinline(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_call_expression_set_noinline(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { CallExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_noinline(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_chain_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.chain_expression(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_chain_expression_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ChainExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_chain_expression_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ChainExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_tagged_template_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.tagged_template_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        unsafe { TemplateLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_get_tag(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .tag(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_set_tag(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_tag(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_get_quasi(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .quasi(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_set_quasi(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_quasi(ctx, unsafe {
            TemplateLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_get_pure(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe {
            TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
        }
        .pure(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_tagged_template_expression_set_pure(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TaggedTemplateExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_pure(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_new_expression(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.new_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        SubRange::empty(),
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_get_callee(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.callee(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_set_callee(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_callee(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_get_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .arguments(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_set_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_arguments(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_get_pure(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .pure(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_expression_set_pure(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { NewExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_pure(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_await_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.await_expression(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_await_expression_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { AwaitExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_await_expression_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { AwaitExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_yield_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.yield_expression(decode_span(span), None, false)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_yield_expression_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { YieldExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_yield_expression_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { YieldExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_yield_expression_get_delegate(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { YieldExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .delegate(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_yield_expression_set_delegate(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { YieldExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_delegate(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_meta_property(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.meta_property(
        decode_span(span),
        unsafe { IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_meta_property_get_meta(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { MetaProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.meta(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_meta_property_set_meta(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MetaProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_meta(ctx, unsafe {
            IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_meta_property_get_property(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { MetaProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .property(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_meta_property_set_property(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { MetaProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_property(ctx, unsafe {
            IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_import_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.import_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_get_source(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .source(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_set_source(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_source(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_get_options(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .options(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_set_options(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_options(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_get_phase(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .phase(ctx))
    .map_or(u32::MAX, |v| v as u32)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_set_phase(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_phase(
            ctx,
            match value {
                raw if raw == ImportPhase::Source as u32 => Some(ImportPhase::Source),
                raw if raw == ImportPhase::Defer as u32 => Some(ImportPhase::Defer),
                _ => None,
            },
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_get_sync(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .sync(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_expression_set_sync(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_sync(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_import_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.import_declaration(
        decode_span(span),
        SubRange::empty(),
        unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        SubRange::empty(),
        None,
        unsafe { std::mem::transmute::<u8, ImportOrExportKind>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_get_specifiers(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .specifiers(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_set_specifiers(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_specifiers(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_get_source(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .source(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_set_source(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_source(ctx, unsafe {
            StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_get_attributes(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .attributes(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_set_attributes(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_attributes(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_get_phase(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .phase(ctx))
    .map_or(u32::MAX, |v| v as u32)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_set_phase(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_phase(
            ctx,
            match value {
                raw if raw == ImportPhase::Source as u32 => Some(ImportPhase::Source),
                raw if raw == ImportPhase::Defer as u32 => Some(ImportPhase::Defer),
                _ => None,
            },
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_get_import_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> ImportOrExportKind {
    unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .import_kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_declaration_set_import_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: ImportOrExportKind,
) {
    unsafe { ImportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_import_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_import_specifier(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.import_specifier(
        decode_span(span),
        unsafe { ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, ImportOrExportKind>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_specifier_get_imported(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .imported(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_specifier_set_imported(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_imported(ctx, unsafe {
            ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_specifier_get_local(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .local(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_specifier_set_local(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_local(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_specifier_get_import_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> ImportOrExportKind {
    unsafe { ImportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .import_kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_specifier_set_import_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: ImportOrExportKind,
) {
    unsafe { ImportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_import_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_import_default_specifier(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.import_default_specifier(decode_span(span), unsafe {
        BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_default_specifier_get_local(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportDefaultSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .local(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_default_specifier_set_local(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportDefaultSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_local(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_import_namespace_specifier(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.import_namespace_specifier(decode_span(span), unsafe {
        BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_namespace_specifier_get_local(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportNamespaceSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .local(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_namespace_specifier_set_local(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportNamespaceSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_local(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_import_attribute(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.import_attribute(
        decode_span(span),
        unsafe { ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_attribute_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.key(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_attribute_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_attribute_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ImportAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .value(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_import_attribute_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ImportAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe {
            StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_export_named_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.export_named_declaration(
        decode_span(span),
        None,
        SubRange::empty(),
        None,
        SubRange::empty(),
        unsafe { std::mem::transmute::<u8, ImportOrExportKind>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_get_declaration(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .declaration(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_set_declaration(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declaration(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Decl::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_get_specifiers(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .specifiers(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_set_specifiers(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_specifiers(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_get_source(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .source(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_set_source(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_source(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_get_attributes(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .attributes(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_set_attributes(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_attributes(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_get_export_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> ImportOrExportKind {
    unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .export_kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_named_declaration_set_export_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: ImportOrExportKind,
) {
    unsafe { ExportNamedDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_export_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_export_default_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.export_default_declaration(decode_span(span), unsafe {
        ExportDefaultDeclarationKind::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_default_declaration_get_declaration(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExportDefaultDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .declaration(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_default_declaration_set_declaration(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExportDefaultDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declaration(ctx, unsafe {
            ExportDefaultDeclarationKind::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_export_all_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.export_all_declaration(
        decode_span(span),
        None,
        unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        SubRange::empty(),
        unsafe { std::mem::transmute::<u8, ImportOrExportKind>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_get_exported(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .exported(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_set_exported(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_exported(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_get_source(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .source(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_set_source(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_source(ctx, unsafe {
            StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_get_attributes(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .attributes(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_set_attributes(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_attributes(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_get_export_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> ImportOrExportKind {
    unsafe { ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .export_kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_all_declaration_set_export_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: ImportOrExportKind,
) {
    unsafe { ExportAllDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_export_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_export_specifier(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.export_specifier(
        decode_span(span),
        unsafe { ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, ImportOrExportKind>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_specifier_get_local(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .local(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_specifier_set_local(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_local(ctx, unsafe {
            ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_specifier_get_exported(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { ExportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .exported(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_specifier_set_exported(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { ExportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_exported(ctx, unsafe {
            ModuleExportName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_specifier_get_export_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> ImportOrExportKind {
    unsafe { ExportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .export_kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_export_specifier_set_export_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: ImportOrExportKind,
) {
    unsafe { ExportSpecifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_export_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_hashbang(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.hashbang(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_hashbang_get_value(ctx: &Ast<'static>, node: u32) -> u64 {
    repr::utf8_to_raw(
        unsafe { Hashbang::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.value(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_hashbang_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { Hashbang::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_function(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_function(
        decode_span(span),
        None,
        None,
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        false,
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_id(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.id(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_id(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_this_param(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .this_param(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_this_param(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_this_param(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            TsThisParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_params(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.params(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, unsafe {
            FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .return_type(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_return_type(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_generator(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .generator(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_generator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_generator(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_async(ctx: &Ast<'static>, node: u32) -> u32 {
    u32::from(
        unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#async(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_async(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_async(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_method_definition(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_method_definition(
        decode_span(span),
        SubRange::empty(),
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, MethodDefinitionKind>(0) },
        false,
        false,
        false,
        false,
        false,
        unsafe { std::mem::transmute::<u8, Accessibility>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_decorators(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .decorators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_decorators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_decorators(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .key(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .value(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe {
            TsFunction::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> MethodDefinitionKind {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: MethodDefinitionKind,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_static(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#static(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_static(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_static(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_override(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#override(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_override(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_override(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_abstract(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#abstract(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_abstract(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_abstract(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_get_accessibility(
    ctx: &Ast<'static>,
    node: u32,
) -> Accessibility {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .accessibility(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_definition_set_accessibility(
    ctx: &mut Ast<'static>,
    node: u32,
    value: Accessibility,
) {
    unsafe { TsMethodDefinition::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_accessibility(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_annotation(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_annotation(decode_span(span), unsafe {
        TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_annotation_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_annotation_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_any_keyword(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_any_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_unknown_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_unknown_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_never_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_never_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_void_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_void_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_null_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_null_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_undefined_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_undefined_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_string_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_string_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_number_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_number_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_big_int_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_big_int_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_boolean_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_boolean_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_symbol_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_symbol_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_object_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_object_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_intrinsic_keyword(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_intrinsic_keyword(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_this_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_this_type(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_reference(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_reference(
        decode_span(span),
        unsafe { TsTypeName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_reference_get_type_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_name(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_reference_set_type_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_name(ctx, unsafe {
            TsTypeName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_reference_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_reference_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_qualified_name(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_qualified_name(
        decode_span(span),
        unsafe {
            TsQualifiedNameLeft::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
        },
        unsafe { IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_qualified_name_get_left(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsQualifiedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.left(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_qualified_name_set_left(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsQualifiedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_left(ctx, unsafe {
            TsQualifiedNameLeft::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_qualified_name_get_right(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsQualifiedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .right(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_qualified_name_set_right(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsQualifiedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_right(ctx, unsafe {
            IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_query(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_type_query(
        decode_span(span),
        unsafe {
            TsTypeQueryExprName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
        },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_query_get_expr_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeQuery::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expr_name(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_query_set_expr_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeQuery::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expr_name(ctx, unsafe {
            TsTypeQueryExprName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_query_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeQuery::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_query_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeQuery::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_import_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_import_type(
        decode_span(span),
        unsafe { StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_get_source(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.source(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_set_source(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_source(ctx, unsafe {
            StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_get_options(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.options(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_set_options(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_options(
        ctx,
        (value != u32::MAX)
            .then(|| unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value)) }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_get_qualifier(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .qualifier(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_set_qualifier(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_qualifier(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsImportTypeQualifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_type_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsImportType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_parameter(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_parameter(
        decode_span(span),
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        false,
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.name(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_get_constraint(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .constraint(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_set_constraint(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_constraint(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_get_default(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .default(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_set_default(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_default(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_get_in(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#in(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_set_in(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_in(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_get_out(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .out(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_set_out(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_out(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_get_const(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#const(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_set_const(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_const(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_parameter_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_parameter_declaration(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_declaration_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .params(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_declaration_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_parameter_instantiation(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_parameter_instantiation(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_instantiation_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    node,
                ))
            }
            .params(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_parameter_instantiation_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe {
        TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .set_params(ctx, {
        let (start, end) = unpack(value);
        unsafe {
            repr::sub_range_from_bounds(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }
    });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_literal_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_literal_type(decode_span(span), unsafe {
        TsLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_literal_type_get_literal(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsLiteralType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .literal(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_literal_type_set_literal(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsLiteralType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_literal(ctx, unsafe {
            TsLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_template_literal_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_template_literal_type(decode_span(span), SubRange::empty(), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_template_literal_type_get_quasis(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                TsTemplateLiteralType::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .quasis(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_template_literal_type_set_quasis(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsTemplateLiteralType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_quasis(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_template_literal_type_get_types(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                TsTemplateLiteralType::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .types(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_template_literal_type_set_types(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsTemplateLiteralType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_types(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_array_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_array_type(decode_span(span), unsafe {
        TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_array_type_get_element_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsArrayType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .element_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_array_type_set_element_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsArrayType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_element_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_indexed_access_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_indexed_access_type(
        decode_span(span),
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_indexed_access_type_get_object_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsIndexedAccessType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .object_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_indexed_access_type_set_object_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsIndexedAccessType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_object_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_indexed_access_type_get_index_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsIndexedAccessType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .index_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_indexed_access_type_set_index_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsIndexedAccessType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_index_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_tuple_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_tuple_type(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_tuple_type_get_element_types(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsTupleType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .element_types(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_tuple_type_set_element_types(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsTupleType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_element_types(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_named_tuple_member(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_named_tuple_member(
        decode_span(span),
        unsafe { IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_named_tuple_member_get_label(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsNamedTupleMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .label(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_named_tuple_member_set_label(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsNamedTupleMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_label(ctx, unsafe {
            IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_named_tuple_member_get_element_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsNamedTupleMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .element_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_named_tuple_member_set_element_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsNamedTupleMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_element_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_named_tuple_member_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsNamedTupleMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_named_tuple_member_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsNamedTupleMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_optional_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_optional_type(decode_span(span), unsafe {
        TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_optional_type_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsOptionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_optional_type_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsOptionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_rest_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_rest_type(decode_span(span), unsafe {
        TsTupleElement::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_rest_type_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsRestType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_rest_type_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsRestType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsTupleElement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_js_doc_nullable_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_js_doc_nullable_type(
        decode_span(span),
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_nullable_type_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsJsDocNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_nullable_type_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsJsDocNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_nullable_type_get_postfix(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsJsDocNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .postfix(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_nullable_type_set_postfix(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsJsDocNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_postfix(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_js_doc_non_nullable_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_js_doc_non_nullable_type(
        decode_span(span),
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_non_nullable_type_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsJsDocNonNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_non_nullable_type_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsJsDocNonNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_non_nullable_type_get_postfix(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsJsDocNonNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .postfix(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_js_doc_non_nullable_type_set_postfix(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsJsDocNonNullableType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_postfix(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_js_doc_unknown_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_js_doc_unknown_type(decode_span(span))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_union_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_union_type(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_union_type_get_types(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsUnionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .types(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_union_type_set_types(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsUnionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_types(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_intersection_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_intersection_type(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_intersection_type_get_types(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsIntersectionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .types(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_intersection_type_set_types(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsIntersectionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_types(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_conditional_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_conditional_type(
        decode_span(span),
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_get_check_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .check_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_set_check_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_check_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_get_extends_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .extends_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_set_extends_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_extends_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_get_true_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .true_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_set_true_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_true_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_get_false_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .false_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_conditional_type_set_false_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConditionalType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_false_type(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_infer_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_infer_type(decode_span(span), unsafe {
        TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_infer_type_get_type_parameter(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInferType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameter(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_infer_type_set_type_parameter(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInferType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameter(ctx, unsafe {
            TsTypeParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_operator(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_operator(
        decode_span(span),
        unsafe { std::mem::transmute::<u8, TsTypeOperatorKind>(0) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_operator_get_operator(
    ctx: &Ast<'static>,
    node: u32,
) -> TsTypeOperatorKind {
    unsafe { TsTypeOperator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .operator(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_operator_set_operator(
    ctx: &mut Ast<'static>,
    node: u32,
    value: TsTypeOperatorKind,
) {
    unsafe { TsTypeOperator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_operator(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_operator_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeOperator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_operator_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeOperator::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_parenthesized_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_parenthesized_type(decode_span(span), unsafe {
        TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parenthesized_type_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsParenthesizedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parenthesized_type_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsParenthesizedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_function_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_function_type(
        decode_span(span),
        None,
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_get_this_param(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .this_param(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_set_this_param(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_this_param(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsThisParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .params(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, unsafe {
            FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .return_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_function_type_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsFunctionType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_return_type(ctx, unsafe {
            TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_constructor_type(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_constructor_type(
        decode_span(span),
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .params(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, unsafe {
            FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .return_type(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_return_type(ctx, unsafe {
            TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_get_abstract(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#abstract(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_constructor_type_set_abstract(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsConstructorType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_abstract(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_predicate(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_predicate(
        decode_span(span),
        unsafe {
            TsTypePredicateName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
        },
        None,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_predicate_get_parameter_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypePredicate::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .parameter_name(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_predicate_set_parameter_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypePredicate::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_parameter_name(ctx, unsafe {
            TsTypePredicateName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_predicate_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypePredicate::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_predicate_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypePredicate::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_predicate_get_asserts(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsTypePredicate::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .asserts(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_predicate_set_asserts(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypePredicate::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_asserts(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_literal(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_literal(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_literal_get_members(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsTypeLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .members(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_literal_set_members(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsTypeLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_members(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_mapped_type(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_mapped_type(
        decode_span(span),
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        unsafe { std::mem::transmute::<u8, TsMappedTypeModifier>(0) },
        unsafe { std::mem::transmute::<u8, TsMappedTypeModifier>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_get_key(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.key(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_get_constraint(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .constraint(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_set_constraint(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_constraint(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_get_name_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .name_type(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_set_name_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name_type(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> TsMappedTypeModifier {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.optional(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: TsMappedTypeModifier,
) {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_get_readonly(
    ctx: &Ast<'static>,
    node: u32,
) -> TsMappedTypeModifier {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.readonly(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_mapped_type_set_readonly(
    ctx: &mut Ast<'static>,
    node: u32,
    value: TsMappedTypeModifier,
) {
    unsafe { TsMappedType::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_readonly(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_property_signature(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_property_signature(
        decode_span(span),
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        false,
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .key(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_get_readonly(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .readonly(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_property_signature_set_readonly(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsPropertySignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_readonly(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_method_signature(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_method_signature(
        decode_span(span),
        unsafe { PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        unsafe { std::mem::transmute::<u8, TsMethodSignatureKind>(0) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_key(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .key(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_key(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_key(ctx, unsafe {
            PropertyKey::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_this_param(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .this_param(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_this_param(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_this_param(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsThisParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .params(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, unsafe {
            FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .return_type(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_return_type(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> TsMethodSignatureKind {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: TsMethodSignatureKind,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_get_optional(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .optional(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_method_signature_set_optional(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsMethodSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_optional(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_call_signature_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_call_signature_declaration(
        decode_span(span),
        None,
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_get_this_param(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .this_param(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_set_this_param(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_this_param(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsThisParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .params(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_params(ctx, unsafe {
            FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .return_type(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_call_signature_declaration_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsCallSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_return_type(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_construct_signature_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_construct_signature_declaration(
        decode_span(span),
        None,
        unsafe { FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_construct_signature_declaration_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsConstructSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_construct_signature_declaration_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe {
        TsConstructSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .set_type_parameters(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_construct_signature_declaration_get_params(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsConstructSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .params(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_construct_signature_declaration_set_params(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe {
        TsConstructSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .set_params(ctx, unsafe {
        FormalParameters::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
    });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_construct_signature_declaration_get_return_type(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsConstructSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .return_type(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_construct_signature_declaration_set_return_type(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe {
        TsConstructSignatureDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .set_return_type(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_index_signature(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_index_signature(
        decode_span(span),
        SubRange::empty(),
        unsafe { TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_get_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .parameters(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_set_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_parameters(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_get_readonly(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .readonly(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_set_readonly(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_readonly(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_get_static(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#static(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_set_static(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsIndexSignature::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_static(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_alias_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_alias_declaration(
        decode_span(span),
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .id(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_alias_declaration_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeAliasDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_interface_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_interface_declaration(
        decode_span(span),
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        SubRange::empty(),
        unsafe { TsInterfaceBody::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .id(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_get_type_parameters(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_parameters(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_set_type_parameters(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_parameters(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_get_extends(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .extends(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_set_extends(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_extends(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .body(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            TsInterfaceBody::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_declaration_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInterfaceDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_interface_body(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_interface_body(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_body_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsInterfaceBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .body(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_body_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsInterfaceBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_body(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_interface_heritage(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_interface_heritage(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_heritage_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInterfaceHeritage::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_heritage_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInterfaceHeritage::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_heritage_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInterfaceHeritage::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_interface_heritage_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInterfaceHeritage::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_class_implements(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_class_implements(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_class_implements_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsClassImplements::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_class_implements_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsClassImplements::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_class_implements_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsClassImplements::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_class_implements_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsClassImplements::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_enum_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_enum_declaration(
        decode_span(span),
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsEnumBody::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.id(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .body(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            TsEnumBody::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_get_is_const(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .is_const(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_set_is_const(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_is_const(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_declaration_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsEnumDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_enum_body(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_enum_body(decode_span(span), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_body_get_members(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsEnumBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .members(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_body_set_members(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsEnumBody::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_members(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_enum_member(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.ts_enum_member(
        decode_span(span),
        unsafe { TsEnumMemberName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_member_get_id(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { TsEnumMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.id(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_member_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsEnumMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            TsEnumMemberName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_member_get_initializer(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsEnumMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .initializer(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_member_set_initializer(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsEnumMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_initializer(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_member_get_computed(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsEnumMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .computed(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_enum_member_set_computed(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsEnumMember::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_computed(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_module_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_module_declaration(
        decode_span(span),
        unsafe { TsModuleName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        None,
        unsafe { std::mem::transmute::<u8, TsModuleDeclarationKind>(0) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .id(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            TsModuleName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_get_attributes(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .attributes(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_set_attributes(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_attributes(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .body(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsModuleBody::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_get_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> TsModuleDeclarationKind {
    unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_set_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: TsModuleDeclarationKind,
) {
    unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_declaration_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsModuleDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_module_block(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_module_block(decode_span(span), SubRange::empty(), SubRange::empty())
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_block_get_directives(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsModuleBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .directives(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_block_set_directives(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsModuleBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_directives(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_block_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { TsModuleBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .body(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_module_block_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsModuleBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_body(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_global_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_global_declaration(
        decode_span(span),
        unsafe { IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsModuleBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_global_declaration_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsGlobalDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .id(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_global_declaration_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsGlobalDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_global_declaration_get_body(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsGlobalDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .body(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_global_declaration_set_body(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsGlobalDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_body(ctx, unsafe {
            TsModuleBlock::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_global_declaration_get_declare(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsGlobalDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .declare(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_global_declaration_set_declare(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsGlobalDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_declare(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_parameter_property(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_parameter_property(
        decode_span(span),
        SubRange::empty(),
        unsafe { FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        false,
        false,
        unsafe { std::mem::transmute::<u8, Accessibility>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_get_decorators(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe {
                TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
            }
            .decorators(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_set_decorators(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_decorators(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_get_parameter(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .parameter(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_set_parameter(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_parameter(ctx, unsafe {
            FormalParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_get_override(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .r#override(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_set_override(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_override(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_get_readonly(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .readonly(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_set_readonly(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_readonly(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_get_accessibility(
    ctx: &Ast<'static>,
    node: u32,
) -> Accessibility {
    unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .accessibility(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_parameter_property_set_accessibility(
    ctx: &mut Ast<'static>,
    node: u32,
    value: Accessibility,
) {
    unsafe { TsParameterProperty::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_accessibility(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_this_parameter(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_this_parameter(decode_span(span), None)
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_this_parameter_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsThisParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_this_parameter_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsThisParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_as_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_as_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_as_expression_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsAsExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_as_expression_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsAsExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_as_expression_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsAsExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_as_expression_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsAsExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_satisfies_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_satisfies_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_satisfies_expression_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsSatisfiesExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_satisfies_expression_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsSatisfiesExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_satisfies_expression_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsSatisfiesExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_satisfies_expression_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsSatisfiesExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_type_assertion(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_type_assertion(
        decode_span(span),
        unsafe { TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_assertion_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeAssertion::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_assertion_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeAssertion::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsType::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_assertion_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsTypeAssertion::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_type_assertion_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsTypeAssertion::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_non_null_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_non_null_expression(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_non_null_expression_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsNonNullExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_non_null_expression_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsNonNullExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_instantiation_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_instantiation_expression(
        decode_span(span),
        unsafe { Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe {
            TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                u32::MAX,
            ))
        },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_instantiation_expression_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInstantiationExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_instantiation_expression_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInstantiationExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_instantiation_expression_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsInstantiationExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_instantiation_expression_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsInstantiationExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(ctx, unsafe {
            TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_export_assignment(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_export_assignment(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_export_assignment_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsExportAssignment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_export_assignment_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsExportAssignment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_namespace_export_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_namespace_export_declaration(decode_span(span), unsafe {
        IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_namespace_export_declaration_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe {
        TsNamespaceExportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .id(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_namespace_export_declaration_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe {
        TsNamespaceExportDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node))
    }
    .set_id(ctx, unsafe {
        IdentifierName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
    });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_import_equals_declaration(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_import_equals_declaration(
        decode_span(span),
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsModuleReference::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { std::mem::transmute::<u8, ImportOrExportKind>(0) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_equals_declaration_get_id(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsImportEqualsDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .id(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_equals_declaration_set_id(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsImportEqualsDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_id(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_equals_declaration_get_module_reference(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsImportEqualsDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .module_reference(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_equals_declaration_set_module_reference(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsImportEqualsDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_module_reference(ctx, unsafe {
            TsModuleReference::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_equals_declaration_get_import_kind(
    ctx: &Ast<'static>,
    node: u32,
) -> ImportOrExportKind {
    unsafe { TsImportEqualsDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .import_kind(ctx)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_import_equals_declaration_set_import_kind(
    ctx: &mut Ast<'static>,
    node: u32,
    value: ImportOrExportKind,
) {
    unsafe { TsImportEqualsDeclaration::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_import_kind(ctx, value);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_external_module_reference(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_external_module_reference(decode_span(span), unsafe {
        StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_external_module_reference_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsExternalModuleReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_external_module_reference_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsExternalModuleReference::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            StringLiteral::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_ts_index_signature_parameter(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.ts_index_signature_parameter(
        decode_span(span),
        unsafe { BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_parameter_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsIndexSignatureParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .name(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_parameter_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsIndexSignatureParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe {
            BindingIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_parameter_get_type_annotation(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { TsIndexSignatureParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_annotation(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_ts_index_signature_parameter_set_type_annotation(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { TsIndexSignatureParameter::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_annotation(ctx, unsafe {
            TsTypeAnnotation::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_element(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.jsx_element(
        decode_span(span),
        unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        SubRange::empty(),
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_element_get_opening_element(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .opening_element(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_element_set_opening_element(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_opening_element(ctx, unsafe {
            JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_element_get_children(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { JsxElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .children(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_element_set_children(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { JsxElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_children(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_element_get_closing_element(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .closing_element(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_element_set_closing_element(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_closing_element(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                JsxClosingElement::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_opening_element(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_opening_element(
        decode_span(span),
        unsafe { JsxElementName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
        SubRange::empty(),
        false,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .name(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe {
            JsxElementName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_get_type_arguments(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .type_arguments(ctx))
    .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_set_type_arguments(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_type_arguments(
            ctx,
            (value != u32::MAX).then(|| unsafe {
                TsTypeParameterInstantiation::from_node_id_unchecked(NodeId::from_raw_unchecked(
                    value,
                ))
            }),
        );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_get_attributes(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .attributes(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_set_attributes(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_attributes(ctx, {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_get_self_closing(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    u32::from(
        unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .self_closing(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_opening_element_set_self_closing(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxOpeningElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_self_closing(ctx, (value) != 0);
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_closing_element(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_closing_element(decode_span(span), unsafe {
        JsxElementName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_closing_element_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxClosingElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .name(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_closing_element_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxClosingElement::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe {
            JsxElementName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_fragment(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.jsx_fragment(
        decode_span(span),
        unsafe { JsxOpeningFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        SubRange::empty(),
        unsafe { JsxClosingFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_fragment_get_opening_fragment(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .opening_fragment(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_fragment_set_opening_fragment(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_opening_fragment(ctx, unsafe {
            JsxOpeningFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_fragment_get_children(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    {
        let (start, end) = repr::sub_range_bounds(
            unsafe { JsxFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
                .children(ctx),
        );
        pack(start.raw(), end.raw())
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_fragment_set_children(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { JsxFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_children(
        ctx,
        {
            let (start, end) = unpack(value);
            unsafe {
                repr::sub_range_from_bounds(
                    ExtraDataId::from_raw(start),
                    ExtraDataId::from_raw(end),
                )
            }
        },
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_fragment_get_closing_fragment(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .closing_fragment(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_fragment_set_closing_fragment(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_closing_fragment(ctx, unsafe {
            JsxClosingFragment::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_opening_fragment(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_opening_fragment(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_closing_fragment(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_closing_fragment(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_identifier(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.jsx_identifier(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_identifier_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u64 {
    repr::utf8_to_raw(
        unsafe { JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
            .name(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_identifier_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_namespaced_name(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_namespaced_name(
        decode_span(span),
        unsafe { JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        unsafe { JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_namespaced_name_get_namespace(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxNamespacedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .namespace(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_namespaced_name_set_namespace(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxNamespacedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_namespace(ctx, unsafe {
            JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_namespaced_name_get_name(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxNamespacedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .name(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_namespaced_name_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxNamespacedName::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe {
            JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_member_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_member_expression(
        decode_span(span),
        unsafe {
            JsxMemberExpressionObject::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
        },
        unsafe { JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_member_expression_get_object(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxMemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .object(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_member_expression_set_object(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxMemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_object(ctx, unsafe {
            JsxMemberExpressionObject::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_member_expression_get_property(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxMemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .property(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_member_expression_set_property(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxMemberExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_property(ctx, unsafe {
            JsxIdentifier::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_attribute(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.jsx_attribute(
        decode_span(span),
        unsafe { JsxAttributeName::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX)) },
        None,
    )
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_attribute_get_name(ctx: &Ast<'static>, node: u32) -> u32 {
    (unsafe { JsxAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.name(ctx))
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_attribute_set_name(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_name(ctx, unsafe {
            JsxAttributeName::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_attribute_get_value(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.value(ctx))
        .map_or(u32::MAX, |v| v.node_id().raw())
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_attribute_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.set_value(
        ctx,
        (value != u32::MAX).then(|| unsafe {
            JsxAttributeValue::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        }),
    );
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_spread_attribute(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_spread_attribute(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_spread_attribute_get_argument(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxSpreadAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .argument(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_spread_attribute_set_argument(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxSpreadAttribute::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_argument(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_expression_container(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_expression_container(decode_span(span), unsafe {
        JsxExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_expression_container_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxExpressionContainer::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_expression_container_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxExpressionContainer::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            JsxExpression::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_empty_expression(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_empty_expression(decode_span(span)).node_id().raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_text(ctx: &mut Ast<'static>, span: u64) -> u32 {
    ctx.jsx_text(decode_span(span), unsafe { repr::utf8_from_raw(0) })
        .node_id()
        .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_text_get_value(ctx: &Ast<'static>, node: u32) -> u64 {
    repr::utf8_to_raw(
        unsafe { JsxText::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }.value(ctx),
    )
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_text_set_value(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u64,
) {
    unsafe { JsxText::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_value(ctx, unsafe { repr::utf8_from_raw(value) });
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_new_jsx_spread_child(
    ctx: &mut Ast<'static>,
    span: u64,
) -> u32 {
    ctx.jsx_spread_child(decode_span(span), unsafe {
        Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(u32::MAX))
    })
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_spread_child_get_expression(
    ctx: &Ast<'static>,
    node: u32,
) -> u32 {
    (unsafe { JsxSpreadChild::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .expression(ctx))
    .node_id()
    .raw()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn swc_provider_ast_jsx_spread_child_set_expression(
    ctx: &mut Ast<'static>,
    node: u32,
    value: u32,
) {
    unsafe { JsxSpreadChild::from_node_id_unchecked(NodeId::from_raw_unchecked(node)) }
        .set_expression(ctx, unsafe {
            Expr::from_node_id_unchecked(NodeId::from_raw_unchecked(value))
        });
}
