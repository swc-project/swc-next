//! Unused group search (`unused`).
//!
//! Finds local functions and classes that only reference each other, with
//! the variables that connect them, and queues them for removal together.
//!
//! ```js
//! // Before
//! function f(e) {
//!   function a() { return b() + b(); }
//!   function b() { return a() + a(); }
//!   return e;
//! }
//!
//! // After
//! function f(e) {
//!   return e;
//! }
//! ```

use std::cell::Cell;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{Ast, Expr, ExprData, SymbolId, VisitWith};
use swc_next_ecma_semantic::ReferenceId;

use super::{
    Context, Declarations, Reduction, References,
    unused::{Container, UnusedState, members_without_keys},
};
use crate::compress::{order::Extent, value::skip_parentheses};

/// No member, edge, or index.
const NONE: u32 = u32::MAX;

/// The longest chain of uses that `GroupSearch::stays_independently` follows.
const WITNESS_CHAIN: usize = 1024;

/// An extent that holds no other extent.
const NO_EXTENT: Extent = Extent { start: 1, end: 0 };

/// The state of the group search, which later searches update.
///
/// A use outside the extent of a member is covered by the innermost extent
/// of another member that holds it. A member stays when one of its uses is
/// not covered, or is covered by a member that stays. A member is declared
/// inside the members whose extents hold it, so its uses are inside them too,
/// and the innermost extent is enough.
///
/// The search starts from functions and classes. A variable that the
/// traversal removes whole joins it when its initializer holds a use that no
/// function or class in it covers, as in `const table = { check }`, so that the
/// groups that such variables connect go away together.
pub(super) struct GroupSearch {
    /// The `pending_checked` key when the search last ran.
    checked: (usize, u32, usize),
    /// The functions and classes, then the variables, each in tree order.
    members: Vec<(SymbolId, Extent)>,
    /// The number of functions and classes in `members`.
    searched: usize,
    /// The member of each symbol, by symbol, or `NONE`. Built by the first
    /// update.
    index: Vec<u32>,
    searched_covers: Covers,
    variable_covers: Covers,
    /// Whether each member has no container. The traversal keeps such a
    /// member, so its extent covers no use.
    blocked: Vec<bool>,
    /// The blocked members, which can have containers after other
    /// reductions.
    blocked_list: Vec<u32>,
    /// Whether each member is in the search.
    active: Vec<bool>,
    /// Whether the uses of each member were scanned or are queued for a
    /// scan. A variable is scanned only when it covers a use of a member that
    /// can go away.
    scanned: Vec<bool>,
    /// The first use of each member that no member covers, with its index
    /// in the uses of the member.
    roots: Vec<Option<(ReferenceId, u32)>>,
    /// The range in `forward` of the members that cover the uses of each
    /// member, with the uses. The range is empty for a member with a root.
    ranges: Vec<(u32, u32)>,
    /// The index in `forward` from which `keep_by_other_use` looks for a use
    /// of each member.
    cursors: Vec<u32>,
    forward: Vec<(u32, ReferenceId)>,
    /// The index in `forward` of the last entry of each use. Built by the
    /// first update, as only updates read it.
    uses: Option<FxHashMap<ReferenceId, u32>>,
    liveness: Liveness,
    /// The variables that may need a scan.
    variables: Vec<u32>,
    /// The members that the current search scanned or reset.
    touched: Vec<u32>,
    /// The search in which each member was last touched.
    marks: Vec<u32>,
    /// The number of the current search.
    epoch: u32,
    /// The update in which the search for another root of each member found
    /// none.
    root_misses: Vec<u32>,
    /// The members that got containers since the last update.
    unblocked: Vec<u32>,
    /// The state of the search when `stays_independently` last found that
    /// each member stays by a chain of uses to a live root.
    independent: Vec<Cell<(u32, u32, u32, u32)>>,
    /// Counts the changes to covers and witnesses within a search.
    revision: u32,
    /// A buffer for `stays_independently`.
    chain: Cell<Vec<u32>>,
    /// The length of `Reduction::inlined_order` when the blocked members
    /// were last checked.
    inlined_seen: usize,
    /// The length of `Reduction::dead_expressions` when the blocked members
    /// were last checked.
    expressions_seen: usize,
    /// `Reduction::dead_statements` when the blocked members were last
    /// checked.
    statements_seen: u32,
    /// Whether the current search updates an earlier one, after which the
    /// unused analysis can have removed members.
    updating: bool,
}

