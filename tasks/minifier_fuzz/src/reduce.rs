//! Test case reduction and configuration minimization.
//!
//! The reducer removes statements, declarations, properties, and list items,
//! and replaces expressions with one of their subexpressions or `0`, while a
//! predicate still holds. Each step edits the source text at node spans, so
//! the result keeps the input formatting until the final pretty print.

use std::time::{Duration, Instant};

use serde_json::Value;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{Ast, NodeKind, NodeKindData, SourceType, Visit, VisitWith};

use crate::{config::Explicit, oracle};

/// Upper limit of predicate calls for one reduction.
const MAX_CHECKS: usize = 4000;
/// Upper limit of the time for one reduction.
const MAX_TIME: Duration = Duration::from_secs(120);

/// Removes options from `minify` while `fails` holds, and returns the
/// shortest configuration that still fails.
pub fn minimize_config(minify: &Value, mut fails: impl FnMut(&Value) -> bool) -> Value {
    let mut current = Explicit::from_config(minify);
    let mut try_change = |candidate: Explicit, current: &mut Explicit| {
        if fails(&candidate.to_config()) {
            *current = candidate;
            true
        } else {
            false
        }
    };

    if current.mangle && current.compress.is_some() {
        let candidate = Explicit {
            mangle: false,
            ..current.clone()
        };
        if !try_change(candidate, &mut current) {
            let candidate = Explicit {
                compress: None,
                ..current.clone()
            };
            try_change(candidate, &mut current);
        }
    }
    if current.target.is_some() {
        let candidate = Explicit {
            target: None,
            ..current.clone()
        };
        try_change(candidate, &mut current);
    }

    // Repeat until no single option can be switched off, because switching
    // off one option can make another one unnecessary.
    loop {
        let mut changed = false;
        for (index, flag) in crate::config::MINIFIER_FLAGS.iter().enumerate() {
            if current.shared[index] == flag.conservative {
                continue;
            }
            let mut candidate = current.clone();
            candidate.shared[index] = flag.conservative;
            changed |= try_change(candidate, &mut current);
        }
        if let Some(values) = &current.compress {
            let len = values.len();
            for index in 0..len {
                let flag = &crate::config::COMPRESS_FLAGS[index];
                let Some(values) = &current.compress else {
                    break;
                };
                if values[index] == flag.conservative {
                    continue;
                }
                let mut candidate = current.clone();
                candidate.compress.as_mut().unwrap()[index] = flag.conservative;
                changed |= try_change(candidate, &mut current);
            }
        }
        if !changed {
            break;
        }
    }
    current.to_config()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// A statement or member that can be removed.
    Removable,
    /// An item of a comma-separated list.
    ListItem,
    /// An expression that can be replaced.
    Expression,
}

struct Node {
    start: usize,
    end: usize,
    role: Role,
    /// Spans of the nearest descendant expressions.
    children: Vec<(usize, usize)>,
}

fn role(kind: NodeKind) -> Option<Role> {
    use NodeKind as K;
    Some(match kind {
        K::IfStatement
        | K::SwitchStatement
        | K::ForStatement
        | K::ForInStatement
        | K::ForOfStatement
        | K::TryStatement
        | K::BreakStatement
        | K::ContinueStatement
        | K::LabeledStatement
        | K::ExpressionStatement
        | K::ReturnStatement
        | K::ThrowStatement
        | K::BlockStatement
        | K::WhileStatement
        | K::DoWhileStatement
        | K::VariableDeclaration
        | K::Function
        | K::Class
        | K::SwitchCase
        | K::MethodDefinition
        | K::PropertyDefinition
        | K::StaticBlock
        | K::Directive => Role::Removable,
        K::VariableDeclarator
        | K::ObjectProperty
        | K::SpreadElement
        | K::FormalParameter
        | K::FormalParameterRest => Role::ListItem,
        K::ThisExpression
        | K::StringLiteral
        | K::NumericLiteral
        | K::BigIntLiteral
        | K::BooleanLiteral
        | K::NullLiteral
        | K::TemplateLiteral
        | K::IdentifierReference
        | K::BinaryExpression
        | K::LogicalExpression
        | K::ConditionalExpression
        | K::UnaryExpression
        | K::UpdateExpression
        | K::AssignmentExpression
        | K::ArrayExpression
        | K::ObjectExpression
        | K::ParenthesizedExpression
        | K::ArrowFunctionExpression
        | K::SequenceExpression
        | K::MemberExpression
        | K::CallExpression
        | K::ChainExpression
        | K::NewExpression
        | K::AwaitExpression
        | K::YieldExpression => Role::Expression,
        _ => return None,
    })
}

struct Collector<'a, 'b, B> {
    ast: &'b Ast<'a, B>,
    nodes: Vec<Node>,
    /// Indices into `nodes` of the entered nodes, with `None` for nodes
    /// without a role.
    stack: Vec<Option<usize>>,
}

