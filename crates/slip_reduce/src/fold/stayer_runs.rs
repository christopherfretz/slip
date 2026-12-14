//! Stayer runs over merged member and conditional facts (WP-300 and WP-436).
//! The map certifies cuts selected from the recorded rows.

use std::cmp::Reverse;
use std::collections::BTreeSet;
use std::slice;

use slip_model::Digest;
use slip_model::migrate::{BarrierKind, MemberUnit, StayerRun, StayerRunEdge};

use super::{BlockAcc, CondCover};

type Span = (u64, u64);

#[derive(Clone, Copy)]
pub(super) struct NestedOpening {
    pub span: Span,
    pub has_stayers: bool,
}

/// Containment over spans with nondecreasing starts and ends.
pub(super) fn contains(spans: &[Span], (lo, hi): Span) -> bool {
    let end = spans.partition_point(|&(start, _)| start <= lo);
    end > 0 && hi <= spans[end - 1].1
}

pub(super) fn intersects(spans: &[Span], (lo, hi): Span) -> bool {
    let start = spans.partition_point(|&(_, end)| end <= lo);
    lo < hi && spans.get(start).is_some_and(|&(start, _)| start < hi)
}

pub(super) fn covers(runs: &[StayerRun], row: &MemberUnit) -> bool {
    let end = runs.partition_point(|run| run.lo <= row.lo);
    end > 0 && row.hi <= runs[end - 1].hi
}

#[derive(Default)]
pub(super) struct ConditionalLayout {
    /// Disjoint whole chains with at least one unread arm. Touching chains
    /// retain distinct dispositions and refusal ranges.
    pub unread: Vec<Span>,
    branch_points: Vec<u64>,
    skipped_barriers: Vec<Span>,
}

fn is_conditional(kind: BarrierKind) -> bool {
    matches!(
        kind,
        BarrierKind::SkippedGroup
            | BarrierKind::ConditionalBranch
            | BarrierKind::ReadConditionalBranch
            | BarrierKind::ConditionalChain
    )
}

fn is_hard_barrier(kind: BarrierKind) -> bool {
    !is_conditional(kind)
        && !matches!(
            kind,
            BarrierKind::Directive
                | BarrierKind::ConditionalEnvelope
                | BarrierKind::IncludeEnvelope
                | BarrierKind::MacroEnvelope
        )
}

impl ConditionalLayout {
    pub(super) fn from_block(block: &BlockAcc, nested: &[NestedOpening]) -> Option<Self> {
        if !block.barriers.iter().any(|barrier| is_conditional(barrier.kind)) {
            return Some(Self::default());
        }
        // A skipped reading can record a conditional at member level while
        // an active reading records the enclosing member. Use containment by
        // individual merged unit rows. An overlap supplies no such evidence.
        let mut units: Vec<Span> = block
            .members
            .iter()
            .map(|m| (m.lo, m.hi))
            .chain(block.unnamed.iter().map(|m| (m.lo, m.hi)))
            .chain(block.unkeyed.iter().map(|m| (m.lo, m.hi)))
            // A conditional wholly inside a nested opening belongs to that
            // opening's planner. A chain surrounding its braces stays here.
            .chain(nested.iter().map(|opening| opening.span))
            .collect();
        units.sort_unstable_by_key(|&(lo, hi)| (lo, Reverse(hi)));
        let mut max_end = 0;
        units.retain(|&(_, hi)| {
            let extends = max_end < hi;
            max_end = max_end.max(hi);
            extends
        });

        let mut branches = BTreeSet::new();
        let mut read = BTreeSet::new();
        let mut skipped = Vec::new();
        let mut chains = Vec::new();
        for barrier in &block.barriers {
            let span = (barrier.lo, barrier.hi);
            if !is_conditional(barrier.kind) || contains(&units, span) {
                continue;
            }
            match barrier.kind {
                BarrierKind::ConditionalBranch => {
                    branches.insert(span);
                }
                BarrierKind::ReadConditionalBranch => {
                    read.insert(span);
                }
                BarrierKind::ConditionalChain => chains.push(span),
                BarrierKind::SkippedGroup => skipped.push(span),
                _ => unreachable!("only conditional kinds passed the filter"),
            }
        }
        let unread_branches: BTreeSet<_> = branches
            .iter()
            .chain(&skipped)
            .filter(|&&(lo, hi)| lo < hi && !read.contains(&(lo, hi)))
            .copied()
            .collect();
        let unread = select_unread_chains(chains, unread_branches)?;
        let branch_points = branches
            .iter()
            .filter(|&&span| !contains(&unread, span))
            .flat_map(|&(lo, hi)| [lo, hi])
            .collect();
        // The producer omits kind 5 for single, typed skips. A surviving kind
        // 5 is a hard barrier even if another reading supplied a typed row.
        Some(Self { unread, branch_points, skipped_barriers: skipped })
    }
}