impl Reduction {
    /// Whether `queue_unused_groups` can find a group that it did not find
    /// when it last ran: a declaration that it tracks lost a use, or a
    /// declaration without a container has one now. `Some(true)` asks for the
    /// first search, and `Some(false)` for an update of the last one.
    fn groups_work(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        pending_key: (usize, u32, usize),
    ) -> Option<bool> {
        let Some(mut search) = self.groups.take() else {
            return Some(true);
        };
        if search.checked != pending_key {
            // Without new skipped statements or moves, only new inlined
            // reads and skipped expressions can give a declaration a
            // container, and only one around or in them.
            let all =
                search.statements_seen != self.dead_statements || search.checked.2 != pending_key.2;
            search.unblock(self, ast, context, declarations, all);
            search.checked = pending_key;
        }
        let work = !self.groups_lost.is_empty() || !search.unblocked.is_empty();
        self.groups = Some(search);
        work.then_some(false)
    }

    /// Whether `queue_unused_groups` has work; see `groups_work`.
    pub(super) fn groups_stale(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        pending_key: (usize, u32, usize),
    ) -> bool {
        self.groups_work(ast, context, declarations, pending_key)
            .is_some()
    }

    /// Marks as pending the declarations that are used only in each other,
    /// as functions that only call each other, and queues them in
    /// `worklist`. Returns whether it queued any. A later search revisits
    /// only the members whose uses are covered, directly or not, by the
    /// declarations that lost uses.
    pub(super) fn queue_unused_groups(
        &mut self,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        pending_key: (usize, u32, usize),
        worklist: &mut Vec<SymbolId>,
    ) -> bool {
        let Some(fresh) = self.groups_work(ast, context, declarations, pending_key) else {
            return false;
        };
        let lost = std::mem::take(&mut self.groups_lost);
        let previous = if fresh { None } else { self.groups.take() };
        let (mut search, queued) = match previous {
            Some(mut search) => {
                let queued = search.update(self, ast, context, declarations, &lost);
                (search, queued)
            }
            None => {
                let mut search = GroupSearch::new(self, pending_key);
                let queued = search.run(self, ast, context, declarations);
                (search, queued)
            }
        };
        search.checked = pending_key;
        let mut queued: Vec<(SymbolId, Extent)> = queued
            .iter()
            .map(|&member| search.members[member as usize])
            .collect();
        queued.sort_unstable_by_key(|&(_, extent)| extent.start);
        // A member inside another member goes away with it, and the removal
        // of the other member drops the references in it, unless it is in a
        // computed key of a class, which the traversal keeps.
        let mut outer = NO_EXTENT;
        for &(symbol, extent) in &queued {
            let inside = extent.end != 0 && outer.contains(extent);
            if inside && !declarations.in_class_key(outer, extent) {
                self.unused_states[symbol.index()] = UnusedState::None;
                self.removed_symbols.insert(symbol);
                if self.write_only.contains(symbol) {
                    self.drop_writes(ast, context, symbol, worklist);
                }
                continue;
            }
            if extent.end != 0 && !inside {
                outer = extent;
            }
            self.unused_states[symbol.index()] = UnusedState::Pending;
            worklist.push(symbol);
        }
        self.groups = Some(search);
        !queued.is_empty()
    }

    /// Whether the unused analysis tracks `symbol` with live uses outside
    /// its declaration.
    fn is_lazy(&self, symbol: SymbolId) -> bool {
        matches!(self.unused_states[symbol.index()], UnusedState::Lazy { .. })
    }
}

impl GroupSearch {
    fn new(reduction: &Reduction, checked: (usize, u32, usize)) -> Box<Self> {
        let candidates = |searched: bool| {
            reduction
                .group_members
                .iter()
                .filter(move |&&(symbol, _, starts)| {
                    starts == searched && reduction.is_lazy(symbol)
                })
                .map(|&(symbol, extent, _)| (symbol, extent))
        };
        let mut members: Vec<(SymbolId, Extent)> = candidates(true).collect();
        let searched = members.len();
        // A variable joins the search only from a use of another member.
        if searched != 0 {
            members.extend(candidates(false));
        }
        let len = members.len();
        Box::new(Self {
            checked,
            searched_covers: Covers::new(&members[..searched], 0),
            variable_covers: Covers::new(&members[searched..], searched as u32),
            members,
            searched,
            index: Vec::new(),
            blocked: vec![false; len],
            blocked_list: Vec::new(),
            active: Vec::new(),
            scanned: Vec::new(),
            roots: Vec::new(),
            ranges: Vec::new(),
            cursors: Vec::new(),
            forward: Vec::new(),
            uses: None,
            liveness: Liveness::new(0),
            variables: Vec::new(),
            touched: Vec::new(),
            marks: vec![0; len],
            epoch: 0,
            root_misses: vec![0; len],
            unblocked: Vec::new(),
            independent: vec![Cell::new((0, 0, 0, 0)); len],
            revision: 0,
            chain: Cell::new(Vec::new()),
            inlined_seen: reduction.inlined_order.len(),
            expressions_seen: reduction.dead_expressions.len(),
            statements_seen: reduction.dead_statements,
            updating: false,
        })
    }