impl<'a, B> Visit<'a, B> for Collector<'a, '_, B> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a, B> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData<B>) {
        let id = node.node_id();
        let Some(role) = role(self.ast.node_kind(id)) else {
            self.stack.push(None);
            return;
        };
        let span = self.ast.span(id);
        let (start, end) = (span.start as usize, span.end as usize);
        if role == Role::Expression
            && let Some(parent) = self
                .stack
                .iter()
                .rev()
                .flatten()
                .copied()
                .find(|&index| self.nodes[index].role == Role::Expression)
        {
            self.nodes[parent].children.push((start, end));
        }
        self.stack.push(Some(self.nodes.len()));
        self.nodes.push(Node {
            start,
            end,
            role,
            children: Vec::new(),
        });
    }

    fn leave_node(&mut self, _node: NodeKindData<B>) {
        self.stack.pop();
    }
}

fn collect(source: &str, source_type: SourceType) -> Option<Vec<Node>> {
    let allocator = Allocator::new();
    let ast = oracle::parse(&allocator, source, source_type).ok()?;
    let mut nodes = ast.with(|ast| {
        let mut collector = Collector {
            ast,
            nodes: Vec::new(),
            stack: Vec::new(),
        };
        ast.root_program().visit_with(&mut collector);
        collector.nodes
    });
    nodes.sort_by_key(|node| (node.start, std::cmp::Reverse(node.end)));
    Some(nodes)
}

/// Text edits to try for a node, as (start, end, replacement).
fn edits(source: &str, node: &Node) -> Vec<(usize, usize, String)> {
    let (start, end) = (node.start, node.end);
    match node.role {
        Role::Removable => vec![(start, end, String::new())],
        Role::ListItem => {
            let mut edits = Vec::new();
            let after = &source[end..];
            let trimmed = after.trim_start();
            if let Some(rest) = trimmed.strip_prefix(',') {
                let comma_end = source.len() - rest.trim_start().len();
                edits.push((start, comma_end, String::new()));
            }
            let before = source[..start].trim_end();
            if let Some(prefix) = before.strip_suffix(',') {
                edits.push((prefix.len(), end, String::new()));
            }
            edits.push((start, end, String::new()));
            edits
        }
        Role::Expression => {
            let mut edits: Vec<_> = node
                .children
                .iter()
                .map(|&(child_start, child_end)| {
                    (start, end, format!("({})", &source[child_start..child_end]))
                })
                .collect();
            if &source[start..end] != "0" {
                edits.push((start, end, "0".to_owned()));
            }
            edits
        }
    }
}

/// Reduces `source` while `interesting` holds. `interesting(source)` must be
/// true for the input. The reduction stops early after a fixed number of
/// predicate calls or a fixed time.
pub fn reduce(
    source: &str,
    source_type: SourceType,
    mut interesting: impl FnMut(&str) -> bool,
) -> String {
    let mut current = source.to_owned();
    let mut checks = 0;
    let deadline = Instant::now() + MAX_TIME;
    'sweep: loop {
        let mut changed = false;
        // Nodes before `position` were already tried in this sweep.
        let mut position = 0;
        'restart: loop {
            let Some(nodes) = collect(&current, source_type) else {
                break 'sweep;
            };
            for node in nodes.iter().filter(|node| node.start >= position) {
                for (start, end, replacement) in edits(&current, node) {
                    if checks >= MAX_CHECKS || Instant::now() >= deadline {
                        break 'sweep;
                    }
                    let mut candidate = String::with_capacity(current.len());
                    candidate.push_str(&current[..start]);
                    candidate.push_str(&replacement);
                    candidate.push_str(&current[end..]);
                    if candidate.len() >= current.len() {
                        continue;
                    }
                    checks += 1;
                    if interesting(&candidate) {
                        current = candidate;
                        changed = true;
                        position = start;
                        continue 'restart;
                    }
                }
            }
            break;
        }
        if !changed {
            break;
        }
    }

    match oracle::pretty(&current, source_type) {
        Some(pretty)
            if pretty.len() <= current.len() + current.len() / 2 && interesting(&pretty) =>
        {
            pretty
        }
        _ => current,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use swc_next_ecma_ast::SourceType;

    use super::{minimize_config, reduce};

    #[test]
    fn reduction() {
        let source = "var a = 1, b = 2;\nif (a) { console.log(b + 3); }\nfoo(a, b);\n";
        let reduced = reduce(source, SourceType::Script, |code| code.contains("b + 3"));
        assert!(reduced.contains("b + 3"));
        assert!(!reduced.contains("foo"));
        assert!(!reduced.contains("var"));
    }

    #[test]
    fn configuration() {
        // The failure needs `inline`, which is enabled by default.
        let config = minimize_config(&json!({}), |config| {
            config
                .get("compress")
                .is_none_or(|compress| compress.is_object() && compress.get("inline").is_none())
        });
        assert_eq!(config["mangle"], json!(false));
        let compress = config["compress"].as_object().unwrap();
        assert!(!compress.contains_key("inline"));
        assert_eq!(compress["sequences"], json!(false));
    }
}