/// An unread branch selects its own, innermost chain. When selected chains
/// nest, the outer selected chain is the indivisible unit.
fn select_unread_chains(mut chains: Vec<Span>, branches: BTreeSet<Span>) -> Option<Vec<Span>> {
    chains.sort_unstable_by_key(|&(lo, hi)| (lo, Reverse(hi)));
    let mut chains = chains.into_iter().peekable();
    let mut stack: Vec<Span> = Vec::new();
    let mut selected = BTreeSet::new();
    for (lo, hi) in branches {
        while let Some((start, end)) = chains.next_if(|&(start, _)| start <= lo) {
            while stack.last().is_some_and(|&(_, outer_end)| outer_end <= start) {
                stack.pop();
            }
            if stack
                .last()
                .is_some_and(|&(outer_start, outer_end)| outer_start == start || outer_end <= end)
            {
                return None;
            }
            stack.push((start, end));
        }
        let i = stack.partition_point(|&(_, end)| hi <= end).checked_sub(1)?;
        let (start, end) = stack[i];
        selected.insert((start, Reverse(end)));
    }
    let mut unread: Vec<Span> = Vec::new();
    for (lo, Reverse(hi)) in selected {
        if unread.last().is_none_or(|&(_, end)| end <= lo) {
            unread.push((lo, hi));
        }
    }
    Some(unread)
}

struct Obstacles {
    spans: Vec<Span>,
    points: Vec<u64>,
}

impl Obstacles {
    fn new(mut spans: Vec<Span>, mut points: Vec<u64>) -> Self {
        spans.sort_unstable();
        let mut merged: Vec<Span> = Vec::new();
        for (lo, hi) in spans {
            if lo == hi {
                points.push(lo);
            } else if let Some(last) = merged.last_mut()
                && lo <= last.1
            {
                last.1 = last.1.max(hi);
            } else {
                merged.push((lo, hi));
            }
        }
        points.sort_unstable();
        points.dedup();
        Self { spans: merged, points }
    }

    /// Span obstacles share a byte. A point at either cut also blocks it.
    fn between(&self, (lo, hi): Span) -> bool {
        let i = self.points.partition_point(|&p| p < lo);
        self.points.get(i).is_some_and(|&p| p <= hi) || intersects(&self.spans, (lo, hi))
    }
}

/// Overlap queries including unequal row ranges in different readings.
struct Members<'a> {
    rows: &'a [&'a MemberUnit],
    ends: Vec<u64>,
}

impl<'a> Members<'a> {
    fn new(rows: &'a [&'a MemberUnit]) -> Self {
        let mut max_end = 0;
        let ends = rows
            .iter()
            .map(|m| {
                max_end = max_end.max(m.hi);
                max_end
            })
            .collect();
        Self { rows, ends }
    }

    fn in_span(&self, (lo, hi): Span) -> impl Iterator<Item = &'a MemberUnit> {
        let first = self.ends.partition_point(|&end| end <= lo);
        self.rows[first..].iter().copied().take_while(move |m| m.lo < hi).filter(move |m| lo < m.hi)
    }
}

