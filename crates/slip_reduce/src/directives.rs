//! Fold rule `U1Directives`: the fold-level decision for each owned
//! `using namespace` directive under `--from` (WP-305, design `09` §7 U1,
//! `docs/design/notes/conv-plan-2.md` §3 step 1, `spec/migrate.md` §2.2).
//!
//! Reads fact kind 21 (`directives`) from every blob and, once the stay set has
//! converged, writes per-file basis extension 21 ([`DirectiveDecisions`]) with the
//! directives that are not `keep`. P0 reads it as the after-image directive set; P0
//! walks every name again, so this decision only says what the image writes at the
//! directive, never whether a name keeps its meaning.
//!
//! The decision is a union over observers (every blob of the file):
//!
//! - `retarget` when some unit reached through it moves, none stays (no stayer key, no
//!   `reached_unkeyed`), no stayer's view of the nominated namespace is declared
//!   before it, and every observer shows a moving member declared before it (the
//!   movers' view exists there in the image). A stayer's view before it is
//!   `before_unkeyed`, a stayer in `before_sample`, or, where the sample does not
//!   tell (`has_more_before`), any stayer declared directly in the nominated
//!   namespace (the stay set). An observer's earlier nested member can also
//!   witness the old view if it stays. A directive that
//!   reaches nothing is retargeted under the same rules: kept, it could name a
//!   namespace the image no longer declares.
//! - `pair` when a stayer is reached or has a view before it, with the movers'
//!   view in every observer, and the directive is not at block scope (a pair there
//!   adds a statement to the function body, which verify reads as a changed body:
//!   `keep`, per-use). The movers' view before it is a movers' part of the
//!   nominee, so it is paired whether or not a reached unit moves (WP-343): kept
//!   alone, the directive would name only the stayers' part, which verify reports
//!   as a dropped nomination (`spec/verify.md` §8). Its subjects are the moving
//!   units reached through it (the image directive serves them), else the movers
//!   of the observers' before-samples.
//! - `pair_guarded` (WP-343) where `pair`'s view is missing: a directive at
//!   translation-unit scope in every observer, not at block scope, with a stayers'
//!   part as for `pair` and a movers' part (a reached mover, or a mover declared in
//!   the nominee or below it, corpus-wide). The image directive is preceded by an
//!   empty opening of its nominee (the guard), which declares the movers' view
//!   there. Its subjects are as for `pair`, else the least eight movers declared in
//!   the nominee or below it.
//! - `refuse_visibility` for a namespace-scope directive that reaches movers only
//!   and lacks independent evidence of a prior stayer view, when a pair would rely
//!   on a corpus-wide nested stayer or the observer reaches a nested mover but has
//!   no prior direct member recorded. The nested sample is capped independently;
//!   a truncated sample without a stayer cannot establish the old view.
//!   Kiln's witnesses decide such a directive first (WP-255): where the movers'
//!   view precedes it (a moving direct member before it, or, WP-266, a moving
//!   member below the nominee, no stayer in the nested sample, and that sample
//!   whole or no stayer declared below the nominee)
//!   and, in every observer, Kiln's exact list shows that every
//!   lookup through it found a declaration that moves, it is retargeted (it then
//!   names only the movers' part, which is all any lookup used). Otherwise (a
//!   stayer or unkeyed declaration found through it, or a list Kiln cannot give
//!   exactly) it is refused. The reached moving keys and the moving keys of the
//!   exact witnesses are the refusal pins.
//! - WP-266: no directive that reaches a mover is retargeted, by either rule above,
//!   where some observer declares a stayers' part of the nominee after it (a later
//!   member in or below the nominee that stays or has no key, or a truncated later
//!   sample where a stayer is declared in or below it): it is `refuse_visibility`.
//! - A reached or sampled key the fold does not know counts as a stayer.
//! - `keep` otherwise (no movers' view outside translation-unit scope, or no
//!   stayers' part and no view to retarget into), and whenever observers disagree
//!   on the nominated namespace.
//! - Entities already in the destination (residents) come into view wherever the image
//!   names it in a directive. In a fold that only proposes (`FoldContext::proposes`, every
//!   `slip migrate run`) none of the rules above is read then. The directive is kept as
//!   written where one of its own observers shows a part that stays (WP-1088): a stayer or
//!   an unkeyed declaration that is reached, or that is in the record as declared in or
//!   below the nominee, before the directive or after it. Otherwise it is retargeted: kept,
//!   it could name a namespace that is gone. A stayer that only another file declares, or
//!   that a cut sample may leave out, keeps nothing (WP-1107). Nor does an entity that is
//!   found through the directive and not shown to be declared in or below the nominee keep it
//!   by itself, such as one that a using-declaration there names (WP-1114), but for a
//!   directive at block scope, which any stayer found through it keeps. A namespace that is
//!   found through the directive counts as one that stays only where a reader of the directive
//!   declares a stayer in it or below it (WP-1120). The image is parsed again,
//!   and the digest judges what a resident changes. A fold that nothing judges keeps every
//!   directive beside residents (`SF-1` of the WP-245 review).

use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVES, DirectiveAfter, DirectiveDecision, DirectiveDecisions, DirectiveScope,
    DirectiveWitnessRecord, DirectivesFact, FACT_KIND_DIRECTIVES, FactRow, StayReason,
    local_unit_key,
};

use crate::fold::{FoldContext, FoldRule};

/// What one observer (blob) recorded for one directive.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts of one observer's record")]
struct Seen {
    /// The blob with the record: its readers are readers of the directive (WP-1120).
    blob: u32,
    repeated: bool,
    nominated: Vec<Vec<u8>>,
    reached: Vec<Digest>,
    before_sample: Vec<Digest>,
    has_more_before: bool,
    reached_unkeyed: bool,
    before_unkeyed: bool,
    before_nested_sample: Vec<Digest>,
    has_more_before_nested: bool,
    before_nested_unkeyed: bool,
    block: bool,
    tu_scope: bool,
    /// Kiln's witnesses of the directive in this observer (WP-255).
    witnesses: DirectiveWitnessRecord,
    after_sample: Vec<Digest>,
    has_more_after: bool,
    after_unkeyed: bool,
}

/// The most units a pair that reaches no mover names as its subjects from the
/// nominee's movers (WP-343): any one of them still moving keeps the pair.
const PAIR_SUBJECTS_CAP: usize = 8;

/// Fold rule `u1-directives` (WP-305). Adds nothing to the stay set.
#[derive(Clone, Debug, Default)]
pub struct U1Directives {
    /// By file, then by the directive's byte offset: every observer's record.
    seen: BTreeMap<Vec<u8>, BTreeMap<u64, Vec<Seen>>>,
    /// Made once per fold at the first `finish_file`.
    sides: Option<Sides>,
    /// The blob whose rows are ingested.
    blob: u32,
    /// WP-1120: by namespace, the readers that declare a stayer in it or below it
    /// ([`crate::fold::Readers::declaring`]), for the namespaces asked about so far.
    stayers_read: BTreeMap<Vec<Vec<u8>>, Option<BTreeSet<u32>>>,
}

/// The namespaces the converged stay set gives to each side.
#[derive(Clone, Debug)]
pub(crate) struct Sides {
    /// The stayers by the namespace path they are declared in (the converged stay set
    /// and dependency entities).
    stayers: BTreeMap<Vec<Vec<u8>>, BTreeSet<Digest>>,
    /// The namespaces of internal-linkage units, keyed by their scoped keys
    /// (`local_unit_key`).
    locals: BTreeMap<Digest, Vec<Vec<u8>>>,
    /// The moving units by the namespace path they are declared in (WP-343).
    movers: BTreeMap<Vec<Vec<u8>>, BTreeSet<Digest>>,
}

impl Sides {
    pub(crate) fn new(ctx: &FoldContext<'_>) -> Self {
        let locals = ctx
            .local_entities
            .iter()
            .map(|((k, f), e)| (local_unit_key(k, f), e.namespace_path.clone()))
            .collect();
        let local = ctx.local_entities.iter().map(|((k, f), e)| (k, local_unit_key(k, f), e));
        let mut stayers: BTreeMap<Vec<Vec<u8>>, BTreeSet<Digest>> = BTreeMap::new();
        for (k, unit, e) in ctx.entities.iter().map(|(k, e)| (k, *k, e)).chain(local) {
            // A dependency's declaration never moves: its opening stays too.
            if ctx.stay_set.contains_key(k) || e.ever_dependency {
                stayers.entry(e.namespace_path.clone()).or_default().insert(unit);
            }
        }
        let local = ctx.local_entities.iter().map(|((k, f), e)| (local_unit_key(k, f), e));
        let mut movers: BTreeMap<Vec<Vec<u8>>, BTreeSet<Digest>> = BTreeMap::new();
        for (k, e) in ctx.entities.iter().map(|(k, e)| (*k, e)).chain(local) {
            if !ctx.stay_set.contains_key(&k) && !e.ever_dependency {
                movers.entry(e.namespace_path.clone()).or_default().insert(k);
            }
        }
        Self { stayers, locals, movers }
    }

