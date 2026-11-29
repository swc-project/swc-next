use std::collections::{HashMap, HashSet};

use swc_next_allocator::wtf8::Wtf8;
use swc_next_ecma_ast::{
    Argument, Ast, AstCtx, AstUtf8, DUMMY_SP, Expr, GetSpan, ImportOrExportKind, JsxOpeningElement,
    NodeId, NodeKindData, PropertyKind, TaggedTemplateExpression, UnaryOperator, Visit, VisitWith,
};

const ABSENT: u32 = u32::MAX;
pub(super) const MAX_MESSAGE: usize = 32 * 1024 * 1024;

struct Row {
    node: NodeKindData,
    words: [u32; 8],
    expr: Option<Expr>,
}

pub(super) struct Snapshot {
    rows: Vec<Option<Row>>,
    pub(super) bytes: Vec<u8>,
}

struct Collect<'tree, 'arena> {
    ast: &'tree Ast<'arena>,
    rows: Vec<Option<Row>>,
    strings: Vec<u8>,
    parent: u32,
    expr: Option<Expr>,
}

fn key(node: impl swc_next_ecma_ast::AstNode) -> u32 {
    node.node_id().index() as u32
}

impl<'arena> Visit<'arena> for Collect<'_, 'arena> {
    fn ast(&self) -> &Ast<'arena> {
        self.ast
    }

    fn visit_expr(&mut self, node: Expr) {
        self.expr = Some(node);
        node.visit_children_with(self);
        self.expr = None;
    }

    fn visit_simple_assignment_target(&mut self, node: swc_next_ecma_ast::SimpleAssignmentTarget) {
        self.expr = None;
        node.visit_children_with(self);
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let ast = self.ast;
        let (kind, flags, first, second, text) = match node {
            NodeKindData::Program(_) => (1, 0, ABSENT, ABSENT, None),
            NodeKindData::ImportDeclaration(node) => (
                2,
                u32::from(
                    node.import_kind(ast) == ImportOrExportKind::Type || node.phase(ast).is_some(),
                ),
                key(node.source(ast)),
                ABSENT,
                None,
            ),
            NodeKindData::ImportDefaultSpecifier(node) => {
                (3, 0, key(node.local(ast)), ABSENT, None)
            }
            NodeKindData::VariableDeclarator(node) => (
                4,
                0,
                key(node.id(ast)),
                node.init(ast).map_or(ABSENT, key),
                None,
            ),
            NodeKindData::TaggedTemplateExpression(node) => {
                (5, 0, key(node.tag(ast)), key(node.quasi(ast)), None)
            }
            NodeKindData::MemberExpression(node) => (
                6,
                u32::from(node.computed(ast)) | (u32::from(node.optional(ast)) << 1),
                key(node.object(ast)),
                key(node.property(ast)),
                None,
            ),
            NodeKindData::CallExpression(node) => (
                7,
                u32::from(node.optional(ast)),
                key(node.callee(ast)),
                ABSENT,
                None,
            ),
            NodeKindData::IdentifierName(node) => {
                (8, 0, ABSENT, ABSENT, Some(ast.get_utf8(node.name(ast))))
            }
            NodeKindData::IdentifierReference(node) => {
                (8, 0, ABSENT, ABSENT, Some(ast.get_utf8(node.name(ast))))
            }
            NodeKindData::BindingIdentifier(node) => {
                (8, 0, ABSENT, ABSENT, Some(ast.get_utf8(node.name(ast))))
            }
            NodeKindData::JsxIdentifier(node) => {
                (8, 0, ABSENT, ABSENT, Some(ast.get_utf8(node.name(ast))))
            }
            NodeKindData::StringLiteral(node) => {
                let text = ast.get_wtf8(node.value(ast)).as_str();
                (9, u32::from(text.is_none()), ABSENT, ABSENT, text)
            }
            NodeKindData::MetaProperty(node) => {
                (10, 0, key(node.meta(ast)), key(node.property(ast)), None)
            }
            NodeKindData::JsxOpeningElement(node) => (11, 0, key(node.name(ast)), ABSENT, None),
            NodeKindData::JsxAttribute(node) => (
                12,
                0,
                key(node.name(ast)),
                node.value(ast).map_or(ABSENT, key),
                None,
            ),
            NodeKindData::VariableDeclaration(_) => (13, 0, ABSENT, ABSENT, None),
            NodeKindData::ExportNamedDeclaration(_) => (14, 0, ABSENT, ABSENT, None),
            NodeKindData::ChainExpression(_) => (15, 0, ABSENT, ABSENT, None),
            NodeKindData::UnaryExpression(node) => (
                16,
                u32::from(node.operator(ast) == UnaryOperator::Delete),
                key(node.argument(ast)),
                ABSENT,
                None,
            ),
            NodeKindData::ParenthesizedExpression(node) => {
                (17, 0, key(node.expression(ast)), ABSENT, None)
            }
            NodeKindData::NumericLiteral(node) => {
                let bits = node.value(ast).to_bits();
                (18, 0, bits as u32, (bits >> 32) as u32, None)
            }
            NodeKindData::TsAsExpression(_)
            | NodeKindData::TsSatisfiesExpression(_)
            | NodeKindData::TsTypeAssertion(_)
            | NodeKindData::TsNonNullExpression(_)
            | NodeKindData::TsInstantiationExpression(_) => (19, 0, ABSENT, ABSENT, None),
            NodeKindData::PrivateIdentifier(_) => (20, 0, ABSENT, ABSENT, None),
            _ => (0, 0, ABSENT, ABSENT, None),
        };
        let index = node.node_id().index();
        let parent = self.rows[index]
            .as_ref()
            .map_or(self.parent, |row| row.words[1]);
        let expr = self
            .expr
            .take()
            .filter(|expr| expr.node_id() == node.node_id() && self.rows[index].is_none());
        let flags = flags | if expr.is_some() { 1 << 31 } else { 0 };
        let offset = self.strings.len() as u32;
        let length = text.map_or(0, |text| {
            self.strings.extend_from_slice(text.as_bytes());
            text.len() as u32
        });
        self.rows[index] = Some(Row {
            node,
            words: [kind, parent, first, second, flags, offset, length, 0],
            expr,
        });
        self.parent = index as u32;
    }

    fn leave_node(&mut self, node: NodeKindData) {
        self.parent = self.rows[node.node_id().index()].as_ref().unwrap().words[1];
    }
}

