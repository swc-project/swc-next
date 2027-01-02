//! Case-equivalent code points for Unicode-aware patterns. Build the index
//! only when a rewrite needs to apply simple case folding at compile time.

use std::{ops::Range, sync::OnceLock};

use icu_casemap::CaseMapper;
use icu_collections::codepointinvlist::{CodePointInversionList, CodePointInversionListBuilder};
use icu_properties::{CodePointSetData, props::Cased};

struct Classes {
    groups: Vec<u32>,
    members: Vec<(u32, Range<usize>)>,
}

fn classes() -> &'static Classes {
    static DATA: OnceLock<Classes> = OnceLock::new();
    DATA.get_or_init(|| {
        let mapper = CaseMapper::new();
        let mut pairs = Vec::new();
        // Cased includes lowercase, uppercase and titlecase characters.
        // Changes_When_Casefolded describes full folding after decomposition,
        // so it omits some characters with a nontrivial simple mapping.
        for cp in CodePointSetData::new::<Cased>().iter_ranges().flatten() {
            let Some(ch) = char::from_u32(cp) else {
                continue;
            };
            let folded = mapper.simple_fold(ch) as u32;
            if folded != cp {
                pairs.push((folded, folded));
                pairs.push((folded, cp));
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        let mut groups = Vec::with_capacity(pairs.len());
        let mut members = Vec::with_capacity(pairs.len());
        for group in pairs.chunk_by(|a, b| a.0 == b.0) {
            let start = groups.len();
            groups.extend(group.iter().map(|&(_, cp)| cp));
            members.extend(group.iter().map(|&(_, cp)| (cp, start..groups.len())));
        }
        members.sort_unstable_by_key(|&(cp, _)| cp);
        Classes { groups, members }
    })
}

/// The entire class, including the input, or an empty slice for a singleton.
pub(super) fn equivalents(cp: u32) -> &'static [u32] {
    let data = classes();
    let Ok(index) = data.members.binary_search_by_key(&cp, |&(ch, _)| ch) else {
        return &[];
    };
    &data.groups[data.members[index].1.clone()]
}

/// Add the case variants of the input to a builder that already contains it.
pub(super) fn close(
    input: &CodePointInversionList<'_>,
    target: &mut CodePointInversionListBuilder,
) {
    let data = classes();
    for range in input.iter_ranges() {
        let (start, end) = range.into_inner();
        let lo = data.members.partition_point(|&(cp, _)| cp < start);
        for &(cp, ref group) in &data.members[lo..] {
            if cp > end {
                break;
            }
            for &other in &data.groups[group.clone()] {
                if !(start..=end).contains(&other) {
                    target.add32(other);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_case_folding() {
        let mapper = CaseMapper::new();
        let candidates = CodePointSetData::new::<Cased>();
        for ch in char::MIN..=char::MAX {
            let folded = mapper.simple_fold(ch);
            if folded != ch {
                assert!(candidates.contains(ch), "{ch:?}");
                assert!(equivalents(ch as u32).contains(&(folded as u32)));
            }
        }
    }
}