    /// A key the fold does not know (no members fact declares it; e.g. a C-linkage
    /// function declared in a dependency's namespace) is never shown to move: it
    /// counts as a stayer (fail closed, as the fold's WA3). Nothing says where such an
    /// entity is declared: beside judged residents one that is found through a directive
    /// keeps it only as [`Self::stays_in`] and [`Self::witnessed_stayer`] say (WP-1114).
    pub(crate) fn stays(&self, ctx: &FoldContext<'_>, k: &Digest) -> bool {
        ctx.stay_set.contains_key(k)
            || !(ctx.entities.contains_key(k) || self.locals.contains_key(k))
    }

    /// The namespace that `k` is declared in, where the fold knows `k`.
    fn declared_in<'a>(&'a self, ctx: &'a FoldContext<'_>, k: &Digest) -> Option<&'a [Vec<u8>]> {
        let wide = ctx.entities.get(k).map(|e| &e.namespace_path);
        wide.or_else(|| self.locals.get(k)).map(Vec::as_slice)
    }

    /// WP-1114: `k` is known to stay, and to be declared in `ns` or below it.
    fn stays_in(&self, ctx: &FoldContext<'_>, ns: &[Vec<u8>], k: &Digest) -> bool {
        self.stays(ctx, k) && self.declared_in(ctx, k).is_some_and(|path| path.starts_with(ns))
    }

    /// WP-1114: Kiln's list for a directive that nominates `ns` does not clear it of a part
    /// that stays. It has a known stayer that is declared in `ns` or below it; or what only
    /// the list shows to be declared under `--from`: a key that the fold does not know, an
    /// unkeyed declaration, a namespace in which nothing moves, or a stayer is read
    /// (`stayer_read`, WP-1120: one that no reader of the directive reads counts for nothing);
    /// or it is not exact.
    fn witnessed_stayer(
        &self,
        ctx: &FoldContext<'_>,
        ns: &[Vec<u8>],
        list: &DirectiveWitnessRecord,
        stayer_read: &mut dyn FnMut(&[Vec<u8>]) -> bool,
    ) -> bool {
        let DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed } = list else {
            return true;
        };
        *unkeyed
            || keys.iter().any(|k| self.declared_in(ctx, k).is_none() || self.stays_in(ctx, ns, k))
            || namespaces.iter().any(|p| self.movers_below(p, 1).is_empty() || stayer_read(p))
    }

    /// Something that moves is declared in `ns` or below it, and no stayer is.
    fn ns_moves(&self, ns: &[Vec<u8>]) -> bool {
        self.ns_stays(ns) == (false, false) && !self.movers_below(ns, 1).is_empty()
    }

    /// The moving units declared in `ns` or below it, least keys first, at most
    /// `cap` of them.
    pub(crate) fn movers_below(&self, ns: &[Vec<u8>], cap: usize) -> Vec<Digest> {
        let mut out: BTreeSet<Digest> = BTreeSet::new();
        let below = self.movers.range(ns.to_vec()..).take_while(|(p, _)| p.starts_with(ns));
        for (_, keys) in below {
            out.extend(keys.iter().copied());
            while out.len() > cap {
                out.pop_last();
            }
        }
        out.into_iter().collect()
    }

    /// Whether a stayer is declared directly in `ns`, and whether one is below it.
    pub(crate) fn ns_stays(&self, ns: &[Vec<u8>]) -> (bool, bool) {
        let below = self.stayers.range(ns.to_vec()..).take_while(|(p, _)| p.starts_with(ns));
        let mut direct = false;
        let mut nested = false;
        for (p, _) in below {
            if p.len() == ns.len() {
                direct = true;
            } else {
                nested = true;
            }
        }
        (direct, nested)
    }

    /// The stayers declared in `ns` or below it.
    fn stayers_below(&self, ns: &[Vec<u8>]) -> impl Iterator<Item = &Digest> {
        let below = self.stayers.range(ns.to_vec()..).take_while(move |(p, _)| p.starts_with(ns));
        below.flat_map(|(_, units)| units)
    }

    /// `keys` with their names, as a decision's subjects.
    pub(crate) fn named(
        ctx: &FoldContext<'_>,
        keys: impl IntoIterator<Item = Digest>,
    ) -> Vec<(Digest, String)> {
        keys.into_iter()
            .map(|k| (k, ctx.entities.get(&k).map_or_else(String::new, |e| e.name.clone())))
            .collect()
    }
}

impl U1Directives {
    /// Creates an empty rule.
    pub fn new() -> Self {
        Self::default()
    }
}

/// `ns_stays(path)` in [`decide`]: (a stayer is declared directly in namespace
/// `path`, a stayer is declared in a namespace nested in it).
pub type NsStays<'a> = dyn Fn(&[Vec<u8>]) -> (bool, bool) + 'a;

/// `stays_in(path, key)` in [`decide`]: `key` is known to stay, and to be declared in
/// namespace `path` or below it (WP-1114).
pub type StaysIn<'a> = dyn Fn(&[Vec<u8>], &Digest) -> bool + 'a;

/// The decision for one directive from its observers' records under `stays`
/// (module docs). `residents`: whether the destination already holds entities. Where the
/// image is judged, the answer is then `Keep` where a record in `seen` shows a part that
/// stays, and `Retarget` otherwise. `ns_stays` and `movers_below`, which are corpus-wide,
/// are not read for it. What is declared in the nominee shows such a part where it `stays`.
/// What is found through the directive can be declared elsewhere, so it shows one only
/// where it `stays_in` the nominee, or where the observer's list has a `witnessed_stayer`
/// (WP-1114), or where the directive is at block scope. `stays_in` is read for nothing else.
/// `movers_below`: some unit declared in the nominated namespace, or in one nested
/// in it, moves (corpus-wide, the converged stay set).
pub fn decide(
    seen: &[SeenDirective<'_>],
    residents: Residents,
    movers_below: bool,
    stays: &dyn Fn(&Digest) -> bool,
    stays_in: &StaysIn<'_>,
    ns_stays: &NsStays<'_>,
) -> DirectiveAfter {
    let Some(first) = seen.first() else { return DirectiveAfter::Keep };
    if residents == Residents::Unjudged || seen.iter().any(|s| s.nominated != first.nominated) {
        return DirectiveAfter::Keep;
    }
    if residents == Residents::Judged {
        // WP-1107: only what the directive's own readers show keeps it. Where a record does
        // not tell, the judge does.
        let shown = seen.iter().any(|s| {
            // WP-1114: a using-declaration of the nominee can name what is declared in the
            // destination or in `std`. That stays, and no part of the nominee does.
            // At block scope any stayer keeps it: with the new name the statement is another
            // one, and the function's body a changed one.
            let found = s.reached.iter().any(stays)
                && (s.block
                    || s.witnessed_stayer
                    || s.reached.iter().any(|k| stays_in(s.nominated, k)));
            s.reached_unkeyed
                || found
                || s.before_unkeyed
                || s.before_sample.iter().any(stays)
                || s.before_nested_unkeyed
                || s.before_nested_sample.iter().any(stays)
                || s.after_unkeyed
                || s.after_sample.iter().any(stays)
        });
        return if shown { DirectiveAfter::Keep } else { DirectiveAfter::Retarget };
    }
    let mut moves = false;
    let mut stay = false;
    let mut before_unkeyed = false;
    let mut view = true;
    let mut sample_stay = false;
    let mut nested_stayer_seen = false;
    let mut prior_stayer_in_all = true;
    let mut missing_nested_view = false;
    let mut nested_view = true;
    let (direct, nested) = ns_stays(first.nominated);
    for s in seen {
        for k in s.reached {
            if stays(k) {
                stay = true;
            } else {
                moves = true;
            }
        }
        stay |= s.reached_unkeyed;
        before_unkeyed |= s.before_unkeyed;
        // The movers' view: some member declared before the directive moves.
        view &= s.before_sample.iter().any(|k| !stays(k));
        let sampled_direct_stayer = s.before_sample.iter().any(stays);
        sample_stay |= sampled_direct_stayer || (s.has_more_before && direct);
        let nested_stayer = s.before_nested_unkeyed || s.before_nested_sample.iter().any(stays);
        let prior_stayer = s.before_unkeyed || sampled_direct_stayer || nested_stayer;
        nested_stayer_seen |= nested_stayer;
        prior_stayer_in_all &= prior_stayer;
        missing_nested_view |=
            !prior_stayer && (s.nested_mover_without_prior_member || s.has_more_before_nested);
        // WP-266: the movers' view through a nested namespace: a mover below the nominee
        // is declared before the directive, so its opening of the nominee precedes it,
        // and no stayer is (none in the sample, and none unsampled: the sample is whole
        // or no stayer is declared below the nominee).
        nested_view &= !prior_stayer
            && (!s.has_more_before_nested || !nested)
            && s.before_nested_sample.iter().any(|k| !stays(k));
    }
    // WP-266: a stayers' part of the nominee is declared after the directive in some
    // observer (a later member in or below it that stays or has no key, or a truncated
    // sample where one could). A directive retargeted there would name only the
    // movers' part while the translation unit declares the stayers' part, which verify
    // reports as a dropped nomination: one that reaches a mover is refused instead,
    // pinning the movers (one that reaches none is left to the publication gate,
    // which reads its post-image witnesses).
    let later_stayer = seen.iter().any(|s| {
        s.after_unkeyed
            || s.after_sample.iter().any(stays)
            || (s.has_more_after && (direct || nested))
    });
    let retarget = if later_stayer && moves {
        DirectiveAfter::RefuseVisibility
    } else {
        DirectiveAfter::Retarget
    };
    let block = seen.iter().any(|s| s.block);
    let stayer_seen = stay || before_unkeyed || sample_stay;
    if moves
        && !block
        && !stayer_seen
        && ((view && nested && !prior_stayer_in_all) || (!view && missing_nested_view))
    {
        // WP-255: the samples do not show the stayers' view before the directive, so it
        // cannot stay; Kiln's witnesses decide whether it can name the movers' part
        // alone. Every lookup through it, in every observer, found a declaration that
        // moves, and the movers' view precedes it: retarget. Otherwise (a stayer or
        // an unkeyed declaration found through it, or a list Kiln cannot give
        // exactly) refuse, pinning the moving declarations found through it.
        let all_move =
            seen.iter().all(|s| matches!(s.witnesses, Witnesses::Exact { all_move: true }));
        return if (view || nested_view) && all_move {
            retarget
        } else {
            DirectiveAfter::RefuseVisibility
        };
    }
    // WP-343: the stayers' part of the nominee is evidenced (the old directive keeps
    // naming it) and so is a movers' part: the image must name both parts, or the
    // post-image names less than the pre-image's directive did (`spec/verify.md`
    // §8, "a nomination the pre-image had and the post-image dropped is a finding
    // whether or not a parsed lookup needs it").
    let stayers_part = stayer_seen || nested_stayer_seen || nested;
    if !view {
        // No observer-wide evidence that the movers' view precedes the directive:
        // at translation-unit scope its guard declares it; elsewhere keep.
        let tu_scope = seen.iter().all(|s| s.tu_scope);
        return if !block && tu_scope && stayers_part && (moves || movers_below) {
            DirectiveAfter::PairGuarded
        } else {
            DirectiveAfter::Keep
        };
    }
    match (moves, stayers_part) {
        // A pair adds a statement to a block, which verify reads as a changed body.
        (_, true) if block => DirectiveAfter::Keep,
        // Some unit reached through it moves, or none does but the movers' view is
        // declared before it (`view`: a moving member precedes it in every
        // observer), so the nominee has a part on each side (WP-343).
        (_, true) => DirectiveAfter::Pair,
        // Movers only, or reaches nothing and the image lacks the stayers' view.
        (_, false) => retarget,
    }
}

/// Whether the destination holds entities before the move, as [`decide`] reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Residents {
    /// It holds none.
    None,
    /// It holds some, and the image is parsed again and judged (`FoldContext::proposes`).
    Judged,
    /// It holds some, and nothing judges the image.
    Unjudged,
}