impl Snapshot {
    pub(super) fn collect(context: &AstCtx<'_>) -> Result<Self, &'static str> {
        let ast = unsafe { context.ast() };
        let count = ast.node_count();
        if count > (MAX_MESSAGE - 16) / 32 {
            return Err("AST snapshot exceeds the plugin ABI limit");
        }
        let mut collect = Collect {
            ast,
            rows: std::iter::repeat_with(|| None).take(count).collect(),
            strings: Vec::new(),
            parent: ABSENT,
            expr: None,
        };
        collect.visit_program(context.root_program());
        let size = 16 + count * 32 + collect.strings.len();
        if size > MAX_MESSAGE {
            return Err("AST snapshot exceeds the plugin ABI limit");
        }
        let mut bytes = Vec::with_capacity(size);
        for word in [
            1,
            count as u32,
            key(context.root_program()),
            collect.strings.len() as u32,
        ] {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for row in &collect.rows {
            for word in row.as_ref().map_or([ABSENT; 8], |row| row.words) {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&collect.strings);
        Ok(Self {
            rows: collect.rows,
            bytes,
        })
    }

    fn row(&self, index: u32) -> Result<&Row, &'static str> {
        self.rows
            .get(index as usize)
            .and_then(Option::as_ref)
            .ok_or("invalid AST handle")
    }

    fn replaceable(&self, row: &Row) -> bool {
        let mut current = row;
        while let Ok(parent) = self.row(current.words[1]) {
            match parent.words[0] {
                15 | 19 => return false,
                16 if parent.words[4] & 1 != 0 => return false,
                17 => current = parent,
                _ => return true,
            }
        }
        true
    }

    pub(super) fn apply(&self, context: &mut AstCtx<'_>, bytes: &[u8]) -> Result<bool, String> {
        let batch = self.validate(bytes)?;
        if batch.is_empty() {
            return Ok(false);
        }
        #[cfg(feature = "transform_plugin_timing")]
        super::plugin_timing::edit_count(batch.len());
        let ast = unsafe { context.ast_mut() };
        let mut removed = HashMap::<JsxOpeningElement, HashSet<NodeId>>::new();
        for operation in batch {
            match operation {
                Operation::Number(node, value) => node.set_value(ast, value),
                Operation::Remove(owner, child) => {
                    removed.entry(owner).or_default().insert(child);
                }
                Operation::Replace(old, value) => {
                    let new = value.build(ast, old.span(ast));
                    unsafe { ast.replace_data(old, new) };
                }
                Operation::Tag(node, method, name, value) => {
                    let method = ast.add_utf8(method);
                    let method = ast.property_key_identifier_name(DUMMY_SP, method);
                    let callee =
                        ast.expr_member_expression(DUMMY_SP, node.tag(ast), method, false, false);
                    let name = ast.add_utf8(name);
                    let name = ast.property_key_identifier_name(DUMMY_SP, name);
                    let value = value.build(ast, DUMMY_SP);
                    let property = ast.object_property_kind_object_property(
                        DUMMY_SP,
                        name,
                        value,
                        PropertyKind::Init,
                        false,
                        false,
                        false,
                    );
                    let properties = ast.add_sub_range([property]);
                    let config = ast.expr_object_expression(DUMMY_SP, properties);
                    let args = ast.add_sub_range([Argument::Expr(config)]);
                    let call = ast.expr_call_expression(DUMMY_SP, callee, None, args, false, false);
                    node.set_tag(ast, call);
                }
            }
        }
        for (owner, ids) in removed {
            let attributes = owner
                .attributes(ast)
                .iter()
                .filter_map(|id| {
                    let item = ast.get_node_in_sub_range(id);
                    (!ids.contains(&item.node_id())).then_some(item)
                })
                .collect::<Vec<_>>();
            let attributes = ast.add_sub_range(attributes);
            owner.set_attributes(ast, attributes);
        }
        Ok(true)
    }

    fn validate<'bytes>(&self, mut bytes: &'bytes [u8]) -> Result<Vec<Operation<'bytes>>, String> {
        if bytes.is_empty() {
            return Ok(Vec::new());
        }
        if bytes.len() > MAX_MESSAGE {
            return Err("plugin output exceeds the ABI limit".into());
        }
        let count = word(&mut bytes)?;
        if count == ABSENT {
            return Err(format!(
                "guest diagnostic: {}",
                std::str::from_utf8(bytes).map_err(|_| "invalid diagnostic UTF-8")?
            ));
        }
        if count as usize > self.rows.len() || count as usize > bytes.len() / 8 {
            return Err("invalid edit count".into());
        }
        let mut edits = Vec::with_capacity(count as usize);
        let mut seen = HashSet::with_capacity(count as usize);
        for _ in 0..count {
            let opcode = word(&mut bytes)?;
            let index = word(&mut bytes)?;
            if !seen.insert(index) {
                return Err("duplicate edit handle".into());
            }
            let row = self.row(index)?;
            let edit = match (opcode, row.node) {
                (1, NodeKindData::NumericLiteral(node)) => {
                    let lo = u64::from(word(&mut bytes)?);
                    let hi = u64::from(word(&mut bytes)?);
                    let value = f64::from_bits(lo | (hi << 32));
                    if !value.is_finite() || value.is_sign_negative() {
                        return Err("invalid numeric edit value".into());
                    }
                    Operation::Number(node, value)
                }
                (2, NodeKindData::JsxAttribute(node)) => {
                    let NodeKindData::JsxOpeningElement(owner) = self.row(row.words[1])?.node
                    else {
                        return Err("attribute has no opening element".into());
                    };
                    Operation::Remove(owner, node.node_id())
                }
                (3, NodeKindData::MemberExpression(_))
                    if row.expr.is_some() && self.replaceable(row) =>
                {
                    Operation::Replace(row.expr.unwrap(), scalar(&mut bytes)?)
                }
                (4, NodeKindData::TaggedTemplateExpression(node)) => {
                    let method = text(&mut bytes)?;
                    let name = text(&mut bytes)?;
                    if !identifier(method) || !identifier(name) || name == "__proto__" {
                        return Err("invalid method or property identifier".into());
                    }
                    Operation::Tag(node, method, name, scalar(&mut bytes)?)
                }
                _ => return Err("edit does not match the target kind or context".into()),
            };
            edits.push(edit);
        }
        if !bytes.is_empty() {
            return Err("trailing bytes in plugin output".into());
        }
        Ok(edits)
    }
}