    /// Unblocks the blocked members that the unused analysis still tracks
    /// and that have containers now, for the next update. Unless `all` is
    /// set, only the members around the reads inlined since the last check
    /// are checked.
    fn unblock(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        all: bool,
    ) {
        let candidates: Vec<u32> = if all {
            self.blocked_list
                .retain(|&member| self.blocked[member as usize]);
            self.blocked_list.clone()
        } else {
            let mut candidates = Vec::new();
            let mut add = |member: u32| {
                if self.blocked[member as usize] {
                    candidates.push(member);
                }
            };
            for &node in &reduction.inlined_order[self.inlined_seen..] {
                let position = context.order.extent(node);
                self.searched_covers.each_enclosing(position, &mut add);
                self.variable_covers.each_enclosing(position, &mut add);
            }
            for &node in &reduction.dead_expressions[self.expressions_seen..] {
                let position = context.order.extent(node);
                self.searched_covers.each_enclosing(position, &mut add);
                self.variable_covers.each_enclosing(position, &mut add);
                // A declarator in skipped code goes away whole.
                self.searched_covers.each_inside(position, &mut add);
                self.variable_covers.each_inside(position, &mut add);
            }
            candidates.sort_unstable();
            candidates.dedup();
            candidates
        };
        self.inlined_seen = reduction.inlined_order.len();
        self.expressions_seen = reduction.dead_expressions.len();
        self.statements_seen = reduction.dead_statements;
        for member in candidates {
            let symbol = self.members[member as usize].0;
            if reduction.is_lazy(symbol)
                && reduction
                    .container(ast, context, declarations, symbol)
                    .is_some()
            {
                self.blocked[member as usize] = false;
                self.unblocked.push(member);
            }
        }
    }

