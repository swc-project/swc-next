//! JavaScript state carried through candidate formatting and layout observations.

use super::Formatter;
use crate::FormatError;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SourceObjectObservation {
    Inactive,
    Watching,
    Expanded,
    /// This syntax expands even when every contained object is compact.
    Independent,
}

impl<'ast, 'source> Formatter<'ast, 'source> {
    /// Observe one value while forwarding its source expansions to any enclosing value.
    pub(super) fn observe_source_object_expansion<T>(
        &mut self,
        format: impl FnOnce(&mut Self) -> Result<T, FormatError>,
    ) -> Result<(T, bool), FormatError> {
        let outer = std::mem::replace(
            &mut self.source_object_observation,
            SourceObjectObservation::Watching,
        );
        let result = format(self);
        let inner = std::mem::replace(&mut self.source_object_observation, outer);
        self.note_object_layout(inner);
        result.map(|output| (output, inner == SourceObjectObservation::Expanded))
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

    pub(super) fn note_independent_expansion(&mut self) {
        self.note_object_layout(SourceObjectObservation::Independent);
    }

    fn note_object_layout(&mut self, layout: SourceObjectObservation) {
        if self.observes_source_object_expansion() {
            self.source_object_observation = self.source_object_observation.max(layout);
        }
    }
}