fn identifier(text: &str) -> bool {
    !text.is_empty()
        && text.bytes().enumerate().all(|(index, byte)| {
            byte.is_ascii_alphabetic()
                || matches!(byte, b'_' | b'$')
                || (index != 0 && byte.is_ascii_digit())
        })
}

enum Operation<'a> {
    Number(swc_next_ecma_ast::NumericLiteral, f64),
    Remove(JsxOpeningElement, NodeId),
    Replace(Expr, Scalar<'a>),
    Tag(TaggedTemplateExpression, &'a str, &'a str, Scalar<'a>),
}

enum Scalar<'a> {
    String(&'a str),
    Boolean(bool),
    Null,
}

impl Scalar<'_> {
    fn build(self, ast: &mut Ast<'_>, span: swc_next_ecma_ast::Span) -> Expr {
        match self {
            Self::String(text) => {
                let value = ast.add_wtf8(Wtf8::from_str(text));
                ast.expr_string_literal(span, value, AstUtf8::EMPTY)
            }
            Self::Boolean(value) => ast.expr_boolean_literal(span, value),
            Self::Null => ast.expr_null_literal(span),
        }
    }
}

fn word(bytes: &mut &[u8]) -> Result<u32, &'static str> {
    let (value, rest) = bytes.split_at_checked(4).ok_or("truncated plugin output")?;
    *bytes = rest;
    Ok(u32::from_le_bytes(value.try_into().unwrap()))
}

fn text<'a>(bytes: &mut &'a [u8]) -> Result<&'a str, &'static str> {
    let length = word(bytes)? as usize;
    let (value, rest) = bytes
        .split_at_checked(length)
        .ok_or("truncated plugin string")?;
    *bytes = rest;
    std::str::from_utf8(value).map_err(|_| "invalid plugin string UTF-8")
}

fn scalar<'a>(bytes: &mut &'a [u8]) -> Result<Scalar<'a>, &'static str> {
    match word(bytes)? {
        0 => Ok(Scalar::Null),
        1 => Ok(Scalar::Boolean(false)),
        2 => Ok(Scalar::Boolean(true)),
        3 => Ok(Scalar::String(text(bytes)?)),
        _ => Err("invalid scalar type"),
    }
}
