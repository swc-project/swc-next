use std::collections::HashSet;

use swc_next_plugin::{
    PluginContext, TransformPlugin,
    ast::{
        Argument, Ast, AstUtf8, DUMMY_SP, Expr, ImportOrExportKind, PropertyKind,
        TaggedTemplateExpression,
    },
};

struct StyledPlugin;

fn styled_binding<'a>(ast: &Ast<'a>, mut tag: Expr) -> Option<&'a str> {
    loop {
        if let Some(member) = tag.as_member_expression(ast) {
            if !member.computed(ast)
                && !member.optional(ast)
                && member.property(ast).as_identifier_name(ast).is_some()
                && let Some(object) = member.object(ast).as_identifier_reference(ast)
            {
                return Some(ast.get_utf8(object.name(ast)));
            }
            return None;
        }
        if let Some(call) = tag.as_call_expression(ast) {
            if call.optional(ast) {
                return None;
            }
            let callee = call.callee(ast);
            if let Some(ident) = callee.as_identifier_reference(ast) {
                return Some(ast.get_utf8(ident.name(ast)));
            }
            if let Some(member) = callee.as_member_expression(ast)
                && !member.computed(ast)
                && !member.optional(ast)
                && let Some(prop) = member.property(ast).as_identifier_name(ast)
                && ast.get_utf8(prop.name(ast)) == "attrs"
            {
                tag = member.object(ast);
                continue;
            }
        }
        return None;
    }
}

impl TransformPlugin for StyledPlugin {
    fn transform(&self, ctx: &mut PluginContext<'_>) -> Result<(), String> {
        let candidates: Vec<(TaggedTemplateExpression, AstUtf8)> = {
            let ast = ctx.ast();
            let body = ast.root_program().body(ast);
            let mut imports = HashSet::new();
            for id in body.iter() {
                let stmt = ast.get_node_in_sub_range(id);
                if let Some(import) = stmt.as_import_declaration(ast)
                    && import.import_kind(ast) == ImportOrExportKind::Value
                    && import.phase(ast).is_none()
                    && ast.get_wtf8(import.source(ast).value(ast)).as_str()
                        == Some("styled-components")
                {
                    for spec_id in import.specifiers(ast).iter() {
                        let spec = ast.get_node_in_sub_range(spec_id);
                        if let Some(default_spec) = spec.as_import_default_specifier(ast) {
                            imports.insert(ast.get_utf8(default_spec.local(ast).name(ast)));
                        }
                    }
                }
            }
            if imports.is_empty() {
                return Ok(());
            }

            let mut found = Vec::new();
            for id in body.iter() {
                let stmt = ast.get_node_in_sub_range(id);
                let var_decl = stmt
                    .as_declaration(ast)
                    .or_else(|| {
                        stmt.as_export_named_declaration(ast)
                            .and_then(|export| export.declaration(ast))
                    })
                    .and_then(|decl| decl.as_variable_declaration(ast));
                let Some(var_decl) = var_decl else {
                    continue;
                };
                for decl_id in var_decl.declarators(ast).iter() {
                    let declarator = ast.get_node_in_sub_range(decl_id);
                    let Some(binding) = declarator.id(ast).as_binding_identifier(ast) else {
                        continue;
                    };
                    let Some(init) = declarator
                        .init(ast)
                        .and_then(|expr| expr.as_tagged_template_expression(ast))
                    else {
                        continue;
                    };
                    if let Some(local) = styled_binding(ast, init.tag(ast))
                        && imports.contains(local)
                    {
                        found.push((init, binding.name(ast)));
                    }
                }
            }
            found
        };

        if candidates.is_empty() {
            return Ok(());
        }

        let count = candidates.len() as u64;
        let ast = ctx.ast_mut();
        let with_config_name = ast.add_utf8("withConfig");
        let display_name_key = ast.add_utf8("displayName");
        for (tagged, display_name) in candidates {
            let method = ast.property_key_identifier_name(DUMMY_SP, with_config_name);
            let callee = ast.expr_member_expression(DUMMY_SP, tagged.tag(ast), method, false, false);
            let key = ast.property_key_identifier_name(DUMMY_SP, display_name_key);
            let value = ast.expr_string_literal(DUMMY_SP, display_name.into(), AstUtf8::EMPTY);
            let prop = ast.object_property_kind_object_property(
                DUMMY_SP,
                key,
                value,
                PropertyKind::Init,
                false,
                false,
                false,
            );
            let props = ast.add_sub_range([prop]);
            let config = ast.expr_object_expression(DUMMY_SP, props);
            let args = ast.add_sub_range([Argument::Expr(config)]);
            let call = ast.expr_call_expression(DUMMY_SP, callee, None, args, false, false);
            tagged.set_tag(ast, call);
        }
        ctx.record_edits(count);
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
swc_next_plugin::export_native_plugin!(StyledPlugin);

#[cfg(target_family = "wasm")]
swc_next_plugin::export_wasm_plugin!(StyledPlugin);