    /// Searches all members. Returns the members to remove.
    fn run(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> Vec<u32> {
        let len = self.members.len();
        self.updating = false;
        loop {
            self.active = vec![false; len];
            self.active[..self.searched].fill(true);
            self.scanned = self.active.clone();
            self.roots = vec![None; len];
            self.ranges = vec![(0, 0); len];
            self.cursors = vec![0; len];
            self.forward.clear();
            self.uses = None;
            self.liveness = Liveness::new(len);
            self.variables.clear();
            self.touched.clear();
            self.epoch += 1;
            for member in 0..self.searched as u32 {
                if !self.blocked[member as usize] {
                    self.scan(reduction, ast, context, declarations, member);
                }
            }
            self.scan_variables(reduction, ast, context, declarations);
            if !self.block_searched(reduction, ast, context, declarations) {
                return (0..len as u32)
                    .filter(|&member| self.removable(reduction, member))
                    .collect();
            }
        }
    }

    /// Updates the search after the declarations in `lost` lost uses.
    /// Returns the members to remove.
    ///
    /// A member that stays keeps the use that made it stay. When that use is
    /// still live, the member still stays. Otherwise the member, and the
    /// members whose uses it covers, directly or not, can go away now.
    fn update(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        lost: &[SymbolId],
    ) -> Vec<u32> {
        self.updating = true;
        if self.index.is_empty() {
            self.index = vec![NONE; reduction.unused_states.len()];
            for (member, &(symbol, _)) in self.members.iter().enumerate() {
                self.index[symbol.index()] = member as u32;
            }
        }
        if self.uses.is_none() {
            let mut uses = FxHashMap::default();
            uses.reserve(self.forward.len());
            for (index, &(_, id)) in self.forward.iter().enumerate() {
                uses.insert(id, index as u32);
            }
            self.uses = Some(uses);
        }
        self.variables.clear();
        self.touched.clear();
        self.epoch += 1;
        // An unblocked member covers the uses in it now. A use that it covers
        // moves to it, and a root in it moves to the next root of its member.
        let mut forced = Vec::new();
        for member in std::mem::take(&mut self.unblocked) {
            let symbol = self.members[member as usize].0;
            let Some((container, _)) = reduction.container(ast, context, declarations, symbol)
            else {
                continue;
            };
            if (member as usize) < self.searched {
                forced.push(member);
            }
            let mut finder = References {
                ast,
                semantic: context.semantic,
                found: Vec::new(),
            };
            match container {
                Container::Function(function) => function.visit_with(&mut finder),
                Container::Declarator(declarator) => declarator.visit_with(&mut finder),
                // The traversal keeps the side effects of the computed keys.
                Container::Class(class) => members_without_keys(ast, class, &mut finder),
                Container::Effects(_) => {}
            }
            for id in finder.found {
                let Some(symbol) = context.semantic.reference(id).symbol else {
                    continue;
                };
                let Some(&inner) = self.index.get(symbol.index()) else {
                    continue;
                };
                if inner == NONE
                    || inner == member
                    || !self.active[inner as usize]
                    || !self.scanned[inner as usize]
                    || reduction.is_removed(id)
                    || !reduction.is_lazy(symbol)
                {
                    continue;
                }
                let position = context.order.extent(context.semantic.reference(id).node);
                match self.roots[inner as usize] {
                    Some((root, index)) if root == id => {
                        let next =
                            self.next_root(reduction, ast, context, declarations, inner, index + 1);
                        self.roots[inner as usize] = next;
                        self.revision += 1;
                        match next {
                            Some((next, _)) => {
                                if self.liveness.stays[inner as usize] {
                                    self.liveness.witnesses[inner as usize] = Some((NONE, next));
                                }
                            }
                            None => forced.push(inner),
                        }
                    }
                    // The member stays by its root, and its covers past the
                    // root were not recorded.
                    Some(_) => {}
                    None => {
                        let Some(&index) = self.uses.as_ref().and_then(|uses| uses.get(&id)) else {
                            continue;
                        };
                        let (start, end) = self.ranges[inner as usize];
                        if !(start..end).contains(&index) || self.forward[index as usize].1 != id {
                            continue;
                        }
                        match self.cover_of(reduction, ast, context, declarations, position) {
                            Some(cover) if cover != self.forward[index as usize].0 => {
                                self.forward[index as usize].0 = cover;
                                self.revision += 1;
                                self.liveness.link(cover, inner, index);
                                if self.marks[inner as usize] != self.epoch
                                    && !self.keep_by_other_use(reduction, inner)
                                {
                                    self.marks[inner as usize] = self.epoch;
                                    self.touched.push(inner);
                                }
                            }
                            Some(_) => {}
                            None => forced.push(inner),
                        }
                    }
                }
            }
        }
        for &member in &forced {
            self.root_misses[member as usize] = self.epoch;
            if self.marks[member as usize] != self.epoch {
                self.marks[member as usize] = self.epoch;
                self.touched.push(member);
            }
        }
        for &symbol in lost {
            let member = self.index[symbol.index()];
            if member != NONE
                && self.active[member as usize]
                && !self.blocked[member as usize]
                && self.marks[member as usize] != self.epoch
                && reduction.is_lazy(symbol)
                && !self.kept(reduction, member)
            {
                // A member that has another root still stays, and so do the
                // members whose uses it covers.
                if self.liveness.stays[member as usize]
                    && let Some((_, index)) = self.roots[member as usize]
                {
                    match self.next_root(reduction, ast, context, declarations, member, index + 1) {
                        Some(root) => {
                            self.roots[member as usize] = Some(root);
                            self.liveness.witnesses[member as usize] = Some((NONE, root.0));
                            self.revision += 1;
                            continue;
                        }
                        None => self.root_misses[member as usize] = self.epoch,
                    }
                }
                if self.keep_by_other_use(reduction, member) {
                    continue;
                }
                self.marks[member as usize] = self.epoch;
                self.touched.push(member);
            }
        }
        let mut next = 0;
        while let Some(&cover) = self.touched.get(next) {
            next += 1;
            let mut covered = self
                .liveness
                .covered(reduction, &self.forward, cover)
                .collect::<Vec<_>>();
            covered.sort_unstable();
            covered.dedup();
            for member in covered {
                if self.marks[member as usize] != self.epoch
                    && reduction.is_lazy(self.members[member as usize].0)
                    && !self.keep_by_other_use(reduction, member)
                {
                    self.marks[member as usize] = self.epoch;
                    self.touched.push(member);
                }
            }
        }
        if self.touched.is_empty() {
            return Vec::new();
        }
        let changed = self.touched.clone();
        // A member whose root went away, or a variable that was not scanned,
        // needs a new scan. The covers of the live uses of other members do
        // not change.
        let mut rescan = Vec::new();
        for &member in &changed {
            self.liveness.stays[member as usize] = false;
            if !self.scanned[member as usize] {
                self.scanned[member as usize] = true;
            } else if self.root_misses[member as usize] == self.epoch {
                // The search for another root found none, or the member got
                // a new cover.
            } else if let Some((id, index)) = self.roots[member as usize] {
                if !reduction.is_removed(id) {
                    continue;
                }
                // The uses before the root were covered, so the search for
                // another root continues after it.
                let next = self.next_root(reduction, ast, context, declarations, member, index + 1);
                self.roots[member as usize] = next;
                if next.is_some() {
                    continue;
                }
            } else {
                continue;
            }
            self.liveness.renew(member);
            rescan.push(member);
        }
        rescan.sort_unstable();
        for &member in &changed {
            if rescan.binary_search(&member).is_err()
                && let Some(witness) = self.witness(reduction, member)
            {
                self.liveness
                    .keep(reduction, &self.forward, member, witness);
            }
        }
        for &member in &rescan {
            self.scan(reduction, ast, context, declarations, member);
        }
        for &member in &changed {
            if !self.liveness.stays[member as usize] {
                self.queue_variables(member);
            }
        }
        loop {
            self.scan_variables(reduction, ast, context, declarations);
            let start = self.blocked_list.len();
            if !self.block_searched(reduction, ast, context, declarations) {
                break;
            }
            // A blocked member covers no use, so the uses that it covered
            // need new covers.
            for index in start..self.blocked_list.len() {
                let cover = self.blocked_list[index];
                let mut covered = self
                    .liveness
                    .covered(reduction, &self.forward, cover)
                    .collect::<Vec<_>>();
                covered.sort_unstable();
                covered.dedup();
                for member in covered {
                    if reduction.is_lazy(self.members[member as usize].0) {
                        self.scan(reduction, ast, context, declarations, member);
                    }
                }
            }
        }
        self.touched
            .iter()
            .copied()
            .filter(|&member| self.removable(reduction, member))
            .collect()
    }

    /// The first use of `member` from the index `start` in its uses that no
    /// member covers, with its index. A variable that the traversal can
    /// remove joins the search as in `scan`.
    fn next_root(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        member: u32,
        start: u32,
    ) -> Option<(ReferenceId, u32)> {
        let semantic = context.semantic;
        let order = context.order;
        let (symbol, extent) = self.members[member as usize];
        let write_only = reduction.write_only.contains(symbol);
        let uses = semantic.uses(symbol);
        for index in start..uses.len() as u32 {
            let id = uses[index as usize];
            if reduction.is_removed(id) {
                continue;
            }
            let node = semantic.reference(id).node;
            let position = order.extent(node);
            if extent.end != 0 && extent.contains(position)
                || write_only && reduction.writes.contains_key(&node)
            {
                continue;
            }
            if self
                .cover_of(reduction, ast, context, declarations, position)
                .is_none()
            {
                return Some((id, index));
            }
        }
        None
    }

    /// Whether `member`, which stays, still stays by another live use that a
    /// member covers whose reason to stay does not depend on this update, and
    /// records the use. If the cover does not stay after this update, the
    /// update reaches `member` from it.
    fn keep_by_other_use(&mut self, reduction: &Reduction, member: u32) -> bool {
        if !self.liveness.stays[member as usize] || self.roots[member as usize].is_some() {
            return false;
        }
        // The use that kept the member before is checked first.
        if self.liveness.witnesses[member as usize]
            .is_some_and(|witness| witness.0 != NONE && self.keeps(reduction, member, witness))
        {
            return true;
        }
        let (mut start, end) = self.ranges[member as usize];
        while start < end && reduction.is_removed(self.forward[start as usize].1) {
            start += 1;
        }
        self.ranges[member as usize].0 = start;
        // The search continues after the use that kept the member last time,
        // so that later updates do not check the same uses again.
        let cursor = self.cursors[member as usize].clamp(start, end);
        let found = (cursor..end)
            .chain(start..cursor)
            .find(|&index| self.keeps(reduction, member, self.forward[index as usize]));
        let Some(index) = found else {
            return false;
        };
        self.cursors[member as usize] = index + 1;
        self.liveness.witnesses[member as usize] = Some(self.forward[index as usize]);
        self.revision += 1;
        true
    }

    /// Whether the live use in `witness` keeps `member` independently of
    /// this update; see `keep_by_other_use`.
    fn keeps(&self, reduction: &Reduction, member: u32, (cover, id): (u32, ReferenceId)) -> bool {
        self.current(member, (cover, id))
            && !reduction.is_removed(id)
            && self.marks[cover as usize] != self.epoch
            && (!reduction.is_lazy(self.members[cover as usize].0)
                || self.liveness.stays[cover as usize]
                    && self.stays_independently(reduction, cover, member))
    }

    /// Whether `cover` stays by a chain of uses to a live root that does not
    /// pass through `member` or a member that this update revisits. A longer
    /// chain than `WITNESS_CHAIN` counts as dependent, and the update
    /// revisits `member` instead.
    fn stays_independently(&self, reduction: &Reduction, cover: u32, member: u32) -> bool {
        // A chain checked since the last change to the revisited or blocked
        // members, the covers, and the witnesses still holds. It cannot pass
        // through `member`, whose witness has not changed since.
        let stamp = (
            self.epoch,
            self.revision,
            self.touched.len() as u32,
            self.blocked_list.len() as u32,
        );
        let mut chain = self.chain.take();
        chain.clear();
        let mut current = cover;
        let mut independent = false;
        for _ in 0..WITNESS_CHAIN {
            if current == member || self.marks[current as usize] == self.epoch {
                break;
            }
            if self.independent[current as usize].get() == stamp {
                independent = true;
                break;
            }
            chain.push(current);
            match self.liveness.witnesses[current as usize] {
                Some((NONE, id)) => {
                    independent = self.current(current, (NONE, id)) && !reduction.is_removed(id);
                    break;
                }
                Some((next, id))
                    if self.current(current, (next, id))
                        && !reduction.is_removed(id)
                        && !self.blocked[next as usize]
                        && (self.liveness.stays[next as usize]
                            || !reduction.is_lazy(self.members[next as usize].0)) =>
                {
                    if !reduction.is_lazy(self.members[next as usize].0) {
                        independent = true;
                        break;
                    }
                    current = next;
                }
                _ => break,
            }
        }
        // A cached chain through `member` would justify `member` by itself.
        if independent && chain.iter().all(|&node| node != member) {
            for &node in &chain {
                self.independent[node as usize].set(stamp);
            }
        } else {
            independent = false;
        }
        self.chain.set(chain);
        independent
    }

    /// Whether `witness` is still a use of `member` as its last scan or an
    /// unblocked cover recorded it: its root, or a use with that cover.
    fn current(&self, member: u32, (cover, id): (u32, ReferenceId)) -> bool {
        if cover == NONE {
            return self.roots[member as usize].is_some_and(|(root, _)| root == id);
        }
        let (start, end) = self.ranges[member as usize];
        self.uses
            .as_ref()
            .and_then(|uses| uses.get(&id))
            .is_some_and(|&index| {
                (start..end).contains(&index) && self.forward[index as usize] == (cover, id)
            })
    }

    /// Whether `member` stays by the use that made it stay.
    fn kept(&self, reduction: &Reduction, member: u32) -> bool {
        self.liveness.stays[member as usize]
            && self.liveness.witnesses[member as usize].is_some_and(|(cover, id)| {
                self.current(member, (cover, id))
                    && !reduction.is_removed(id)
                    && (cover == NONE
                        || self.liveness.stays[cover as usize]
                            && !self.blocked[cover as usize]
                            && reduction.is_lazy(self.members[cover as usize].0))
            })
    }

    /// Finds the members that cover the uses of `member`, and updates which
    /// members stay.
    fn scan(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        member: u32,
    ) {
        let semantic = context.semantic;
        let order = context.order;
        if self.marks[member as usize] != self.epoch {
            self.marks[member as usize] = self.epoch;
            self.touched.push(member);
        }
        let (symbol, extent) = self.members[member as usize];
        let write_only = reduction.write_only.contains(symbol);
        let start = self.forward.len();
        let mut root = None;
        for (index, &id) in (0..).zip(semantic.uses(symbol)) {
            if reduction.is_removed(id) {
                continue;
            }
            let node = semantic.reference(id).node;
            let position = order.extent(node);
            if extent.end != 0 && extent.contains(position)
                || write_only && reduction.writes.contains_key(&node)
            {
                continue;
            }
            let Some(cover) = self.cover_of(reduction, ast, context, declarations, position) else {
                root = Some((id, index));
                break;
            };
            self.forward.push((cover, id));
        }
        if root.is_some() {
            self.forward.truncate(start);
        }
        let end = self.forward.len();
        self.roots[member as usize] = root;
        self.ranges[member as usize] = (start as u32, end as u32);
        self.cursors[member as usize] = start as u32;
        self.liveness.renew(member);
        for index in start..end {
            let (cover, id) = self.forward[index];
            self.liveness.link(cover, member, index as u32);
            if let Some(uses) = &mut self.uses {
                uses.insert(id, index as u32);
            }
        }
        let witness = root.map(|(id, _)| (NONE, id)).or_else(|| {
            self.forward[start..end]
                .iter()
                .copied()
                .find(|&(cover, _)| self.liveness.stays[cover as usize])
        });
        match witness {
            Some(witness) => self
                .liveness
                .keep(reduction, &self.forward, member, witness),
            None => self.queue_variables(member),
        }
    }

    /// The member with the innermost extent that covers a use at `position`.
    /// A variable joins the search when the traversal can remove it, and is
    /// blocked otherwise. A variable in a function or class that stays can
    /// still go away with the members whose uses it covers.
    fn cover_of(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
        position: Extent,
    ) -> Option<u32> {
        let Self {
            updating,
            members,
            searched_covers,
            variable_covers,
            blocked,
            blocked_list,
            active,
            ..
        } = self;
        let covers = |blocked: &[bool], cover: u32| {
            !blocked[cover as usize] && (!*updating || reduction.is_lazy(members[cover as usize].0))
        };
        // The extent of a class declaration is its body. The traversal keeps
        // the side effects of its computed keys, so a use in them stays.
        let searched = searched_covers.enclosing(position, |cover| {
            covers(blocked, cover)
                && !declarations.in_class_key(members[cover as usize].1, position)
        });
        while let Some(variable) =
            variable_covers.enclosing(position, |cover| covers(blocked, cover))
        {
            // Only a variable in the function or class is closer to the use.
            if searched.is_some_and(|searched| {
                members[variable as usize].1.start < members[searched as usize].1.start
            }) {
                break;
            }
            if active[variable as usize]
                || reduction
                    .container(ast, context, declarations, members[variable as usize].0)
                    .is_some()
            {
                active[variable as usize] = true;
                return Some(variable);
            }
            blocked[variable as usize] = true;
            blocked_list.push(variable);
        }
        searched
    }

    /// Queues for a scan the variables that cover a use of `member` and were
    /// not scanned.
    fn queue_variables(&mut self, member: u32) {
        let (start, end) = self.ranges[member as usize];
        for index in start..end {
            let (cover, _) = self.forward[index as usize];
            if !self.scanned[cover as usize] {
                self.scanned[cover as usize] = true;
                self.variables.push(cover);
            }
        }
    }

    /// Scans the queued variables that cover a use of a member that can go
    /// away.
    fn scan_variables(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) {
        while let Some(variable) = self.variables.pop() {
            if self
                .liveness
                .covers_removable(reduction, &self.forward, variable)
            {
                self.scan(reduction, ast, context, declarations, variable);
            } else {
                // A later use that it covers can queue it again.
                self.scanned[variable as usize] = false;
            }
        }
    }

    /// The live use of `member` that makes it stay by its last scan: its
    /// root, or a use that a member that stays covers. A member that the
    /// unused analysis no longer tracks is kept, and stays.
    fn witness(&self, reduction: &Reduction, member: u32) -> Option<(u32, ReferenceId)> {
        if let Some((id, _)) = self.roots[member as usize] {
            return (!reduction.is_removed(id)).then_some((NONE, id));
        }
        let (start, end) = self.ranges[member as usize];
        self.forward[start as usize..end as usize]
            .iter()
            .copied()
            .find(|&(cover, id)| {
                !reduction.is_removed(id)
                    && (self.liveness.stays[cover as usize]
                        || !reduction.is_lazy(self.members[cover as usize].0))
            })
    }

    /// Blocks the touched functions and classes that can go away but have no
    /// containers. Returns whether it blocked any.
    fn block_searched(
        &mut self,
        reduction: &Reduction,
        ast: &Ast<'_>,
        context: &Context<'_, '_>,
        declarations: &Declarations,
    ) -> bool {
        let mut blocked = false;
        for index in 0..self.touched.len() {
            let member = self.touched[index];
            if (member as usize) < self.searched
                && !self.liveness.stays[member as usize]
                && !self.blocked[member as usize]
                && reduction
                    .container(ast, context, declarations, self.members[member as usize].0)
                    .is_none()
            {
                self.blocked[member as usize] = true;
                self.blocked_list.push(member);
                blocked = true;
            }
        }
        blocked
    }

    /// Whether `member` goes away with its group. A variable whose uses were
    /// not scanned covers only members that stay, and stays.
    fn removable(&self, reduction: &Reduction, member: u32) -> bool {
        let index = member as usize;
        self.active[index]
            && self.scanned[index]
            && !self.blocked[index]
            && !self.liveness.stays[index]
            && reduction.is_lazy(self.members[index].0)
    }
}

/// Which members of a `GroupSearch` stay, kept up to date as the search
/// finds uses: a member stays when one of its uses is not covered, or is
/// covered by a member that stays.
struct Liveness {
    stays: Vec<bool>,
    /// The use that made each member stay, with the member that covers it,
    /// or `NONE` for a root.
    witnesses: Vec<Option<(u32, ReferenceId)>>,
    /// The last edge of each cover in `edges`, or `NONE`.
    last: Vec<u32>,
    /// The member whose use the cover of each edge covers, the previous edge
    /// of the same cover, the generation of the member when the edge was
    /// added, and the index of the use in `GroupSearch::forward`. An edge
    /// holds while that entry still names its cover.
    edges: Vec<(u32, u32, u32, u32)>,
    /// The generation of each member. A new scan of a member drops its old
    /// edges.
    generation: Vec<u32>,
    stack: Vec<u32>,
}

impl Liveness {
    fn new(len: usize) -> Self {
        Self {
            stays: vec![false; len],
            witnesses: vec![None; len],
            last: vec![NONE; len],
            edges: Vec::new(),
            generation: vec![0; len],
            stack: Vec::new(),
        }
    }

