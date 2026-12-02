//! JavaScript state carried through candidate formatting and layout observations.

use super::Formatter;
use crate::{FormatError, document::Writer};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SourceObjectObservation {
    Inactive,
    Watching,
    /// A width-driven break can turn this object into a source-expanded one.
    Compact,
    Expanded,
    /// This syntax expands even when every contained object is compact.
    Independent,
}

impl SourceObjectObservation {
    pub(super) fn expanded(self) -> bool {
        matches!(self, Self::Expanded)
    }

    pub(super) fn source_sensitive(self) -> bool {
        matches!(self, Self::Compact | Self::Expanded)
    }
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    /// Write an accepted flat candidate and keep the JS state it produced.
    /// The output value is still available when its document is rejected.
    #[cold]
    pub(super) fn try_flat_candidate<T>(
        &mut self,
        writer: &mut Writer<'ast>,
        format: impl FnOnce(&mut Self, &mut Writer<'ast>) -> Result<T, FormatError>,
        accept: impl FnOnce(&T) -> bool,
    ) -> Result<(T, bool), FormatError> {
        let comments = self.comments.clone();
        let observation = self.source_object_observation;
        let result = writer.record_with_value(|writer| format(self, writer));
        let flat = if let Ok((fragment, output)) = &result
            && accept(output)
        {
            fragment.try_flat()
        } else {
            None
        };
        let written = if let Some(flat) = flat {
            writer.write_flat_fragment(flat);
            true
        } else {
            self.comments = comments;
            self.source_object_observation = observation;
            false
        };
        result.map(|(_, output)| (output, written))
    }

    /// Observe one value while forwarding its source expansions to any enclosing value.
    pub(super) fn observe_source_object_expansion<T>(
        &mut self,
        format: impl FnOnce(&mut Self) -> Result<T, FormatError>,
    ) -> Result<(T, bool), FormatError> {
        self.observe_source_objects(format)
            .map(|(value, objects)| (value, objects.expanded()))
    }

    pub(super) fn observe_source_objects<T>(
        &mut self,
        format: impl FnOnce(&mut Self) -> Result<T, FormatError>,
    ) -> Result<(T, SourceObjectObservation), FormatError> {
        let outer = std::mem::replace(
            &mut self.source_object_observation,
            SourceObjectObservation::Watching,
        );
        let result = format(self);
        let inner = std::mem::replace(&mut self.source_object_observation, outer);
        self.note_object_layout(inner);
        result.map(|output| (output, inner))
    }

    pub(super) fn observes_source_object_expansion(&self) -> bool {
        !matches!(
            self.source_object_observation,
            SourceObjectObservation::Inactive | SourceObjectObservation::Independent
        )
    }

    pub(super) fn note_source_object_expansion(&mut self) {
        self.note_object_layout(SourceObjectObservation::Expanded);
    }

    pub(super) fn note_compact_object(&mut self) {
        self.note_object_layout(SourceObjectObservation::Compact);
    }

    pub(super) fn note_independent_expansion(&mut self) {
        self.note_object_layout(SourceObjectObservation::Independent);
    }

    fn note_object_layout(&mut self, layout: SourceObjectObservation) {
        if self.observes_source_object_expansion() {
            self.source_object_observation = self.source_object_observation.max(layout);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formatter::expressions::{ExpressionContext, ExpressionPosition};
    use crate::formatter::test_support::with_first_expression;

    fn flat_candidate(source: &str, eligible: bool) -> (bool, bool) {
        with_first_expression(source, |formatter, expression| {
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            let mut writer = Writer::new(formatter.allocator);
            let ((object, written), committed_object) = formatter
                .observe_source_object_expansion(|formatter| {
                    formatter.try_flat_candidate(
                        &mut writer,
                        |formatter, writer| {
                            let (_, object) =
                                formatter.observe_source_object_expansion(|formatter| {
                                    formatter.format_expression(expression, context, writer)
                                })?;
                            Ok(object)
                        },
                        |_| eligible,
                    )
                })
                .unwrap();
            assert_eq!(committed_object, written && object);
            assert_eq!(formatter.comments.first().is_none(), written);
            let output = writer.finish().print(formatter.options.into());
            if written {
                assert_eq!(output.matches("/* value */").count(), 1);
            } else {
                assert!(output.is_empty());
            }
            (written, object)
        })
    }

    #[test]
    fn flat_candidates() {
        let (written, object) = flat_candidate("read(/* value */ item);", true);
        assert!(written);
        assert!(!object);

        let (written, object) = flat_candidate("read(/* value */ item);", false);
        assert!(!written);
        assert!(!object);

        let (written, object) = flat_candidate("read({\n  id: /* value */ 1\n});", true);
        assert!(!written);
        assert!(object);
    }

    #[test]
    fn nested_source_expansion() {
        with_first_expression("read({\n  id: 1\n});", |formatter, expression| {
            let mut writer = Writer::new(formatter.allocator);
            let context = ExpressionContext::at(ExpressionPosition::Nested);
            let (_, outer) = formatter
                .observe_source_object_expansion(|formatter| {
                    formatter.format_expression(expression, context, &mut writer)?;
                    let (_, written) = formatter.try_flat_candidate(
                        &mut writer,
                        |_, writer| {
                            writer.hard_line();
                            Ok(())
                        },
                        |_| true,
                    )?;
                    assert!(!written);
                    let (_, inner) = formatter.observe_source_object_expansion(|_| Ok(()))?;
                    assert!(!inner);
                    Ok(())
                })
                .unwrap();
            assert!(outer);
        });
    }

    #[test]
    fn failed_candidate_restores_effects() {
        with_first_expression(
            "read({\n  id: /* value */ 1\n});",
            |formatter, expression| {
                let mut writer = Writer::new(formatter.allocator);
                let context = ExpressionContext::at(ExpressionPosition::Nested);
                let (_, committed_object) = formatter
                    .observe_source_object_expansion(|formatter| {
                        let failed = formatter.try_flat_candidate(
                            &mut writer,
                            |formatter, writer| {
                                formatter.format_expression(expression, context, writer)?;
                                Err::<(), _>(formatter.unsupported("candidate", expression))
                            },
                            |_| true,
                        );
                        assert!(failed.is_err());
                        Ok(())
                    })
                    .unwrap();
                assert!(!committed_object);
                assert_eq!(
                    formatter.comments.first(),
                    formatter.ast.comments().first().copied()
                );
                assert!(writer.finish().print(formatter.options.into()).is_empty());
            },
        );
    }
}