/// One observer's record of a directive, as [`decide`] reads it.
#[derive(Clone, Copy, Debug)]
#[allow(clippy::struct_excessive_bools, reason = "independent facts of one observer's record")]
pub struct SeenDirective<'a> {
    pub nominated: &'a [Vec<u8>],
    pub reached: &'a [Digest],
    pub before_sample: &'a [Digest],
    pub has_more_before: bool,
    pub reached_unkeyed: bool,
    pub before_unkeyed: bool,
    pub before_nested_sample: &'a [Digest],
    pub has_more_before_nested: bool,
    pub before_nested_unkeyed: bool,
    /// The directive is at block scope.
    pub block: bool,
    /// The directive is at translation-unit scope (its guard can be written there).
    pub tu_scope: bool,
    /// This observer reaches a moving unit below the nominee, with no direct
    /// prior member in its record. This does not prove a prior opening.
    pub nested_mover_without_prior_member: bool,
    /// Kiln's witnesses of the directive in this observer under the converged
    /// stay set (WP-255).
    pub witnesses: Witnesses,
    /// WP-1114: Kiln's list does not clear the nominated namespace of a part that stays.
    pub witnessed_stayer: bool,
    /// WP-266: up to eight members in or below the nominee declared after the
    /// directive in this observer.
    pub after_sample: &'a [Digest],
    pub has_more_after: bool,
    pub after_unkeyed: bool,
}

/// Kiln's witnesses of a directive in one observer, under the converged stay set
/// (WP-255): which side of the edit each declaration found through it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Witnesses {
    /// Kiln's list is exact, and every declaration found through the directive
    /// moves (a key that moves, a namespace whose members all move): `true`
    /// also for an empty list. `false` when one stays or is unkeyed.
    Exact { all_move: bool },
    /// Kiln's list is not exact.
    Unknown,
}

impl FoldRule for U1Directives {
    fn name(&self) -> &'static str {
        "u1-directives"
    }

    fn fact_kinds(&self) -> &[u64] {
        &[FACT_KIND_DIRECTIVES]
    }

    fn reset(&mut self) {
        self.seen.clear();
        self.sides = None;
        self.stayers_read.clear();
    }

    fn begin_blob(&mut self, blob: u32) {
        self.blob = blob;
    }

    fn ingest(
        &mut self,
        file: &[u8],
        kind: u64,
        payload: &[u8],
        multiplicity: u64,
    ) -> Result<(), String> {
        if kind != FACT_KIND_DIRECTIVES {
            return Ok(());
        }
        let fact = DirectivesFact::from_bytes(payload).map_err(|e| e.to_string())?;
        let by_offset = self.seen.entry(file.to_vec()).or_default();
        for e in fact.entries {
            by_offset.entry(e.file_offset).or_default().push(Seen {
                blob: self.blob,
                repeated: multiplicity > 1,
                nominated: e.nominated,
                reached: e.reached,
                before_sample: e.before_sample,
                has_more_before: e.has_more_before,
                reached_unkeyed: e.reached_unkeyed,
                before_unkeyed: e.before_unkeyed,
                before_nested_sample: e.before_nested_sample,
                has_more_before_nested: e.has_more_before_nested,
                before_nested_unkeyed: e.before_nested_unkeyed,
                block: matches!(e.scope, DirectiveScope::Block { .. }),
                tu_scope: matches!(&e.scope, DirectiveScope::Namespace(p) if p.is_empty()),
                witnesses: e.witnesses,
                after_sample: e.after_sample,
                has_more_after: e.has_more_after,
                after_unkeyed: e.after_unkeyed,
            });
        }
        Ok(())
    }

    fn step_stay(&mut self, _ctx: &FoldContext<'_>) -> Result<Vec<(Digest, StayReason)>, String> {
        Ok(Vec::new())
    }

    #[allow(clippy::too_many_lines, reason = "U1 reads the converged fold and emits its decisions")]
    fn finish_file(&mut self, file: &[u8], ctx: &FoldContext<'_>) -> Result<Vec<FactRow>, String> {
        let Some(by_offset) = self.seen.get(file) else { return Ok(Vec::new()) };
        let residents =
            match (ctx.residents.is_empty() && ctx.local_residents.is_empty(), ctx.proposes) {
                (true, _) => Residents::None,
                (false, true) => Residents::Judged,
                (false, false) => Residents::Unjudged,
            };
        let sides = self.sides.get_or_insert_with(|| Sides::new(ctx));
        let stays = |k: &Digest| sides.stays(ctx, k);
        let stays_in = |ns: &[Vec<u8>], k: &Digest| sides.stays_in(ctx, ns, k);
        let movers_below = |ns: &[Vec<u8>], cap: usize| sides.movers_below(ns, cap);
        let ns_stays = |ns: &[Vec<u8>]| sides.ns_stays(ns);
        // WP-255: which side of the edit Kiln's witnesses are on, under the converged
        // stay set: a key that moves; a namespace with a mover and no stayer in it or
        // below it. An unkeyed declaration is never shown to move.
        let witnesses = |w: &DirectiveWitnessRecord| match w {
            DirectiveWitnessRecord::Unknown { .. } => Witnesses::Unknown,
            DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed } => Witnesses::Exact {
                all_move: !unkeyed
                    && keys.iter().all(|k| !stays(k))
                    && namespaces.iter().all(|p| sides.ns_moves(p)),
            },
        };
        let mut entries = Vec::new();
        for (&file_offset, seen) in by_offset {
            // WP-1120: a stayer in a namespace that is found through the directive keeps it
            // where one of its readers, of whichever record, declares that stayer. Where the
            // facts do not say who reads what, every stayer counts.
            let mut own: Option<Option<BTreeSet<u32>>> = None;
            let mut stayer_read = |ns: &[Vec<u8>]| {
                if sides.ns_stays(ns) == (false, false) {
                    return false;
                }
                let reading = self
                    .stayers_read
                    .entry(ns.to_vec())
                    .or_insert_with(|| ctx.readers.declaring(sides.stayers_below(ns)));
                let own =
                    own.get_or_insert_with(|| ctx.readers.of_blobs(seen.iter().map(|s| s.blob)));
                match (own, reading) {
                    (Some(own), Some(reading)) => !own.is_disjoint(reading),
                    _ => true,
                }
            };
            let views: Vec<SeenDirective<'_>> = seen
                .iter()
                .map(|s| {
                    s.view(
                        s.before_sample.is_empty()
                            && !s.before_unkeyed
                            && s.reached.iter().any(|key| {
                                !stays(key)
                                    && ctx
                                        .entities
                                        .get(key)
                                        .map(|e| &e.namespace_path)
                                        .or_else(|| sides.locals.get(key))
                                        .is_some_and(|path| {
                                            path.len() > s.nominated.len()
                                                && path.starts_with(&s.nominated)
                                        })
                            }),
                        witnesses(&s.witnesses),
                        residents == Residents::Judged
                            && sides.witnessed_stayer(
                                ctx,
                                &s.nominated,
                                &s.witnesses,
                                &mut stayer_read,
                            ),
                    )
                })
                .collect();
            let below = views.first().map(|v| movers_below(v.nominated, PAIR_SUBJECTS_CAP));
            let has_movers_below = below.as_ref().is_some_and(|b| !b.is_empty());
            let after = decide(&views, residents, has_movers_below, &stays, &stays_in, &ns_stays);
            // WP-1088: beside residents the answer is `Keep` or `Retarget`, never a pair. With
            // the new name added to the old one, each resident would come into view.
            if after == DirectiveAfter::Keep {
                continue;
            }
            let subjects = if after.needs_subjects() {
                subjects_of(seen, after, below, &stays, ctx)
            } else {
                Vec::new()
            };
            if after.needs_subjects() && subjects.is_empty() {
                // A pair with no mover to serve writes nothing: keep.
                continue;
            }
            let shared_pair =
                after.is_pair() && (seen.len() > 1 || seen.iter().any(|s| s.repeated));
            entries.push(DirectiveDecision { file_offset, after, shared_pair, subjects });
        }
        if entries.is_empty() {
            return Ok(Vec::new());
        }
        let decisions = DirectiveDecisions { entries };
        decisions.validate().map_err(str::to_owned)?;
        Ok(vec![FactRow { kind: BASIS_EXT_DIRECTIVES, payload: decisions.to_bytes() }])
    }
}