    /// Drops the edges of the uses of `member`.
    fn renew(&mut self, member: u32) {
        self.generation[member as usize] += 1;
    }

    /// Records that `cover` covers the use at `index` in `forward` of
    /// `member`.
    fn link(&mut self, cover: u32, member: u32, index: u32) {
        self.edges.push((
            member,
            self.last[cover as usize],
            self.generation[member as usize],
            index,
        ));
        self.last[cover as usize] = self.edges.len() as u32 - 1;
    }

    /// The live edges of `cover`, as the members whose uses it covers, with
    /// the uses.
    fn edges<'s>(
        &'s self,
        reduction: &'s Reduction,
        forward: &'s [(u32, ReferenceId)],
        cover: u32,
    ) -> impl Iterator<Item = (u32, ReferenceId)> + 's {
        let mut edge = self.last[cover as usize];
        std::iter::from_fn(move || {
            loop {
                let &(member, previous, generation, index) = self.edges.get(edge as usize)?;
                edge = previous;
                let (current, id) = forward[index as usize];
                if generation == self.generation[member as usize]
                    && current == cover
                    && !reduction.is_removed(id)
                {
                    return Some((member, id));
                }
            }
        })
    }

    /// The members whose live uses `cover` covers.
    fn covered<'s>(
        &'s self,
        reduction: &'s Reduction,
        forward: &'s [(u32, ReferenceId)],
        cover: u32,
    ) -> impl Iterator<Item = u32> + 's {
        self.edges(reduction, forward, cover)
            .map(|(member, _)| member)
    }

    /// Marks `member`, which stays by `witness`, and the members whose uses
    /// it covers, as staying.
    fn keep(
        &mut self,
        reduction: &Reduction,
        forward: &[(u32, ReferenceId)],
        member: u32,
        witness: (u32, ReferenceId),
    ) {
        if self.stays[member as usize] {
            return;
        }
        self.stays[member as usize] = true;
        self.witnesses[member as usize] = Some(witness);
        self.stack.push(member);
        while let Some(cover) = self.stack.pop() {
            let mut edge = self.last[cover as usize];
            while let Some(&(member, previous, generation, index)) = self.edges.get(edge as usize) {
                edge = previous;
                let (current, id) = forward[index as usize];
                if generation == self.generation[member as usize]
                    && current == cover
                    && !self.stays[member as usize]
                    && !reduction.is_removed(id)
                {
                    self.stays[member as usize] = true;
                    self.witnesses[member as usize] = Some((cover, id));
                    self.stack.push(member);
                }
            }
        }
    }

    /// Whether `cover` covers a live use of a member that does not stay.
    fn covers_removable(
        &self,
        reduction: &Reduction,
        forward: &[(u32, ReferenceId)],
        cover: u32,
    ) -> bool {
        self.covered(reduction, forward, cover)
            .any(|member| !self.stays[member as usize])
    }
}