enum Chain {
    Empty,
    UncertifiedEmpty,
    Move,
    Stay(Vec<Digest>),
    Split(BTreeSet<Digest>),
    Stuck,
}

fn classify(
    span: Span,
    stayers: &Members<'_>,
    movers: &Members<'_>,
    hard: &Obstacles,
    nested_stayers: &[Span],
) -> Chain {
    let mut staying_rows = stayers.in_span(span).peekable();
    let mut moving_rows = movers.in_span(span).peekable();
    let obstructed = hard.between(span);
    if staying_rows.peek().is_none() {
        return if intersects(nested_stayers, span) {
            Chain::Stuck
        } else if moving_rows.peek().is_some() || obstructed {
            Chain::Move
        } else {
            Chain::Empty
        };
    }
    let (lo, hi) = span;
    let inside = |m: &MemberUnit| lo <= m.lo && m.hi <= hi;
    if obstructed || !stayers.in_span(span).all(inside) || !movers.in_span(span).all(inside) {
        Chain::Stuck
    } else if moving_rows.peek().is_some() {
        Chain::Split(moving_rows.map(|m| m.key).collect())
    } else {
        Chain::Stay(staying_rows.map(|m| m.key).collect())
    }
}

fn classified_chains<'a>(
    layout: &'a ConditionalLayout,
    spans: &[Span],
    refused: &BTreeSet<Span>,
    nested: &[NestedOpening],
    stayers: &'a [&'a MemberUnit],
    movers: &'a [&'a MemberUnit],
) -> impl Iterator<Item = (Span, Chain)> + use<'a> {
    let with_refusals = || spans.iter().copied().chain(refused.iter().copied());
    let hard = Obstacles::new(
        with_refusals().chain(layout.skipped_barriers.iter().copied()).collect(),
        Vec::new(),
    );
    let other_hard = layout.skipped_barriers.iter().any(|&(lo, hi)| lo < hi).then(|| {
        Obstacles::new(
            with_refusals()
                .chain(layout.skipped_barriers.iter().copied().filter(|&(lo, hi)| lo == hi))
                .collect(),
            Vec::new(),
        )
    });
    let nested_stayers = Obstacles::new(
        nested.iter().filter(|opening| opening.has_stayers).map(|opening| opening.span).collect(),
        Vec::new(),
    );
    let (stayers, movers) = (Members::new(stayers), Members::new(movers));
    layout.unread.iter().copied().map(move |span| {
        let kind = classify(span, &stayers, &movers, &hard, &nested_stayers.spans);
        if matches!(kind, Chain::Move)
            && other_hard.as_ref().is_some_and(|hard| !hard.between(span))
            && movers.in_span(span).next().is_none()
        {
            // Only a retained skipped row made this chain nonempty. Look
            // through it for the two-stayer case, which cannot leave the
            // unread bytes moving between retained wraps.
            (span, Chain::UncertifiedEmpty)
        } else {
            (span, kind)
        }
    })
}

enum Stayer<'a> {
    Row(&'a MemberUnit),
    Chain(Span, Vec<Digest>),
}

impl Stayer<'_> {
    fn span(&self) -> Span {
        match self {
            Self::Row(m) => (m.lo, m.hi),
            Self::Chain(span, _) => *span,
        }
    }

    fn keys(&self) -> &[Digest] {
        match self {
            Self::Row(m) => slice::from_ref(&m.key),
            Self::Chain(_, keys) => keys,
        }
    }

    fn is_chain(&self) -> bool {
        matches!(self, Self::Chain(..))
    }
}

pub(super) struct Split {
    pub span: Span,
    pub movers: BTreeSet<Digest>,
}

#[derive(Default)]
pub(super) struct RunPlan {
    pub runs: Vec<StayerRun>,
    pub splits: Vec<Split>,
    pub census: ChainCensus,
}

#[derive(Default)]
pub(super) struct ChainCensus {
    empty: u64,
    move_only: u64,
    stay: u64,
    split: u64,
    stuck: u64,
}

