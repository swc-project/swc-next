//! Resolve a complete gap before either statement emits comments. A gap can
//! contain several source semicolons, but only the two real statements compete.

use swc_next_ecma_ast::{Comment, DeclData, Span};

use super::{Formatter, StatementItem};
use crate::formatter::{
    comments::{CommentOwner, CommentRun, CommentTargets, GapOwnership, InputPlacement},
    source::is_source_whitespace,
};

#[derive(Clone, Copy)]
pub(in crate::formatter::statements) enum StatementTailRelation {
    Terminal,
    Statement,
    Keyword,
}

pub(in crate::formatter::statements) struct StatementComments {
    pub(in crate::formatter::statements) owners: GapOwnership,
    /// Even an annotation printed as a trailing comment can bind the
    /// next expression. A retained separator ends that reach.
    pub(in crate::formatter::statements) binding_start: u32,
    pub(in crate::formatter::statements) retain_separator: bool,
}

impl CommentRun<'_> {
    /// A cast introduces the next expression. The part before the cast
    /// ends at that binding even when all comments share a physical line.
    fn statement_owners(
        self,
        formatter: &Formatter<'_, '_>,
        relation: StatementTailRelation,
        statement_end: u32,
        mut visit: impl FnMut(CommentOwner, &[Comment]),
    ) {
        use CommentOwner::{Enclosing, Following, Preceding};
        let placement = self.placement(formatter);
        let owner = match relation {
            StatementTailRelation::Terminal => Preceding,
            StatementTailRelation::Keyword => match placement {
                InputPlacement::Leading => Enclosing,
                _ => Preceding,
            },
            StatementTailRelation::Statement if placement == InputPlacement::Leading => Following,
            StatementTailRelation::Statement => {
                let separator =
                    placement == InputPlacement::Inline && self.followed_by(formatter, ';');
                let owner = placement.owner(true, true, separator);
                let cast = if formatter.has_head_annotations {
                    self.comments
                        .iter()
                        .position(|&c| formatter.is_jsdoc_type_annotation(c))
                } else {
                    None
                };
                // A cast and adjacent annotations form a single expression head.
                if let Some(end) = cast.or_else(|| {
                    (separator && self.last().span.start >= statement_end)
                        .then_some(self.comments.len())
                }) {
                    let start = self.comments[..end]
                        .iter()
                        .rposition(|&comment| !formatter.is_head_annotation(comment))
                        .map_or(0, |index| index + 1);
                    let (previous, next) = self.comments.split_at(start);
                    visit(Preceding, previous);
                    visit(Following, next);
                    return;
                }
                owner
            }
        };
        visit(owner, self.comments);
    }
}

impl Formatter<'_, '_> {
    /// Only a suffix consisting of comments, whitespace and optional
    /// separators belongs to this boundary. Nested comments stay in the child.
    pub(in crate::formatter::statements) fn statement_comments(
        &self,
        item: StatementItem,
        span: Span,
        limit: u32,
        relation: StatementTailRelation,
    ) -> Option<StatementComments> {
        let comments = self.source_comments_in_range(Span::new(span.start, limit));
        let last = comments.last()?;
        let type_alias = || {
            item.declaration(self.ast).is_some_and(|decl| {
                matches!(
                    self.ast.decl_data(decl),
                    DeclData::TsTypeAliasDeclaration(_)
                )
            })
        };
        let mut start = span.end;
        let mut retain_separator = false;
        if let Some(terminator) = self.statement_source_terminator(span) {
            let before = comments.partition_point(|comment| comment.span.end <= terminator.start);
            if let Some(last) = comments[..before].last()
                && self
                    .source(Span::new(last.span.end, terminator.start))
                    .chars()
                    .all(is_source_whitespace)
            {
                let end = self.statement_content_end(item);
                if type_alias() {
                    // The type owns the comments before its closing semicolon.
                    retain_separator = self.has_suppression_in(Span::new(end, terminator.start));
                } else {
                    start = end;
                }
            }
        }
        if last.span.start < start && !retain_separator {
            return None;
        }
        let comments = &comments[comments.partition_point(|comment| comment.span.start < start)..];
        let mut owners = GapOwnership::new(Span::new(start, limit));
        for run in self.comment_runs(comments, limit) {
            run.statement_owners(self, relation, span.end, |owner, group| {
                owners.record(self, owner, group)
            });
        }
        // Moving the separator into an unbraced body or a type alias would
        // give the child a comment currently outside its syntax on reparse.
        if matches!(relation, StatementTailRelation::Statement)
            && owners.needs_separator()
            && owners.leading_start >= span.end
            && (item.terminal_statement(self.ast).span(self.ast).start != span.start
                || type_alias())
        {
            retain_separator = true;
        }
        let binding_start = if owners.needs_separator() {
            owners.trailing_end
        } else {
            start
        };
        Some(StatementComments {
            owners,
            binding_start,
            retain_separator,
        })
    }