/// The extents of the members of a `GroupSearch`, in tree order, to find the
/// innermost one that holds a use.
struct Covers {
    /// The start of each extent, for the binary search.
    starts: Vec<u32>,
    /// The end of each extent, its member, and the index of the innermost
    /// extent that holds it.
    entries: Vec<(u32, u32, Option<u32>)>,
}

impl Covers {
    /// The extents of `members`, which are sorted by start, except the ones
    /// that hold no references. The index of each member is `first` plus its
    /// index in `members`.
    fn new(members: &[(SymbolId, Extent)], first: u32) -> Self {
        let mut starts = Vec::with_capacity(members.len());
        let mut entries: Vec<(u32, u32, Option<u32>)> = Vec::with_capacity(members.len());
        let mut open: Vec<u32> = Vec::new();
        for (member, &(_, extent)) in members.iter().enumerate() {
            if extent.end == 0 {
                continue;
            }
            while open
                .last()
                .is_some_and(|&cover| entries[cover as usize].0 <= extent.start)
            {
                open.pop();
            }
            starts.push(extent.start);
            entries.push((extent.end, first + member as u32, open.last().copied()));
            open.push(entries.len() as u32 - 1);
        }
        Self { starts, entries }
    }

    /// Calls `f` with each member whose extent is in `extent`.
    fn each_inside(&self, extent: Extent, f: &mut impl FnMut(u32)) {
        let start = self.starts.partition_point(|&start| start < extent.start);
        for index in start..self.starts.len() {
            if self.starts[index] >= extent.end {
                break;
            }
            f(self.entries[index].1);
        }
    }