impl ChainCensus {
    pub(super) fn add(&mut self, other: &Self) {
        self.empty += other.empty;
        self.move_only += other.move_only;
        self.stay += other.stay;
        self.split += other.split;
        self.stuck += other.stuck;
    }

    pub(super) fn counters(self) -> impl Iterator<Item = (&'static str, u64)> {
        let counts = [
            ("m4.fold.cond_empty", self.empty),
            ("m4.fold.cond_move", self.move_only),
            ("m4.fold.cond_stay", self.stay),
            ("m4.fold.cond_split", self.split),
            ("m4.fold.cond_stuck", self.stuck),
        ];
        let observed = counts.iter().any(|&(_, n)| n > 0);
        counts.into_iter().filter(move |_| observed)
    }
}

pub(super) fn plan_runs(
    stayers: &[&MemberUnit],
    movers: &[&MemberUnit],
    block: &BlockAcc,
    refused: &BTreeSet<Span>,
    nested: &[NestedOpening],
    layout: &ConditionalLayout,
    cover: CondCover,
) -> RunPlan {
    if stayers.is_empty() && layout.unread.is_empty() {
        return RunPlan::default();
    }
    let barriers: Vec<_> =
        block.barriers.iter().filter(|b| is_hard_barrier(b.kind)).map(|b| (b.lo, b.hi)).collect();
    let barrier_spans = Obstacles::new(
        barriers.iter().chain(&layout.skipped_barriers).copied().collect(),
        Vec::new(),
    )
    .spans;
    let mut units: Vec<Stayer<'_>> = stayers
        .iter()
        .copied()
        .filter_map(|m| {
            let span = (m.lo, m.hi);
            (!refused.contains(&span)
                && !contains(&barrier_spans, span)
                && !intersects(&layout.unread, span))
            .then_some(Stayer::Row(m))
        })
        .collect();

    let mut spans: Vec<Span> = barriers
        .into_iter()
        .chain(nested.iter().map(|opening| opening.span))
        .chain(block.unnamed.iter().map(|m| (m.lo, m.hi)))
        .chain(block.unkeyed.iter().map(|m| (m.lo, m.hi)))
        .collect();
    let mut plan = RunPlan::default();
    let mut empty = Vec::new();
    let mut uncertified_empty = Vec::new();
    if !layout.unread.is_empty() {
        for (span, kind) in classified_chains(layout, &spans, refused, nested, stayers, movers) {
            match kind {
                Chain::Empty => {
                    plan.census.empty += 1;
                    empty.push(span);
                }
                Chain::UncertifiedEmpty => {
                    plan.census.stuck += 1;
                    uncertified_empty.push(span);
                }
                Chain::Move => {
                    plan.census.move_only += 1;
                    spans.push(span);
                }
                Chain::Stuck => {
                    plan.census.stuck += 1;
                    spans.push(span);
                }
                Chain::Stay(keys) => units.push(Stayer::Chain(span, keys)),
                Chain::Split(movers) => {
                    plan.census.split += 1;
                    spans.push(span);
                    plan.splits.push(Split { span, movers });
                }
            }
        }
        units.sort_unstable_by_key(Stayer::span);
    }

    spans.extend(
        layout.skipped_barriers.iter().copied().filter(|&span| !contains(&uncertified_empty, span)),
    );
    let obstacles = Obstacles::new(
        spans.into_iter().chain(movers.iter().map(|m| (m.lo, m.hi))).collect(),
        layout.branch_points.clone(),
    );
    let mut left = Vec::new();
    let mut right = Vec::new();
    if units.iter().any(Stayer::is_chain) {
        for (lo, hi) in
            movers.iter().map(|m| (m.lo, m.hi)).chain(nested.iter().map(|opening| opening.span))
        {
            if !intersects(&layout.unread, (lo, hi)) {
                left.push(hi);
                right.push(lo);
            }
        }
        left.sort_unstable();
        right.sort_unstable();
    }
    let cuts = Cuts {
        body: (block.body_lo, block.body_hi),
        unread: &layout.unread,
        cover,
        obstacles,
        empty,
        uncertified_empty,
        left,
        right,
    };
    collect_runs(units, &cuts, &mut plan);
    plan
}

