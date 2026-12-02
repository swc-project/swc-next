//! Covered JSX closing delimiters form a suffix only after the last covered code.

use swc_next_ecma_ast::{
    GetSpan, JsxExpressionContainer, JsxExpressionData, NodeId, NodeKindData, Span,
};

use super::Formatter;
use crate::formatter::line_layout::LineConstraint;

impl Formatter<'_, '_> {
    pub(in crate::formatter) fn jsx_closer_constraint(
        &self,
        start: u32,
        end: u32,
    ) -> LineConstraint {
        self.release_jsx_closer(start, self.line_constraint(start, end))
    }

    pub(super) fn release_jsx_closer(
        &self,
        position: u32,
        constraint: LineConstraint,
    ) -> LineConstraint {
        if constraint != LineConstraint::SameLine || !self.diagnostic_line_is_covered(position) {
            return constraint;
        }
        let suffixes = self
            .jsx_terminal_suffixes
            .get_or_init(|| self.jsx_diagnostic_terminal_suffixes());
        let index = suffixes.partition_point(|span| span.end < position);
        if suffixes
            .get(index)
            .is_some_and(|span| span.start <= position)
        {
            LineConstraint::Unconstrained
        } else {
            constraint
        }
    }

    fn jsx_diagnostic_terminal_suffixes(&self) -> Vec<Span> {
        let ast = self.ast;
        let mut tags = Vec::new();
        let mut operands = Vec::new();
        for index in 0..ast.node_count() {
            match ast.kind_data(NodeId::from_usize(index)) {
                NodeKindData::JsxClosingElement(node) => tags.push(node.span(ast)),
                NodeKindData::JsxClosingFragment(node) => tags.push(node.span(ast)),
                NodeKindData::JsxOpeningElement(node) => {
                    tags.extend(self.jsx_opening_delimiter(node).ok());
                }
                NodeKindData::JsxExpressionContainer(node) => {
                    operands.extend(self.diagnostic_jsx_operand_end(node));
                }
                _ => {}
            }
        }
        if operands.is_empty() {
            return Vec::new();
        }
        tags.sort_unstable_by_key(|span| span.start);
        operands.sort_unstable();
        let mut tags = tags.as_slice();
        let mut operands = operands.as_slice();
        let mut suffixes = Vec::new();
        for line in self.diagnostic_lines.covered_lines() {
            let line = line.span;
            operands = &operands[operands.partition_point(|&end| end < line.start)..];
            let count = operands.partition_point(|&end| end < line.end);
            let (on_line, remaining) = operands.split_at(count);
            operands = remaining;
            if on_line.is_empty() {
                continue;
            }
            // Moving a terminal packet is only independent of other source
            // ownership when the line has no comments or line coverage to carry.
            if !self.source_comments_overlapping(line).is_empty()
                || self.lint_gap_is_covered(line.start, line.end)
                || self.coverage_lines.intersects(line)
            {
                continue;
            }
            tags = &tags[tags.partition_point(|tag| tag.start < line.start)..];
            let count = tags.partition_point(|tag| tag.start < line.end);
            let start = self.jsx_terminal_suffix_start(line, &tags[..count]);
            if let Some(&operand_end) = on_line.iter().find(|&&end| start <= end) {
                suffixes.push(Span::new(operand_end, line.end));
            }
        }
        suffixes
    }

    fn diagnostic_jsx_operand_end(&self, node: JsxExpressionContainer) -> Option<u32> {
        let ast = self.ast;
        let JsxExpressionData::Expr(expression) = ast.jsx_expression_data(node.expression(ast))
        else {
            return None;
        };
        let envelope = node.span(ast);
        let span = expression.span(ast);
        let leading = self.source_comments_in_range(Span::new(envelope.start + 1, span.start));
        let coverage = self.diagnostic_head_reset_coverage(leading, envelope.start, span.start)?;
        let through_brace = Span::new(span.start, envelope.end);
        (coverage.contains(through_brace)
            && self.jsx_braced_operand_mode(leading, Span::new(span.end, envelope.end - 1))
                == super::ContentMode::Formatted)
            .then_some(span.end)
    }

    fn jsx_terminal_suffix_start(&self, line: Span, tags: &[Span]) -> u32 {
        let mut end = line.end;
        for tag in tags.iter().rev().filter(|tag| tag.end <= line.end) {
            let gap = self.source(Span::new(tag.end, end));
            let last_code = gap.trim_end_matches(is_terminal);
            if !last_code.is_empty() {
                return tag.end + last_code.len() as u32;
            }
            end = tag.start;
        }
        let first = self.source(Span::new(line.start, end));
        line.start + first.trim_end_matches(is_terminal).len() as u32
    }
}

fn is_terminal(c: char) -> bool {
    matches!(c, ' ' | '\t' | ')' | ']' | '}' | ',' | ';')
}