impl Seen {
    /// The decision's view of this observer.
    fn view(
        &self,
        nested_mover_without_prior_member: bool,
        witnesses: Witnesses,
        witnessed_stayer: bool,
    ) -> SeenDirective<'_> {
        SeenDirective {
            nominated: &self.nominated,
            reached: &self.reached,
            before_sample: &self.before_sample,
            has_more_before: self.has_more_before,
            reached_unkeyed: self.reached_unkeyed,
            before_unkeyed: self.before_unkeyed,
            before_nested_sample: &self.before_nested_sample,
            has_more_before_nested: self.has_more_before_nested,
            before_nested_unkeyed: self.before_nested_unkeyed,
            block: self.block,
            tu_scope: self.tu_scope,
            nested_mover_without_prior_member,
            witnesses,
            witnessed_stayer,
            after_sample: &self.after_sample,
            has_more_after: self.has_more_after,
            after_unkeyed: self.after_unkeyed,
        }
    }
}

/// The units a pair or a refusal names: the moving units reached through the
/// directive. A pair that reaches none names the movers declared before it in the
/// observers' samples, else `below`, the least movers declared in its nominee
/// (WP-343): the image directive serves the movers' part as a whole. A refusal also
/// names the moving units Kiln's exact witnesses found through it (WP-255): the
/// declarations that disagree with a directive that keeps naming the stayers.
fn subjects_of(
    seen: &[Seen],
    after: DirectiveAfter,
    below: Option<Vec<Digest>>,
    stays: &impl Fn(&Digest) -> bool,
    ctx: &FoldContext<'_>,
) -> Vec<(Digest, String)> {
    let mut reached: BTreeSet<Digest> =
        seen.iter().flat_map(|s| &s.reached).filter(|k| !stays(k)).copied().collect();
    if after == DirectiveAfter::RefuseVisibility {
        for s in seen {
            if let DirectiveWitnessRecord::Exact { keys, .. } = &s.witnesses {
                reached.extend(keys.iter().filter(|k| !stays(k)));
            }
        }
    }
    let movers = if !reached.is_empty() || !after.is_pair() {
        reached
    } else {
        let sampled: BTreeSet<Digest> = seen
            .iter()
            .flat_map(|s| s.before_sample.iter().chain(&s.before_nested_sample))
            .filter(|k| !stays(k))
            .copied()
            .collect();
        if sampled.is_empty() { below.unwrap_or_default().into_iter().collect() } else { sampled }
    };
    Sides::named(ctx, movers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fold::Readers;

    /// [`super::decide`], where `residents` are entities that nothing judges.
    fn decide(
        seen: &[SeenDirective<'_>],
        residents: bool,
        movers_below: bool,
        stays: &dyn Fn(&Digest) -> bool,
        ns_stays: &NsStays<'_>,
    ) -> DirectiveAfter {
        let residents = if residents { Residents::Unjudged } else { Residents::None };
        super::decide(seen, residents, movers_below, stays, &|_, k| stays(k), ns_stays)
    }

    /// WP-1088: beside residents whose image is judged, `Retarget` is the answer only where
    /// no reader of the directive shows a part that stays.
    #[test]
    fn wp1088_a_stayer_of_one_reader_keeps_the_directive_beside_judged_residents() {
        use DirectiveAfter::{Keep, Retarget};
        let (legacy, mover, stayer) = (vec![b"legacy".to_vec()], [k(1)], [k(9)]);
        let stays = |key: &Digest| *key == k(9);
        let both = |seen: &[SeenDirective<'_>], ns: (bool, bool)| {
            [Residents::None, Residents::Judged].map(|residents| {
                super::decide(seen, residents, false, &stays, &|_, k| stays(k), &|_| ns)
            })
        };
        // Each name found through it moves. Another namespace below `legacy` has a stayer,
        // which no reader declares, or which one declares before the directive.
        let mut without = seen(&legacy, &mover, &mover);
        without.witnesses = Witnesses::Exact { all_move: true };
        let mut with = without;
        with.before_nested_sample = &stayer;
        assert_eq!(both(&[without], (false, true)), [Retarget, Retarget]);
        assert_eq!(both(&[with, without], (false, true)), [Retarget, Keep]);
        // Nothing is found through it, and a stayer is declared after it.
        let mut unused = seen(&legacy, &[], &mover);
        assert_eq!(both(&[unused], (false, false)), [Retarget, Retarget]);
        unused.after_sample = &stayer;
        assert_eq!(both(&[unused], (true, false)), [Retarget, Keep]);
    }

    /// The answers to one record in an empty destination and beside judged residents, where
    /// `ns` says whether the corpus has a stayer in the namespace and below it.
    fn none_and_judged(seen: SeenDirective<'_>, ns: (bool, bool)) -> [DirectiveAfter; 2] {
        let stays = |key: &Digest| *key == k(9);
        [Residents::None, Residents::Judged].map(|residents| {
            super::decide(&[seen], residents, false, &stays, &|_, k| stays(k), &|_| ns)
        })
    }

    /// WP-1107 (`spec/landed/migrate/WP-1107.md`): beside judged residents, a stayer that
    /// only the corpus has keeps no directive. Each row is a way in which it decides in an
    /// empty destination.
    #[test]
    fn wp1107_a_stayer_of_the_corpus_keeps_no_directive_beside_judged_residents() {
        use DirectiveAfter::{Keep, Pair, PairGuarded, RefuseVisibility, Retarget};
        let (legacy, mover) = (vec![b"legacy".to_vec()], [k(1)]);
        let plain = seen(&legacy, &mover, &mover);
        let (direct, nested) = ((true, false), (false, true));
        // (1) More names are declared before it than the sample holds.
        let more_before = SeenDirective { has_more_before: true, ..plain };
        assert_eq!(none_and_judged(more_before, direct), [Pair, Retarget]);
        // (2) At block scope, a stayer below the namespace.
        let block = SeenDirective { block: true, ..plain };
        assert_eq!(none_and_judged(block, nested), [Keep, Retarget]);
        // (3) Kiln's list of what is found through it is not exact.
        let inexact = SeenDirective { witnesses: Witnesses::Unknown, ..plain };
        assert_eq!(none_and_judged(inexact, nested), [RefuseVisibility, Retarget]);
        // (4) More names are declared after it than the sample holds.
        let more_after = SeenDirective { has_more_after: true, ..plain };
        for ns in [direct, nested] {
            assert_eq!(none_and_judged(more_after, ns), [RefuseVisibility, Retarget]);
        }
        // (5) No direct member is declared before it.
        let no_view = seen(&legacy, &mover, &[]);
        assert_eq!(none_and_judged(no_view, nested), [Keep, Retarget]);
        let of_the_unit = SeenDirective { tu_scope: true, ..no_view };
        assert_eq!(none_and_judged(of_the_unit, nested), [PairGuarded, Retarget]);
        let below = SeenDirective { nested_mover_without_prior_member: true, ..no_view };
        assert_eq!(none_and_judged(below, nested), [RefuseVisibility, Retarget]);
    }

    /// WP-1107: each of the eight things in a reader's record that show a part that stays
    /// keeps the directive beside judged residents by itself.
    #[test]
    fn wp1107_each_part_that_a_reader_shows_keeps_the_directive_beside_judged_residents() {
        use DirectiveAfter::{Keep, Pair, RefuseVisibility, Retarget};
        let (legacy, mover, both) = (vec![b"legacy".to_vec()], [k(1)], [k(1), k(9)]);
        let plain = seen(&legacy, &mover, &mover);
        assert_eq!(none_and_judged(plain, (false, false)), [Retarget, Retarget]);
        for (shown, row, none) in [
            ("reached", SeenDirective { reached: &both, ..plain }, Pair),
            ("reached_unkeyed", SeenDirective { reached_unkeyed: true, ..plain }, Pair),
            ("before", SeenDirective { before_sample: &both, ..plain }, Pair),
            ("before_unkeyed", SeenDirective { before_unkeyed: true, ..plain }, Pair),
            ("before_nested", SeenDirective { before_nested_sample: &both, ..plain }, Pair),
            ("before_nested_unkeyed", SeenDirective { before_nested_unkeyed: true, ..plain }, Pair),
            ("after", SeenDirective { after_sample: &both, ..plain }, RefuseVisibility),
            ("after_unkeyed", SeenDirective { after_unkeyed: true, ..plain }, RefuseVisibility),
        ] {
            assert_eq!(none_and_judged(row, (false, false)), [none, Keep], "{shown}");
        }
    }

    /// WP-1114: of what is found through the directive, only a stayer that is declared in
    /// the nominee or below it keeps the directive, where the image is judged. `k(8)` is
    /// unknown to the fold, and `k(9)` stays in another namespace of the old root.
    #[test]
    fn wp1114_only_a_stayer_in_the_nominee_keeps_the_directive_by_what_is_found() {
        use DirectiveAfter::{Keep, Pair, Retarget};
        let (legacy, mover) = (vec![b"legacy".to_vec()], [k(1)]);
        let stays = |key: &Digest| *key != k(1);
        let of = |seen: SeenDirective<'_>| {
            [Residents::None, Residents::Judged].map(|residents| {
                let stays_in = |path: &[Vec<u8>], key: &Digest| path == legacy && *key == k(7);
                super::decide(&[seen], residents, false, &stays, &stays_in, &|_| (false, false))
            })
        };
        let plain = seen(&legacy, &mover, &mover);
        for (found, want) in [(k(7), Keep), (k(8), Retarget), (k(9), Retarget)] {
            let reached = [k(1), found];
            let row = SeenDirective { reached: &reached, ..plain };
            assert_eq!(of(row), [Pair, want], "{found:?}");
            // Declared in the nominee, each of them is a part of it that stays.
            for declared in [
                SeenDirective { before_sample: &reached, ..plain },
                SeenDirective { before_nested_sample: &reached, ..plain },
                SeenDirective { after_sample: &reached, ..plain },
            ] {
                assert_eq!(of(declared)[1], Keep, "{found:?}");
            }
            // So does one that only Kiln's list shows to be declared there.
            assert_eq!(of(SeenDirective { witnessed_stayer: true, ..row }), [Pair, Keep]);
        }
        // The list has what a lookup found and did not select, too. That alone keeps nothing.
        let not_selected = SeenDirective { witnessed_stayer: true, ..plain };
        assert_eq!(of(not_selected), [Retarget, Retarget]);
        // At block scope, whatever stays and is found keeps the directive, as before.
        for found in [k(7), k(8), k(9)] {
            let reached = [k(1), found];
            let row = SeenDirective { reached: &reached, block: true, ..plain };
            assert_eq!(of(row)[1], Keep, "{found:?}");
        }
        assert_eq!(of(SeenDirective { block: true, ..plain })[1], Retarget);
    }

    /// WP-1114: which of the keys that a reader finds through the directive, and which lists
    /// of Kiln's, show that a part of the nominated namespace stays. `k(8)` and `k(7)` are
    /// unknown to the fold.
    #[test]
    fn wp1114_which_stayers_are_shown_in_the_nominated_namespace() {
        use crate::fold::EntityInfo;
        use slip_model::keys::KeyKind;
        use slip_model::migrate::{DirectiveWitnessGap, MigrateRule, Policy};

        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let path = |text: &str| -> Vec<Vec<u8>> {
            text.split("::").map(|part| part.as_bytes().to_vec()).collect()
        };
        let entity = |(n, at): (u8, &str)| {
            let info = EntityInfo {
                key: k(n),
                kind: KeyKind::Function,
                name: format!("e{n}"),
                namespace_path: path(at),
                designator: None,
                ever_dependency: false,
                ever_owned: true,
                ever_unit: true,
                units: BTreeSet::new(),
            };
            (k(n), info)
        };
        // Of each namespace, the first moves and the second stays. `legacy::all` moves, and
        // of `legacy::top` only what a namespace below it declares stays.
        let (sub, deep) = ("legacy::sub", "legacy::sub::deep");
        let declared = [(1, "legacy"), (2, "legacy"), (3, sub), (4, sub), (5, deep), (6, deep)];
        let top = [(11, "legacy::top"), (12, "legacy::top::low")];
        let entities: BTreeMap<_, _> =
            declared.into_iter().chain([(10, "legacy::all")]).chain(top).map(entity).collect();
        let pin = || BTreeSet::from([StayReason::S6Pin]);
        let stay_set = BTreeMap::from([2, 4, 6, 12].map(|n| (k(n), pin())));
        let ctx = FoldContext {
            rule: &rule,
            policy: &Policy::default(),
            stay_set: &stay_set,
            entities: &entities,
            local_entities: &BTreeMap::new(),
            residents: &BTreeMap::new(),
            local_residents: &BTreeMap::new(),
            readers: &Readers::default(),
            proposes: true,
        };
        let sides = Sides::new(&ctx);
        let list = |keys: &[u8], namespaces: &[&str], unkeyed| DirectiveWitnessRecord::Exact {
            keys: keys.iter().map(|&n| k(n)).collect(),
            namespaces: namespaces.iter().map(|at| path(at)).collect(),
            unkeyed,
        };
        // A known stayer: in the nominated namespace or below it, never above it.
        for (nominee, shown) in [("legacy", &[2, 4, 6][..]), (sub, &[4, 6]), (deep, &[6])] {
            for n in 1..=8 {
                let want = shown.contains(&n);
                assert_eq!(sides.stays_in(&ctx, &path(nominee), &k(n)), want, "{nominee} {n}");
                // The list says of an unknown one that it is declared under the old root.
                let list = list(&[n], &[], false);
                let listed = sides.witnessed_stayer(&ctx, &path(nominee), &list, &mut |_| true);
                assert_eq!(listed, want || n > 6, "{nominee} {n}");
            }
        }
        // Each stayer is read.
        let read = |ns: &[Vec<u8>]| sides.ns_stays(ns) != (false, false);
        let witnessed = |list| sides.witnessed_stayer(&ctx, &rule.from, &list, &mut { read });
        assert!(!witnessed(DirectiveWitnessRecord::none()));
        assert!(!witnessed(list(&[1, 3, 5], &["legacy::all"], false)));
        // A namespace with a stayer, or with nothing that the fold knows.
        assert!(witnessed(list(&[1], &["legacy::all", sub], false)));
        assert!(witnessed(list(&[1], &["legacy::top"], false)));
        assert!(witnessed(list(&[1], &["legacy::empty"], false)));
        assert!(witnessed(list(&[1], &[], true)));
        let reasons = || vec![DirectiveWitnessGap::UnrecordedCandidates];
        assert!(witnessed(DirectiveWitnessRecord::Unknown { reasons: reasons() }));

        // WP-1120: only the stayer below `legacy::top` is read. The stayers of `legacy::sub`
        // keep nothing by that namespace, and every other item of the list does as before.
        let mut asked = Vec::new();
        let mut witnessed = |list| {
            sides.witnessed_stayer(&ctx, &rule.from, &list, &mut |ns| {
                asked.push(ns.to_vec());
                ns == path("legacy::top")
            })
        };
        assert!(!witnessed(list(&[1], &["legacy::all", sub, deep], false)));
        assert!(witnessed(list(&[1], &["legacy::all", sub, "legacy::top"], false)));
        // In the last one a stayer is declared, and nothing moves.
        for namespace in ["legacy::empty", "legacy::top::low"] {
            assert!(witnessed(list(&[1], &[namespace], false)), "{namespace}");
        }
        for key in [4, 7] {
            assert!(witnessed(list(&[key], &[sub], false)), "{key}");
        }
        assert!(witnessed(list(&[1], &[sub], true)));
        assert!(witnessed(DirectiveWitnessRecord::Unknown { reasons: reasons() }));
        let of = ["legacy::all", sub, deep, "legacy::all", sub, "legacy::top"].map(path);
        assert_eq!(asked, of);
        // Whoever reads them, a namespace with a stayer does not wholly move.
        assert!(sides.ns_moves(&path("legacy::all")));
        assert!(!sides.ns_moves(&path(sub)) && !sides.ns_moves(&path("legacy::top")));
        let below = |at| sides.stayers_below(&path(at)).copied().collect::<Vec<_>>();
        assert_eq!(
            [below("legacy"), below(sub)],
            [vec![k(2), k(4), k(6), k(12)], vec![k(4), k(6)]]
        );
    }

    fn k(n: u8) -> Digest {
        Digest([n; 32])
    }

    /// One observer: reaches `reached`, its before-sample is `before`.
    fn seen<'a>(
        nominated: &'a [Vec<u8>],
        reached: &'a [Digest],
        before: &'a [Digest],
    ) -> SeenDirective<'a> {
        SeenDirective {
            nominated,
            reached,
            before_sample: before,
            has_more_before: false,
            reached_unkeyed: false,
            before_unkeyed: false,
            before_nested_sample: &[],
            has_more_before_nested: false,
            before_nested_unkeyed: false,
            block: false,
            tu_scope: false,
            nested_mover_without_prior_member: false,
            witnesses: Witnesses::Exact { all_move: false },
            witnessed_stayer: false,
            after_sample: &[],
            has_more_after: false,
            after_unkeyed: false,
        }
    }

    #[test]
    fn wp320_nested_prior_view_is_observer_local() {
        use DirectiveAfter::{Keep, Pair, RefuseVisibility};

        let legacy = vec![b"legacy".to_vec()];
        let movers = [k(1)];
        let prior_stayers = [k(9)];
        let stays = |key: &Digest| *key == k(9);
        let nested = |_: &[Vec<u8>]| (false, true);
        let missing = seen(&legacy, &movers, &movers);
        let mut known = missing;
        known.before_nested_sample = &prior_stayers;
        assert_eq!(decide(&[known], false, false, &stays, &nested), Pair);
        assert_eq!(decide(&[known, missing], false, false, &stays, &nested), RefuseVisibility);

        let mut truncated = seen(&legacy, &movers, &[]);
        let first_eight = [k(1), k(2), k(3), k(4), k(5), k(6), k(7), k(8)];
        truncated.before_nested_sample = &first_eight;
        truncated.has_more_before_nested = true;
        assert_eq!(decide(&[truncated], false, false, &stays, &nested), RefuseVisibility);
        truncated.before_nested_unkeyed = true;
        assert_eq!(decide(&[truncated], false, false, &stays, &nested), Keep);
    }

    #[test]
    fn shared_pair_counts_observers_sharing_one_fact_blob() {
        use crate::fold::EntityInfo;
        use slip_model::keys::KeyKind;
        use slip_model::migrate::{DirectiveEntry, MigrateRule, Policy};

        let file = b"/src/a.h";
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mover = EntityInfo {
            key: k(1),
            kind: KeyKind::Function,
            name: "legacy::moves".into(),
            namespace_path: rule.from.clone(),
            designator: None,
            ever_dependency: false,
            ever_owned: true,
            ever_unit: true,
            units: BTreeSet::new(),
        };
        let ctx = FoldContext {
            rule: &rule,
            policy: &Policy::default(),
            stay_set: &BTreeMap::new(),
            entities: &BTreeMap::from([(mover.key, mover)]),
            local_entities: &BTreeMap::new(),
            residents: &BTreeMap::new(),
            local_residents: &BTreeMap::new(),
            readers: &Readers::default(),
            proposes: false,
        };
        let row = DirectivesFact {
            entries: vec![DirectiveEntry {
                file_offset: 10,
                unit_pos: 0,
                scope: DirectiveScope::Namespace(Vec::new()),
                nominated: rule.from.clone(),
                reached: vec![k(1), k(9)],
                before_sample: vec![k(1), k(9)],
                has_more_before: false,
                reached_unkeyed: false,
                before_unkeyed: false,
                before_nested_sample: Vec::new(),
                has_more_before_nested: false,
                before_nested_unkeyed: false,
                witnesses: DirectiveWitnessRecord::none(),
                after_sample: Vec::new(),
                has_more_after: false,
                after_unkeyed: false,
            }],
        }
        .into_row();
        for (readers, shared) in [(1, false), (2, true)] {
            let mut fold = U1Directives::new();
            fold.ingest(file, row.kind, &row.payload, readers).unwrap();
            let decisions = fold.finish_file(file, &ctx).unwrap();
            let parsed = DirectiveDecisions::from_bytes(&decisions[0].payload).unwrap();
            let decision = parsed.at(10).unwrap();
            assert_eq!(decision.after, DirectiveAfter::Pair);
            assert_eq!(decision.shared_pair, shared);
        }
    }

    /// The decision table of the module docs, one row per arm (WP-305 scope 2).
    #[test]
    fn u1_decide_table() {
        use DirectiveAfter::{Keep, Pair, RefuseVisibility, Retarget};
        let legacy = vec![b"legacy".to_vec()];
        let other = vec![b"legacy".to_vec(), b"sub".to_vec()];
        let stays = |x: &Digest| *x == k(9);
        let none_below = |_: &[Vec<u8>]| (false, false);
        let (mv, st) = ([k(1)], [k(9)]);
        let both = [k(1), k(9)];
        let none: [Digest; 0] = [];
        // Every reached unit moves: retarget; one stays: pair. All stay, while a mover
        // is declared before it: still pair, the nominee has a part on each side
        // (WP-343).
        assert_eq!(decide(&[seen(&legacy, &mv, &mv)], false, false, &stays, &none_below), Retarget);
        assert_eq!(decide(&[seen(&legacy, &both, &both)], false, false, &stays, &none_below), Pair);
        assert_eq!(decide(&[seen(&legacy, &st, &both)], false, false, &stays, &none_below), Pair);
        // The union over observers: one sees the mover, one the stayer.
        assert_eq!(
            decide(
                &[seen(&legacy, &mv, &both), seen(&legacy, &st, &both)],
                false,
                false,
                &stays,
                &none_below
            ),
            Pair
        );
        // An unkeyed reach or an unkeyed member before it rules out retarget.
        let mut s = seen(&legacy, &mv, &mv);
        s.reached_unkeyed = true;
        assert_eq!(decide(&[s], false, false, &stays, &none_below), Pair);
        let mut s = seen(&legacy, &mv, &mv);
        s.before_unkeyed = true;
        assert_eq!(decide(&[s], false, false, &stays, &none_below), Pair);
        // No mover declared before it in some observer: the image lacks the view.
        assert_eq!(decide(&[seen(&legacy, &mv, &st)], false, false, &stays, &none_below), Keep);
        assert_eq!(
            decide(
                &[seen(&legacy, &mv, &mv), seen(&legacy, &mv, &none)],
                false,
                false,
                &stays,
                &none_below
            ),
            Keep
        );
        // Residents in the destination, or observers naming different namespaces: keep.
        assert_eq!(decide(&[seen(&legacy, &mv, &mv)], true, false, &stays, &none_below), Keep);
        assert_eq!(
            decide(
                &[seen(&legacy, &mv, &mv), seen(&other, &mv, &mv)],
                false,
                false,
                &stays,
                &none_below
            ),
            Keep
        );
        // A stayer's view before it (in the sample) rules out retarget: pair.
        assert_eq!(decide(&[seen(&legacy, &mv, &both)], false, false, &stays, &none_below), Pair);
        // Past the sample (`has_more_before`): a stayer declared in the namespace
        // rules it out; none does: retarget.
        let mut s = seen(&legacy, &mv, &mv);
        s.has_more_before = true;
        assert_eq!(decide(&[s], false, false, &stays, &|_| (true, false)), Pair);
        assert_eq!(decide(&[s], false, false, &stays, &none_below), Retarget);
        // A corpus-wide nested stayer cannot prove this observer can see the opening.
        let nested = |_: &[Vec<u8>]| (false, true);
        assert_eq!(
            decide(&[seen(&legacy, &mv, &mv)], false, false, &stays, &nested),
            RefuseVisibility
        );
        assert_eq!(decide(&[seen(&legacy, &mv, &both)], false, false, &stays, &nested), Pair);
        // Reach alone cannot prove that the parent opening precedes this directive.
        let mut s = seen(&legacy, &mv, &none);
        s.nested_mover_without_prior_member = true;
        assert_eq!(decide(&[s], false, false, &stays, &none_below), RefuseVisibility);
        // Reaches nothing: retarget when the sample shows movers only, else pair: the
        // stayers' part and the movers' are both declared before it (WP-343).
        assert_eq!(
            decide(&[seen(&legacy, &none, &mv)], false, false, &stays, &none_below),
            Retarget
        );
        assert_eq!(decide(&[seen(&legacy, &none, &both)], false, false, &stays, &none_below), Pair);
        let mut s = seen(&legacy, &none, &mv);
        s.has_more_before = true;
        assert_eq!(decide(&[s], false, false, &stays, &|_| (true, false)), Pair);
        // At block scope a pair would add a statement to the body: keep (migrate_run's
        // five-outcome fixture, `ok_tu.cpp`); a retarget only rewrites it.
        let mut s = seen(&legacy, &both, &both);
        s.block = true;
        assert_eq!(decide(&[s], false, false, &stays, &none_below), Keep);
        let mut s = seen(&legacy, &mv, &mv);
        s.block = true;
        assert_eq!(decide(&[s], false, false, &stays, &none_below), Retarget);
        // No observer: keep.
        assert_eq!(decide(&[], false, false, &stays, &none_below), Keep);
    }

    /// WP-255: a directive the samples would refuse (`refuse_visibility`) is
    /// retargeted only when, in every observer, Kiln's exact witnesses all move and
    /// the movers' view precedes it. A stayer or unkeyed witness, a list Kiln cannot
    /// give exactly, or a missing movers' view keeps the refusal.
    #[test]
    fn wp255_witnesses_decide_a_directive_the_samples_refuse() {
        use DirectiveAfter::{Pair, RefuseVisibility, Retarget};
        let legacy = vec![b"legacy".to_vec()];
        let stays = |key: &Digest| *key == k(9);
        let nested = |_: &[Vec<u8>]| (false, true);
        let none_below = |_: &[Vec<u8>]| (false, false);
        let (mv, both) = ([k(1)], [k(1), k(9)]);
        let none: [Digest; 0] = [];
        let all_move = Witnesses::Exact { all_move: true };
        let one_stays = Witnesses::Exact { all_move: false };
        let with = |w: Witnesses| {
            let mut s = seen(&legacy, &mv, &mv);
            s.witnesses = w;
            s
        };
        // A corpus-wide nested stayer and no prior stayer in this observer (the
        // DeltaAlgorithm shape): the witnesses decide.
        assert_eq!(decide(&[with(all_move)], false, false, &stays, &nested), Retarget);
        assert_eq!(decide(&[with(one_stays)], false, false, &stays, &nested), RefuseVisibility);
        assert_eq!(
            decide(&[with(Witnesses::Unknown)], false, false, &stays, &nested),
            RefuseVisibility
        );
        // Every observer must agree: one inexact list, or one stayer, refuses.
        for other in [one_stays, Witnesses::Unknown] {
            assert_eq!(
                decide(&[with(all_move), with(other)], false, false, &stays, &nested),
                RefuseVisibility
            );
        }
        // Without the movers' view before it (a reached nested mover and no prior
        // member), all-moving witnesses cannot retarget it: refuse.
        let mut s = seen(&legacy, &mv, &none);
        s.nested_mover_without_prior_member = true;
        s.witnesses = all_move;
        assert_eq!(decide(&[s], false, false, &stays, &none_below), RefuseVisibility);
        // WP-266 (`Atomic.cpp`): a mover below the nominee declared before it is the
        // movers' view, with all-moving witnesses: retarget. Inexact or staying
        // witnesses still refuse.
        let below = [k(2)];
        s.before_nested_sample = &below;
        assert_eq!(decide(&[s], false, false, &stays, &none_below), Retarget);
        for other in [one_stays, Witnesses::Unknown] {
            let mut o = s;
            o.witnesses = other;
            assert_eq!(decide(&[o], false, false, &stays, &none_below), RefuseVisibility);
        }
        // Not when a stayer below the nominee is declared before it: the old view is
        // there (a pair), or might be, past a truncated sample.
        let with_stayer = [k(2), k(9)];
        let mut t = s;
        t.before_nested_sample = &with_stayer;
        assert_ne!(decide(&[t], false, false, &stays, &none_below), Retarget);
        let eight = [k(2), k(3), k(4), k(5), k(6), k(7), k(8), k(10)];
        let mut t = s;
        t.before_nested_sample = &eight;
        t.has_more_before_nested = true;
        assert_eq!(decide(&[t], false, false, &stays, &nested), RefuseVisibility);
        // Every observer needs it.
        let mut bare = s;
        bare.before_nested_sample = &none;
        assert_eq!(decide(&[s, bare], false, false, &stays, &none_below), RefuseVisibility);
        // Outside the refusal arm the witnesses change nothing: a reached stayer
        // pairs it, whatever Kiln says.
        let mut s = seen(&legacy, &both, &both);
        s.witnesses = all_move;
        assert_eq!(decide(&[s], false, false, &stays, &nested), Pair);
    }

    /// WP-266: a retarget names only the movers' part, so no observer may declare a
    /// stayers' part of the nominee after the directive: a later member in or below
    /// it that stays, has no key, or may be past a truncated sample where a stayer
    /// is declared. Such a directive that reaches a mover is refused; one that
    /// reaches none is still retargeted.
    #[test]
    fn wp266_a_later_stayers_part_refuses_a_retarget() {
        use DirectiveAfter::{RefuseVisibility, Retarget};
        let legacy = vec![b"legacy".to_vec()];
        let stays = |key: &Digest| *key == k(9);
        let direct = |_: &[Vec<u8>]| (true, false);
        let none_below = |_: &[Vec<u8>]| (false, false);
        let (mv, later) = ([k(1)], [k(2), k(9)]);
        let none: [Digest; 0] = [];
        // Movers only, the movers' view before it: retarget, unless a stayer follows.
        let plain = seen(&legacy, &mv, &mv);
        assert_eq!(decide(&[plain], false, false, &stays, &none_below), Retarget);
        let mut stayer = plain;
        stayer.after_sample = &later;
        assert_eq!(decide(&[stayer], false, false, &stays, &direct), RefuseVisibility);
        // In any observer.
        assert_eq!(decide(&[plain, stayer], false, false, &stays, &direct), RefuseVisibility);
        // A later keyless member.
        let mut keyless = plain;
        keyless.after_unkeyed = true;
        assert_eq!(decide(&[keyless], false, false, &stays, &none_below), RefuseVisibility);
        // A truncated later sample: only where a stayer is declared in or below it.
        let eight = [k(2), k(3), k(4), k(5), k(6), k(7), k(8), k(10)];
        let mut truncated = plain;
        truncated.after_sample = &eight;
        truncated.has_more_after = true;
        assert_eq!(decide(&[truncated], false, false, &stays, &none_below), Retarget);
        assert_eq!(decide(&[truncated], false, false, &stays, &direct), RefuseVisibility);
        // Later movers only: retarget.
        let mut movers = plain;
        movers.after_sample = &eight;
        assert_eq!(decide(&[movers], false, false, &stays, &direct), Retarget);
        // The witnesses' retarget too (WP-255, nested movers' view).
        let mut nested_view = seen(&legacy, &mv, &none);
        nested_view.nested_mover_without_prior_member = true;
        nested_view.witnesses = Witnesses::Exact { all_move: true };
        nested_view.before_nested_sample = &mv;
        assert_eq!(decide(&[nested_view], false, false, &stays, &none_below), Retarget);
        nested_view.after_sample = &later;
        assert_eq!(decide(&[nested_view], false, false, &stays, &none_below), RefuseVisibility);
        // A directive that reaches nothing is left to the publication gate.
        let mut nothing = seen(&legacy, &none, &mv);
        nothing.after_sample = &later;
        assert_eq!(decide(&[nothing], false, false, &stays, &none_below), Retarget);
    }

    /// WP-255: under the converged stay set, a witness is on the movers' side when
    /// its key moves, or its namespace holds a mover and no stayer; an unkeyed
    /// witness never is. A refusal pins the moving witnesses with the reached movers.
    #[test]
    fn wp255_witness_sides_under_the_stay_set() {
        use crate::fold::EntityInfo;
        use DirectiveAfter::{RefuseVisibility, Retarget};
        use slip_model::keys::KeyKind;
        use slip_model::migrate::{DirectiveEntry, DirectiveWitnessGap, MigrateRule, Policy};

        let file = b"/src/a.cpp";
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let sub: Vec<Vec<u8>> = vec![b"legacy".to_vec(), b"sub".to_vec()];
        let deep: Vec<Vec<u8>> = vec![b"legacy".to_vec(), b"deep".to_vec()];
        let entity = |key: Digest, path: &[Vec<u8>]| EntityInfo {
            key,
            kind: KeyKind::Function,
            name: format!("e{}", key.0[0]),
            namespace_path: path.to_vec(),
            designator: None,
            ever_dependency: false,
            ever_owned: true,
            ever_unit: true,
            units: BTreeSet::new(),
        };
        // k(1) moves (in `legacy`), k(2) moves (in `legacy::sub`), k(3) moves and
        // k(9) stays (in `legacy::deep`): a nested stayer, and no prior stayer.
        let entities = BTreeMap::from([
            (k(1), entity(k(1), &rule.from)),
            (k(2), entity(k(2), &sub)),
            (k(3), entity(k(3), &deep)),
            (k(9), entity(k(9), &deep)),
        ]);
        let stay_set = BTreeMap::from([(k(9), BTreeSet::from([StayReason::S6Pin]))]);
        let ctx = FoldContext {
            rule: &rule,
            policy: &Policy::default(),
            stay_set: &stay_set,
            entities: &entities,
            local_entities: &BTreeMap::new(),
            residents: &BTreeMap::new(),
            local_residents: &BTreeMap::new(),
            readers: &Readers::default(),
            proposes: false,
        };
        let decide_with = |witnesses: DirectiveWitnessRecord| {
            let row = DirectivesFact {
                entries: vec![DirectiveEntry {
                    file_offset: 10,
                    unit_pos: 0,
                    scope: DirectiveScope::Namespace(Vec::new()),
                    nominated: rule.from.clone(),
                    reached: vec![k(1)],
                    before_sample: vec![k(1)],
                    has_more_before: false,
                    reached_unkeyed: false,
                    before_unkeyed: false,
                    before_nested_sample: Vec::new(),
                    has_more_before_nested: false,
                    before_nested_unkeyed: false,
                    witnesses,
                    after_sample: Vec::new(),
                    has_more_after: false,
                    after_unkeyed: false,
                }],
            }
            .into_row();
            let mut fold = U1Directives::new();
            fold.ingest(file, row.kind, &row.payload, 1).unwrap();
            let rows = fold.finish_file(file, &ctx).unwrap();
            let parsed = DirectiveDecisions::from_bytes(&rows[0].payload).unwrap();
            let decision = parsed.at(10).unwrap().clone();
            (decision.after, decision.subjects.into_iter().map(|(k, _)| k).collect::<Vec<_>>())
        };
        let exact = |keys: Vec<Digest>, namespaces: Vec<Vec<Vec<u8>>>, unkeyed| {
            DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed }
        };
        // Moving keys, a namespace whose members all move, or no witness: retarget.
        assert_eq!(decide_with(exact(vec![k(1), k(2)], vec![sub.clone()], false)).0, Retarget);
        assert_eq!(decide_with(DirectiveWitnessRecord::none()).0, Retarget);
        // A staying key, a namespace with a stayer, an unkeyed witness: refuse,
        // pinning the moving witnesses and the reached movers.
        assert_eq!(
            decide_with(exact(vec![k(2), k(9)], vec![], false)),
            (RefuseVisibility, vec![k(1), k(2)])
        );
        assert_eq!(decide_with(exact(vec![k(1)], vec![deep.clone()], false)).0, RefuseVisibility);
        assert_eq!(decide_with(exact(vec![k(1)], vec![], true)).0, RefuseVisibility);
        // A namespace with no mover is not shown to move.
        let empty = vec![b"legacy".to_vec(), b"empty".to_vec()];
        assert_eq!(decide_with(exact(vec![k(1)], vec![empty], false)).0, RefuseVisibility);
        // Kiln cannot answer exactly: refuse, pinning the reached movers.
        let unknown = DirectiveWitnessRecord::Unknown {
            reasons: vec![DirectiveWitnessGap::UnrecordedCandidates],
        };
        assert_eq!(decide_with(unknown), (RefuseVisibility, vec![k(1)]));
    }

    /// WP-343: a directive at translation-unit scope whose nominee has a stayers'
    /// part and a movers' part is paired even where no observer shows the movers'
    /// view before it: its guard declares that view. Elsewhere it is kept.
    #[test]
    fn wp343_pair_guarded_without_the_movers_view() {
        use DirectiveAfter::{Keep, PairGuarded};
        let legacy = vec![b"legacy".to_vec()];
        let stays = |x: &Digest| *x == k(9);
        let none_below = |_: &[Vec<u8>]| (false, false);
        let (mv, st) = ([k(1)], [k(9)]);
        let none: [Digest; 0] = [];
        let tu = |reached, before| {
            let mut s = seen(&legacy, reached, before);
            s.tu_scope = true;
            s
        };
        // Reaches a mover; only stayers declared before it (a sample of the first
        // eight members that holds no mover): guarded pair.
        assert_eq!(decide(&[tu(&mv, &st)], false, false, &stays, &none_below), PairGuarded);
        // Reaches only stayers, or nothing: guarded pair iff the nominee has a mover.
        assert_eq!(decide(&[tu(&st, &st)], false, true, &stays, &none_below), PairGuarded);
        assert_eq!(decide(&[tu(&none, &st)], false, true, &stays, &none_below), PairGuarded);
        assert_eq!(decide(&[tu(&st, &st)], false, false, &stays, &none_below), Keep);
        // No stayers' part: nothing to keep naming, and no guard for a retarget.
        assert_eq!(decide(&[tu(&mv, &none)], false, true, &stays, &none_below), Keep);
        // An observer that sees it inside a namespace, or at block scope: keep.
        assert_eq!(
            decide(&[tu(&mv, &st), seen(&legacy, &mv, &st)], false, true, &stays, &none_below),
            Keep
        );
        let mut s = tu(&mv, &st);
        s.block = true;
        assert_eq!(decide(&[s], false, true, &stays, &none_below), Keep);
        // Residents in the destination: keep.
        assert_eq!(decide(&[tu(&mv, &st)], true, true, &stays, &none_below), Keep);
    }

    /// WP-269: one observer of a translation-unit directive under `legacy` that
    /// reaches the mover `k(1)` through Kiln's exact witnesses (all moving), with no
    /// direct member before it and `nested_before` as its nested before-sample.
    fn nested_only<'a>(
        legacy: &'a [Vec<u8>],
        reached: &'a [Digest],
        nested_before: &'a [Digest],
    ) -> SeenDirective<'a> {
        let mut s = seen(legacy, reached, &[]);
        s.before_nested_sample = nested_before;
        s.nested_mover_without_prior_member = true;
        s.tu_scope = true;
        s.witnesses = Witnesses::Exact { all_move: true };
        s
    }

    /// WP-269 (the `ms_demangle` shape), on WP-266's nested movers' view: a moving
    /// member nested below the nominee, declared before the directive in Kiln's
    /// order, shows the new root open there (its opening is written to the new
    /// root), in every observer, and the cut sample hides no stayer.
    #[test]
    fn wp269_nested_movers_view_holds_in_every_observer() {
        use DirectiveAfter::{RefuseVisibility, Retarget};

        let legacy = vec![b"legacy".to_vec()];
        let reached = [k(1)];
        let (nested_mover, nested_stayer) = ([k(2)], [k(9)]);
        let stays = |key: &Digest| *key == k(9);
        let no_stayer = |_: &[Vec<u8>]| (false, false);
        let below = |_: &[Vec<u8>]| (false, true);
        let opened = nested_only(&legacy, &reached, &nested_mover);
        assert_eq!(decide(&[opened], false, true, &stays, &no_stayer), Retarget);

        // (b) The nested mover comes after the directive (reached, but not in the
        // before-sample, which is cut at the directive in Kiln's order): no view.
        let after = nested_only(&legacy, &reached, &[]);
        assert_eq!(decide(&[after], false, true, &stays, &no_stayer), RefuseVisibility, "(b)");

        // (c) Every observer (command) needs the view: an opening that one
        // command's conditional arm drops leaves that observer without it.
        assert_eq!(
            decide(&[opened, after], false, true, &stays, &no_stayer),
            RefuseVisibility,
            "(c)"
        );
        assert_eq!(
            decide(&[after, opened], false, true, &stays, &no_stayer),
            RefuseVisibility,
            "(c)"
        );
        assert_eq!(decide(&[opened, opened], false, true, &stays, &no_stayer), Retarget);

        // (a) Only a nested member that moves is in an opening the plan writes to
        // the new root: an observer whose earlier nested member stays has none.
        let mut old_root = nested_only(&legacy, &reached, &nested_stayer);
        old_root.nested_mover_without_prior_member = false;
        assert_eq!(
            decide(&[opened, old_root], false, true, &stays, &below),
            RefuseVisibility,
            "(a)"
        );

        // A cut nested sample may hide a stayer, so it shows the view only where
        // nothing below the nominee stays; a whole one shows it either way.
        let mut cut = opened;
        cut.has_more_before_nested = true;
        assert_eq!(decide(&[cut], false, true, &stays, &no_stayer), Retarget, "(cut)");
        assert_eq!(decide(&[cut], false, true, &stays, &below), RefuseVisibility, "(cut)");
        assert_eq!(decide(&[opened], false, true, &stays, &below), Retarget, "(cut)");
    }
}