struct Cuts<'a> {
    body: Span,
    unread: &'a [Span],
    cover: CondCover,
    obstacles: Obstacles,
    empty: Vec<Span>,
    uncertified_empty: Vec<Span>,
    left: Vec<u64>,
    right: Vec<u64>,
}

impl Cuts<'_> {
    fn start(&self, lo: u64) -> Option<(u64, StayerRunEdge)> {
        let i = self.left.partition_point(|&hi| hi <= lo);
        let (cut, edge) = if i == 0 {
            (self.body.0, StayerRunEdge::Brace)
        } else {
            (self.left[i - 1], StayerRunEdge::Neighbour)
        };
        self.can_extend((cut, lo)).then_some((cut, edge))
    }

    fn end(&self, hi: u64) -> Option<(u64, StayerRunEdge)> {
        let i = self.right.partition_point(|&lo| lo < hi);
        let (cut, edge) = self
            .right
            .get(i)
            .map_or((self.body.1, StayerRunEdge::Brace), |&lo| (lo, StayerRunEdge::Neighbour));
        self.can_extend((hi, cut)).then_some((cut, edge))
    }

    fn can_extend(&self, gap: Span) -> bool {
        // Branch points preserve conditional context. An empty unread chain
        // can join two stayers inside a run, never extend its outside edge.
        !self.obstacles.between(gap)
            && !intersects(&self.empty, gap)
            && !intersects(&self.uncertified_empty, gap)
    }

    fn finish(
        &self,
        (lo, hi): Span,
        chain_edges: [bool; 2],
        keys: BTreeSet<Digest>,
    ) -> Option<StayerRun> {
        let (lo, left) = if chain_edges[0] { self.start(lo)? } else { (lo, StayerRunEdge::Row) };
        let (hi, right) = if chain_edges[1] { self.end(hi)? } else { (hi, StayerRunEdge::Row) };
        Some(StayerRun { lo, hi, keys: keys.into_iter().collect(), edges: [left, right] })
    }

    fn record(
        &self,
        plan: &mut RunPlan,
        span: Span,
        chain_edges: [bool; 2],
        chains: u64,
        keys: BTreeSet<Digest>,
    ) {
        if intersects(&self.uncertified_empty, span) {
            plan.census.stuck += chains;
            return;
        }
        if let Some(run) = self.finish(span, chain_edges, keys) {
            plan.census.stay += chains;
            if self.cover == CondCover::On || !intersects(self.unread, (run.lo, run.hi)) {
                plan.runs.push(run);
            }
        } else {
            // Whole-chain stayers without a cut pair cannot leave the old name.
            plan.census.stuck += chains;
        }
    }
}

fn collect_runs(units: Vec<Stayer<'_>>, cuts: &Cuts<'_>, plan: &mut RunPlan) {
    let mut units = units.into_iter();
    let Some(first) = units.next() else { return };
    let (mut lo, mut hi) = first.span();
    let mut chain_edges = [first.is_chain(); 2];
    let mut chains = u64::from(first.is_chain());
    let mut keys: BTreeSet<_> = first.keys().iter().copied().collect();
    for unit in units {
        let (start, end) = unit.span();
        if hi < start && cuts.obstacles.between((hi, start)) {
            cuts.record(plan, (lo, hi), chain_edges, chains, std::mem::take(&mut keys));
            lo = start;
            hi = end;
            chain_edges = [unit.is_chain(); 2];
            chains = 0;
        } else if hi < end {
            hi = end;
            chain_edges[1] = unit.is_chain();
        }
        chains += u64::from(unit.is_chain());
        keys.extend(unit.keys().iter().copied());
    }
    cuts.record(plan, (lo, hi), chain_edges, chains, keys);
}