    pub(in crate::formatter::statements) fn keyword_targets(
        &self,
        item: StatementItem,
        keyword: u32,
    ) -> Option<CommentTargets> {
        if !self.has_suppression {
            return None;
        }
        self.statement_comments(
            item,
            item.span(self.ast),
            keyword,
            StatementTailRelation::Keyword,
        )
        .map(|gap| gap.owners.targets)
    }
}

#[cfg(test)]
mod tests {
    use swc_next_ecma_ast::GetSpan;

    use super::{CommentOwner, StatementItem, StatementTailRelation};
    use crate::formatter::suppression::ContentMode::{Formatted, Verbatim};
    use crate::formatter::test_support::{assert_output_after_claims, with_statement_claims};

    fn assert_owners(source: &str, expected: &[CommentOwner], protected: &[CommentOwner]) {
        with_statement_claims(source, |formatter, statement| {
            let ast = formatter.ast;
            let span = statement.span(ast);
            let last = ast.root_program().body(ast).iter().next_back().unwrap();
            let limit = ast.get_node_in_sub_range(last).span(ast).start;
            let relation = StatementTailRelation::Statement;
            let mut owners = Vec::new();
            for run in formatter.comment_runs(ast.comments(), limit) {
                run.statement_owners(formatter, relation, span.end, |owner, comments| {
                    owners.extend(std::iter::repeat_n(owner, comments.len()));
                });
            }
            assert_eq!(owners, expected);

            let gap = formatter
                .statement_comments(StatementItem::Statement(statement), span, limit, relation)
                .unwrap();
            let targets = gap.owners.targets;
            let mode = |owner| {
                if protected.contains(&owner) {
                    Verbatim
                } else {
                    Formatted
                }
            };
            assert!(targets.preceding == mode(CommentOwner::Preceding));
            assert!(targets.following == mode(CommentOwner::Following));
            assert!(targets.enclosing == Formatted);
        });
    }

    #[test]
    fn statement_gap_comments() {
        use CommentOwner::{Following, Preceding};

        assert_owners(
            "a;\n/* prettier-ignore */ [ 1 ];",
            &[Following],
            &[Following],
        );

        assert_owners(
            "a; // prettier-ignore\n/* next */ b;",
            &[Preceding, Following],
            &[Preceding],
        );

        assert_owners(
            "f()\n; // note\n/* next */\n;g();",
            &[Preceding, Following],
            &[],
        );

        assert_owners(
            "f()\n; // prettier-ignore\n/* next */\n;g();",
            &[Preceding, Following],
            &[Preceding],
        );

        assert_owners(
            "a; /* tail */ ; /* @__PURE__ */ call();",
            &[Preceding, Following],
            &[],
        );

        assert_owners(
            "f();\n/* prettier-ignore */\n; // note\ng();",
            &[Following, Preceding],
            &[Following],
        );

        assert_owners(
            "f();\n/* note */\n; // prettier-ignore\ng();",
            &[Following, Preceding],
            &[Preceding],
        );

        let source = "f( 1 ); /* prettier-ignore */ /* note */ /** @satisfies {Fn} */ g( 2 );";
        assert_owners(source, &[Preceding, Preceding, Following], &[Preceding]);
        assert_output_after_claims(source, "g(2);");

        assert_output_after_claims("call(); /* note */ // @__PURE__\nnext();", "next();");
    }
}