    /// Calls `f` with each member whose extent holds `extent`, from the
    /// innermost one.
    fn each_enclosing(&self, extent: Extent, f: &mut impl FnMut(u32)) {
        let mut cover = self
            .starts
            .partition_point(|&start| start <= extent.start)
            .checked_sub(1)
            .map(|index| index as u32);
        while let Some(index) = cover {
            let (end, member, parent) = self.entries[index as usize];
            if extent.end <= end {
                f(member);
            }
            cover = parent;
        }
    }

    /// The member with the innermost extent that holds `extent` among the
    /// members that `accept` accepts.
    fn enclosing(&self, extent: Extent, accept: impl Fn(u32) -> bool) -> Option<u32> {
        let mut cover = self
            .starts
            .partition_point(|&start| start <= extent.start)
            .checked_sub(1)
            .map(|index| index as u32);
        while let Some(index) = cover {
            let (end, member, parent) = self.entries[index as usize];
            if extent.end <= end && accept(member) {
                return Some(member);
            }
            cover = parent;
        }
        None
    }
}

/// Whether `init` is a function or a class, which the group search starts
/// from.
pub(super) fn is_function_or_class(ast: &Ast<'_>, init: Option<Expr>) -> bool {
    init.is_some_and(|init| {
        matches!(
            ast.expr_data(skip_parentheses(ast, init)),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_) | ExprData::Class(_)
        )
    })
}
