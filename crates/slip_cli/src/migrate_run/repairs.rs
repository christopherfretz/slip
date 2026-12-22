//! WP-466. Generate proposals only from the precise rejected site and
//! the base survey. The next normal judge compares the whole image.
use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::designator::{Designator, DesignatorHow};
use slip_model::edits::{Side, TokenRange};
use slip_model::editset::EditSet;
use slip_model::json::Value;
use slip_model::keys::Parent;
use slip_model::migrate::{MigrateRule, RouteKind, UnitRef, namespace_parent};
use slip_model::overlay::Overlay;
use slip_model::transform::{FileClass, Ownership};
use slip_reduce::fold::Physical;
use slip_reduce::ladder::{Insertion, Ladders, Range, Site};

use super::{json_obj, json_u64};

mod imports;
mod isolation;

pub(super) struct Alias {
    pub row: Value,
    pub text: String,
    pub editable: usize,
    pub sites: BTreeSet<Site>,
}

pub(super) const REPAIR_ORDER: [&str; 4] =
    ["wrap", "forwarder", "old_spelling_alias", "co_location"];

#[derive(Clone, Default)]
pub(super) struct Trials {
    /// Predicted sites have no prior refutation of the base spelling.
    widened: BTreeSet<Site>,
    // Charge a rejected introduction to its exact requester without
    // inventing a base failure for the ledger or terminal pin selection.
    rejected_predictions: BTreeSet<Site>,
    pub exhausted: BTreeSet<Site>,
    pub hard: BTreeSet<Site>,
    attempted: BTreeSet<(Site, &'static str)>,
    // The trigger, not an entity found by guessing from a diagnostic.
    origins: BTreeMap<Site, BTreeSet<Site>>,
    // The creator is the first request that installed the insertion. Other
    // readers can share it without inheriting a vote on its withdrawal.
    creators: BTreeMap<Site, Site>,
    created: BTreeMap<Site, Requested>,
    observed: BTreeMap<Site, slip_digest::records::Import>,
    attempts: BTreeMap<Site, Vec<usize>>,
    aliases: BTreeMap<Site, (Digest, String, String)>,
    shared_anchors: BTreeMap<Site, Site>,
    pub anchors: BTreeMap<Site, super::sweep::anchors::Anchor>,
    pub requests: BTreeMap<Site, super::sweep::anchors::Request>,
    pub records: Vec<Value>,
    wraps: BTreeMap<Site, Wrap>,
    // Keep tentative adoptions out of the final pin ledger until they survive.
    pub pending: BTreeMap<Digest, (Value, String)>,
    unbound: BTreeSet<Site>,
}

#[derive(Clone)]
struct Wrap {
    round: u64,
    subject: Digest,
    slots: Vec<Slot>,
    opening: Site,
    close: (u64, u64),
    closed: BTreeSet<Digest>,
    halves: BTreeSet<Site>,
}

impl Wrap {
    fn contains(&self, r: &Range) -> bool {
        self.slots.chunks_exact(2).any(|pair| {
            let (lead, trail) = (&pair[0].0, &pair[1].0);
            lead.path == r.path && lead.at <= r.lo && r.hi <= trail.at
        })
    }
}

pub(super) struct Choice {
    pub direct: BTreeSet<Digest>,
    pub kind: &'static str,
    pub keys: BTreeSet<Digest>,
    pub trial: bool,
    pub introduction: Option<Site>,
}

// A provisional comparison cannot spend a pin. Retain why earlier
// repairs were unavailable even when there is no element to record.
pub(super) enum Selection {
    Ready(Choice),
    Deferred(Vec<Value>),
}

type Slot = (Insertion, TokenRange, Vec<u8>);

#[derive(Clone, Copy)]
pub(super) struct Context<'a> {
    pub table: &'a Physical,
    pub rule: &'a MigrateRule,
}

#[derive(PartialEq, Eq)]
pub(super) struct Advertisement {
    slot: Site,
    request: Requested,
    observed: Option<slip_digest::records::Import>,
    alias: Option<(Digest, String, String)>,
}

impl Trials {
    #[cfg(test)]
    pub(super) fn with_import(set: &EditSet, target: Digest) -> Self {
        let mut trials = Self::default();
        let e = &set.insertions.edits[0];
        let slot = Site::Insert(Insertion {
            path: set.files[e.file as usize].path.clone(),
            at: e.at,
            side: e.side,
            rank: e.rank,
        });
        trials.created.insert(
            slot.clone(),
            Requested {
                literal: b"using ::legacy::f;".to_vec(),
                provisional: [Digest([1; 32]), Digest([2; 32])],
                targets: BTreeSet::from([target]),
            },
        );
        trials.aliases.insert(slot, (target, "using ::legacy::f;".into(), "legacy".into()));
        trials
    }

    pub fn imports(&self, set: &EditSet) -> Vec<Advertisement> {
        self.applied(set)
            .map(|slot| Advertisement {
                request: self.created[&slot].clone(),
                observed: self.observed.get(&slot).cloned(),
                alias: self.aliases.get(&slot).cloned(),
                slot,
            })
            .collect()
    }

    pub fn skip(&mut self, at: &Site, kind: &'static str) {
        self.attempted.insert((at.clone(), kind));
    }

    /// Carry the rejected prefix of the repair order across a rollback.
    pub fn advance_past(&mut self, at: &Site, kind: &str) {
        for name in REPAIR_ORDER {
            self.attempted.insert((at.clone(), name));
            if name == kind {
                return;
            }
        }
        self.exhausted.insert(at.clone());
    }

    /// Carry origins only. The new map supplies fresh slots and subjects.
    pub fn active_writes(&self) -> impl Iterator<Item = (&Site, &'static str)> {
        self.origins.iter().flat_map(move |(slot, sources)| {
            sources.iter().map(move |source| {
                let kind = if self.wraps.contains_key(source) {
                    "wrap"
                } else if self.aliases.contains_key(slot) {
                    "old_spelling_alias"
                } else {
                    "forwarder"
                };
                (source, kind)
            })
        })
    }

    pub fn sources(&self) -> impl Iterator<Item = (&Site, &'static str, Digest)> {
        self.created.keys().flat_map(|site| {
            let kind =
                if self.aliases.contains_key(site) { "old_spelling_alias" } else { "forwarder" };
            self.keys(site).into_iter().map(move |key| (site, kind, key))
        })
    }

    /// Only an applied insertion can authorize created keys. A suppressed
    /// or withdrawn proposal remains in history but has no declared effect.
    pub fn created(&self, set: &EditSet) -> BTreeSet<Digest> {
        let mut keys: BTreeSet<_> = self.applied(set).flat_map(|slot| self.keys(&slot)).collect();
        for (_, anchor) in self.live_anchors(set) {
            keys.extend(&anchor.created);
        }
        keys
    }

    /// An applied old-spelling import can provide the same opening.
    /// Suppress only the empty block and restore it if the import loses
    /// its own comparison. No text or declaration survives on its own.
    pub fn share_anchors(&mut self, ladders: &mut Ladders) {
        for (at, anchor) in &self.anchors {
            let Site::Insert(slot) = at else { continue };
            if let Some(old) = self.shared_anchors.get(at) {
                if ladders.sites.get(old).is_some_and(|l| l.number() != 0) {
                    continue;
                }
                self.shared_anchors.remove(at);
                if let Some(rung) = ladders.sites[at]
                    .rungs()
                    .iter()
                    .find(|(_, r)| *r != slip_reduce::ladder::Rung::Base)
                    .map(|(_, r)| r.clone())
                {
                    ladders.retry(at, &rung);
                }
            }
            if ladders.sites[at].number() == 0 {
                continue;
            }
            if let Some((alias, _)) = self.aliases.iter().find(|(alias, (_, _, path))| {
                matches!(alias,Site::Insert(i) if i.path==slot.path && i.at<=slot.at)
                    && path == &anchor.namespace
                    && ladders.sites[*alias].number() != 0
            }) {
                ladders.undo(at);
                self.shared_anchors.insert(at.clone(), alias.clone());
            }
        }
    }

    pub fn live_anchors<'a>(
        &'a self,
        set: &'a EditSet,
    ) -> impl Iterator<Item = (Site, super::sweep::anchors::Anchor)> + 'a {
        self.anchors.iter().filter_map(|(at, anchor)| {
            let slot = self.shared_anchors.get(at).unwrap_or(at);
            let Site::Insert(i) = slot else { return None };
            if !set.insertions.edits.iter().any(|e| {
                e.at == i.at
                    && e.side == i.side
                    && e.rank == i.rank
                    && set.files[e.file as usize].path == i.path
            }) {
                return None;
            }
            let mut live = anchor.clone();
            if let Some((_, text, _)) = self.aliases.get(slot) {
                live.text.clone_from(text);
            }
            Some((slot.clone(), live))
        })
    }

    fn applied<'a>(&'a self, set: &'a EditSet) -> impl Iterator<Item = Site> + 'a {
        let edits = if self.created.is_empty() { &[][..] } else { &set.insertions.edits };
        edits.iter().filter_map(|edit| {
            let site = Site::Insert(Insertion {
                path: set.files[edit.file as usize].path.clone(),
                at: edit.at,
                side: edit.side,
                rank: edit.rank,
            });
            self.created.contains_key(&site).then_some(site)
        })
    }

    /// Only a chosen, applied import has a published effect. Its repair
    /// attempts remain per origin, including those later withdrawn.
    pub fn live_aliases(
        &self,
        set: &EditSet,
        ownership: &Ownership,
    ) -> BTreeMap<Vec<Digest>, Alias> {
        self.applied(set)
            .filter_map(|slot| {
                let (entity, text, _) = self.aliases.get(&slot)?;
                let keys = self.keys(&slot);
                let sites = self.origins[&slot].clone();
                let editable = sites
                    .iter()
                    .filter(|at| {
                        ownership.class_of(super::sweep::coordinates(at).0).0 == FileClass::Owned
                    })
                    .count();
                let row = json_obj(vec![
                    ("shadows", self.shadows(&slot)),
                    ("entity", Value::Str(entity.to_string())),
                    ("insertion", super::blame::location(&slot)),
                    ("text", Value::Str(text.clone())),
                    (
                        "created",
                        Value::Array(keys.iter().map(|k| Value::Str(k.to_string())).collect()),
                    ),
                    ("sites", Value::Array(sites.iter().map(super::blame::location).collect())),
                    ("editable_requesters", json_u64(editable as u64)),
                ]);
                Some((keys, Alias { row, text: text.clone(), editable, sites }))
            })
            .collect()
    }

    pub fn alias_slots(&self) -> BTreeSet<Site> {
        self.aliases.keys().cloned().collect()
    }

    /// A renamed opening does not move a declaration between a complete
    /// pair of applied cuts. Match every original slot in the winning set,
    /// then require an actual landing in the corresponding overlay file.
    pub fn wrapped_in(&self, set: &EditSet, image: &Overlay) -> BTreeSet<Digest> {
        use slip_model::edits::Piece;
        let mut held = BTreeSet::new();
        for trial in self.wraps.values() {
            if !trial.slots.is_empty() && trial.slots.iter().all(|(slot, token, bytes)| {
                let Some(i) = image.find(&slot.path) else { return false };
                let file = &image.files[i];
                file.pre != file.post
                    && set.insertions.edits.iter().any(|edit| {
                        let source = &set.files[edit.file as usize];
                        source.path == slot.path
                            && file.pre.size == source.size
                            && file.pre.content == source.content
                            && edit.at == slot.at && edit.side == slot.side && edit.rank == slot.rank
                            && edit.token == *token
                            && edit.subjects.contains(&trial.subject)
                            && matches!(edit.pieces.as_slice(), [Piece::Literal(actual)] if actual == bytes)
                    })
                    // Apply may join adjacent cuts into one run.
                    && file.spans.iter().any(|span| {
                        span.pre_lo <= slot.at && slot.at <= span.pre_hi
                            && span.post_hi - span.post_lo >= bytes.len() as u64
                    })
            }) {
                held.extend(&trial.closed);
            }
        }
        held
    }

    pub fn source_in(&self, at: &Site, files: &BTreeMap<&[u8], BTreeSet<Digest>>) -> bool {
        self.origins.get(at).is_some_and(|sources| {
            sources.iter().any(|source| match source {
                Site::Range(r) => files.contains_key(r.path.as_slice()),
                Site::Insert(i) => files.contains_key(i.path.as_slice()),
            })
        })
    }

    pub fn preserves(&self, at: &Site, key: &Digest) -> bool {
        self.wraps
            .values()
            .any(|w| w.closed.contains(key) && (&w.opening == at || w.halves.contains(at)))
    }

    // Restoring the original namespace makes all its close/reopen pairs
    // redundant. Return each still-tentative pin once, so its ledger row
    // can credit the operation that actually restored the opening.
    pub fn settle_openings(&mut self, ladders: &mut Ladders) -> (usize, Vec<(Digest, Site)>) {
        let mut removed = 0;
        let mut settled = Vec::new();
        self.wraps.retain(|_, w| {
            if ladders.sites[&w.opening].number() != 0 {
                return true;
            }
            for key in &w.closed {
                if self.pending.remove(key).is_some() {
                    settled.push((*key, w.opening.clone()));
                }
            }
            removed += w.halves.iter().filter(|at| ladders.sites[*at].number() != 0).count();
            for half in &w.halves {
                ladders.undo(half);
                self.origins.remove(half);
                self.creators.remove(half);
            }
            false
        });
        (removed, settled)
    }

    /// A diagnostic may land between sites. Use the applied namespace
    /// name and the unchanged closing brace to bound the trial in post bytes.
    pub fn attribute_openings(
        &self,
        overlay: &Overlay,
        points: &BTreeMap<usize, BTreeSet<u64>>,
        failures: &mut BTreeMap<Site, &'static str>,
    ) {
        for (source, w) in &self.wraps {
            let Site::Range(r) = &w.opening else { continue };
            let Some(index) = overlay.find(&r.path) else { continue };
            let file = &overlay.files[index];
            let Some((_, end)) = file.kept_post_range(w.close.0, w.close.1) else {
                // A replacement consumed this trial's own closing token.
                // Its opening can no longer be bounded by the survey.
                failures.entry(source.clone()).or_insert("repair");
                continue;
            };
            let Some(offsets) = points.get(&index) else { continue };
            let start = file.spans.partition_point(|span| span.pre_lo < r.lo);
            if file.spans[start..]
                .iter()
                .take_while(|s| s.pre_lo == r.lo)
                .any(|s| s.pre_hi == r.hi && offsets.range(s.post_lo..end).next().is_some())
            {
                failures.entry(source.clone()).or_insert("repair");
            }
        }
    }

    pub fn charge_created(&mut self, ladders: &Ladders, blame: &mut super::blame::Round) {
        self.rejected_predictions.clear();
        for (slot, owner) in &self.creators {
            if ladders.sites[slot].number() == 0 {
                continue;
            }
            let mut requests = BTreeMap::<Site, BTreeSet<Digest>>::new();
            let origins = &self.origins[slot];
            // A rejected lookup names its own request before any general
            // finding against the import. Never charge a sibling request.
            for (&reader, uses) in blame.routes.get(slot).into_iter().flatten() {
                let mut matched = false;
                for at in origins.intersection(uses) {
                    matched = true;
                    requests.entry(at.clone()).or_default().insert(reader);
                }
                if !matched {
                    requests.entry(owner.clone()).or_default().insert(reader);
                }
            }
            if let Some(vote) = blame.sites.get(slot)
                && (vote.vote || (vote.first == Some(true) && blame.written.contains(slot)))
            {
                for site in origins {
                    if let Some(f) = blame.sites.get(site).filter(|s| s.vote) {
                        requests.entry(site.clone()).or_default().extend(&f.helped);
                    }
                }
                if requests.is_empty() {
                    requests.insert(owner.clone(), vote.helped.clone());
                }
            }
            for (at, readers) in requests {
                // A vote against a predicted insertion alone cannot
                // refute the original spelling or authorize a pin there.
                if self.widened.contains(&at) {
                    self.rejected_predictions.insert(at);
                } else {
                    blame.repair_vote(&at, &readers);
                }
            }
        }
    }

    // The comparison and the later withdrawal must attribute failed
    // inserted text and protected openings to the same origins.
    pub fn rejected_origins(
        &self,
        ladders: &Ladders,
        failures: &BTreeMap<Site, &'static str>,
    ) -> BTreeSet<Site> {
        let mut rejected = self.rejected_predictions.clone();
        for (slot, sources) in &self.origins {
            if ladders.sites[slot].number() == 0 {
                continue;
            }
            rejected.extend(sources.iter().filter(|s| failures.contains_key(*s)).cloned());
            if failures.contains_key(slot)
                && rejected.is_disjoint(sources)
                && let Some(at) = self.creators.get(slot)
            {
                rejected.insert(at.clone());
            }
        }
        // The trial protects the entire opening. Even a refuted unchanged
        // site with no subject inside it can disprove that protection.
        for (source, w) in &self.wraps {
            let Site::Range(r) = &w.opening else { continue };
            if failures.keys().any(|at| {
                let (path, pos) = match at {
                    Site::Range(s) => (&s.path, s.lo),
                    Site::Insert(s) => (&s.path, s.at),
                };
                *path == r.path && (r.lo..w.close.1).contains(&pos)
            }) {
                rejected.insert(source.clone());
            }
        }
        rejected
    }

    /// A failed trial has no standing of its own. If the new text
    /// failed, retry the originating site with its next repair.
    pub fn rejected_trials(
        &mut self,
        ladders: &mut Ladders,
        failures: &mut BTreeMap<Site, &'static str>,
        pins: &mut BTreeSet<Digest>,
    ) -> bool {
        let rejected = self.rejected_origins(ladders, failures);
        for source in &rejected {
            if let Some(wrap) = self.wraps.remove(source) {
                for key in wrap.closed {
                    if !self.wraps.values().any(|w| w.closed.contains(&key))
                        && self.pending.remove(&key).is_some()
                    {
                        pins.remove(&key);
                    }
                }
            }
            if self.widened.contains(source) {
                self.skip(source, "old_spelling_alias");
            } else {
                failures.entry(source.clone()).or_insert("repair");
            }
        }
        self.origins.retain(|at, sources| {
            if rejected.is_disjoint(sources) {
                return true;
            }
            failures.remove(at);
            for source in sources.iter() {
                self.widened.remove(source);
            }
            self.creators.remove(at);
            ladders.undo(at);
            false
        });
        self.rejected_predictions.clear();
        !rejected.is_empty()
    }

    fn insert_import(
        created: &BTreeMap<Site, Requested>,
        proposal: &Import,
        ladders: &mut Ladders,
    ) -> bool {
        proposal.install(ladders, |slot| created.get(slot) == Some(&proposal.created))
    }

    /// Only try an import. A failed prediction must leave every other
    /// repair, the base spelling and the pin set exactly as they were.
    pub fn predict_alias(
        &mut self,
        cx: Context<'_>,
        ladders: &mut Ladders,
        at: &Site,
        movers: &BTreeSet<Digest>,
        pins: &BTreeSet<Digest>,
        round: u64,
    ) -> Result<Choice, &'static str> {
        let Site::Range(r) = at else { return Err("not_base") };
        let Some(l) = ladders.sites.get(at) else { return Err("not_base") };
        if l.number() != 0
            || l.unit.is_some()
            || ladders.bodies.contains_key(r)
            || ladders.dropped.contains_key(at)
            || self.widened.contains(at)
            || self.exhausted.contains(at)
            || self.attempted.contains(&(at.clone(), "old_spelling_alias"))
        {
            return Err("unavailable");
        }
        let stays = |key: &Digest| !movers.contains(key) || pins.contains(key);
        let target = alias_target(cx, r, true, &l.subjects, &stays).map_err(|_| "no_route")?;
        let proposal = forwarder(cx, r, &stays, ladders, Some((target, &AliasCuts::default())))
            .filter(|p| Self::insert_import(&self.created, p, ladders))
            .ok_or("no_free_anchor")?;
        self.widened.insert(at.clone());
        Ok(self.finish_choice(
            at,
            round,
            "old_spelling_alias",
            BTreeSet::new(),
            (cx.table, movers, pins),
            Vec::new(),
            Some(proposal),
        ))
    }

    fn register_wrap(&mut self, at: &Site, mut trial: Wrap, slots: Vec<Slot>) {
        for (slot, _, _) in slots {
            let s = Site::Insert(slot);
            trial.halves.insert(s.clone());
            self.creators.insert(s.clone(), at.clone());
            self.origins.entry(s).or_default().insert(at.clone());
        }
        self.wraps.insert(at.clone(), trial);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn choose(
        &mut self,
        cx: Context<'_>,
        ladders: &mut Ladders,
        at: &Site,
        cuts: &AliasCuts,
        direct_base: bool,
        subjects: BTreeSet<Digest>,
        movers: &BTreeSet<Digest>,
        pins: &BTreeSet<Digest>,
        round: u64,
        allow_pin: bool,
        replay_only: Option<&str>,
    ) -> Selection {
        if let Some(req) = self.requests.get(at) {
            if !allow_pin {
                return Selection::Deferred(req.skipped.clone());
            }
            return Selection::Ready(self.finish_choice(
                at,
                round,
                "hard_pin",
                subjects,
                (cx.table, movers, pins),
                req.skipped.clone(),
                None,
            ));
        }
        let stays = |key: &Digest| !movers.contains(key) || pins.contains(key);
        let mut kind = "hard_pin";
        let mut keys = subjects;
        let mut import = None;
        let mut skipped = Vec::new();
        let mut attempt = |name, missing: &str| {
            // A regenerated write may no longer be available. In an
            // isolated pin trial leave its alternatives untried.
            if replay_only.is_some_and(|kind| kind != name) {
                return false;
            }
            // Exhaustion governs the next *fresh* choice. A comparison
            // isolating another pin must keep the already judged write.
            let fresh = self.attempted.insert((at.clone(), name)) || replay_only == Some(name);
            let reason = if fresh { missing } else { "already_tried" };
            skipped.push(skipped_repair(name, reason));
            fresh
        };
        if let Site::Range(r) = at
            && !ladders.bodies.contains_key(r)
        {
            let alias = alias_target(cx, r, direct_base, &keys, &stays);
            // Several diagnostics in one comparison can name the same
            // declaration and its definitions. A cut already enclosing this
            // site leaves no additional subject to repair until rejudged.
            if !keys.is_empty()
                && self.wraps.values().any(|w| {
                    w.round == round
                        && keys.is_subset(&w.closed)
                        && keys.iter().all(|k| self.pending.contains_key(k))
                        && w.contains(r)
                })
            {
                keys.clear();
                for name in REPAIR_ORDER {
                    attempt(name, "covered_by_same_round_wrap");
                }
            } else if attempt("wrap", "no_single_moving_declaration_or_free_cut")
                && let Some((key, trial, slots)) = wrap(cx, r, &keys, ladders, round)
                // Separate openings need separate cuts for a key whose
                // pin is still tentative. A settled pin cannot take one.
                && movers.contains(&key)
                && (!pins.contains(&key) || self.pending.contains_key(&key))
                && ladders.insert_repair(&slots, key)
            {
                keys = BTreeSet::from([key]);
                kind = "wrap";
                self.register_wrap(at, trial, slots);
            } else if attempt("forwarder", "no_cross_side_named_route_or_free_anchor")
                && let Some(proposal) = forwarder(cx, r, &stays, ladders, None)
                && Self::insert_import(&self.created, &proposal, ladders)
            {
                kind = "forwarder";
                import = Some(proposal);
                keys.clear();
            } else if attempt("old_spelling_alias", alias.err().unwrap_or("no_free_anchor"))
                && let Ok(target) = alias
                && let Some(proposal) = forwarder(cx, r, &stays, ladders, Some((target, cuts)))
                && proposal.install(ladders, |slot| {
                    self.origins.contains_key(slot)
                        && self.aliases.contains_key(slot)
                        && self.created.get(slot).is_some_and(|current| {
                            current.provisional[0] == proposal.created.provisional[0]
                                && current.literal == proposal.slot.2
                        })
                })
            {
                kind = "old_spelling_alias";
                import = Some(proposal);
                keys.clear();
            } else if allow_pin
                && attempt("co_location", "no_split_lookup_or_name_family")
                && let Some(tie) = cx.table.smallest_tie(&r.path, r.lo, r.hi, &keys, &stays)
            {
                keys = tie.into_iter().collect();
                kind = "co_location";
            }
            if kind != "hard_pin" {
                skipped.pop();
            }
        } else {
            for name in REPAIR_ORDER {
                attempt(name, "atomic_definition_or_insertion");
            }
            if matches!(at, Site::Range(_)) {
                kind = "macro_body";
            }
        }
        if !allow_pin && matches!(kind, "hard_pin" | "macro_body") && !keys.is_empty() {
            return Selection::Deferred(skipped);
        }
        let choice =
            self.finish_choice(at, round, kind, keys, (cx.table, movers, pins), skipped, import);
        Selection::Ready(choice)
    }

    #[allow(clippy::too_many_arguments)]
    fn finish_choice(
        &mut self,
        at: &Site,
        round: u64,
        mut kind: &'static str,
        direct: BTreeSet<Digest>,
        (table, movers, pins): (&Physical, &BTreeSet<Digest>, &BTreeSet<Digest>),
        skipped: Vec<Value>,
        import: Option<Import>,
    ) -> Choice {
        let keys: BTreeSet<_> =
            table.close(direct.iter().copied()).intersection(movers).copied().collect();
        if kind == "hard_pin" && keys.iter().any(|k| !pins.contains(k)) {
            self.hard.insert(at.clone());
        }
        if kind == "hard_pin" && keys.is_empty() {
            kind = "no_subject";
            if !self.unbound.insert(at.clone()) {
                return Choice { direct, kind, keys, trial: false, introduction: None };
            }
        }
        let choice = Choice {
            direct,
            kind,
            keys,
            introduction: import.as_ref().map(|i| Site::Insert(i.slot.0.clone())),
            trial: matches!(kind, "wrap" | "forwarder" | "old_spelling_alias"),
        };
        self.record_choice(at, round, &choice, skipped, import);
        choice
    }

    fn record_choice(
        &mut self,
        at: &Site,
        round: u64,
        choice: &Choice,
        skipped: Vec<Value>,
        import: Option<Import>,
    ) {
        let (path, lo, hi, _) = super::sweep::coordinates(at);
        let mut record = vec![
            ("kind", Value::Str(choice.kind.into())),
            ("skipped", Value::Array(skipped)),
            ("verify_round", json_u64(round)),
            ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
            ("lo", json_u64(lo)),
            ("hi", json_u64(hi)),
            ("keys", Value::Array(choice.keys.iter().map(|k| Value::Str(k.to_string())).collect())),
        ];
        let mut added = Vec::new();
        let mut spelling = String::new();
        if let Some(Import { slot, created, alias, .. }) = import {
            spelling = String::from_utf8_lossy(&slot.2).into_owned();
            let site = Site::Insert(slot.0);
            self.creators.entry(site.clone()).or_insert_with(|| at.clone());
            self.origins.entry(site.clone()).or_default().insert(at.clone());
            if let Some((entity, path)) = alias {
                self.aliases
                    .entry(site.clone())
                    .or_insert_with(|| (entity, spelling.clone(), path));
                record.push(("entity", Value::Str(entity.to_string())));
                record.push(("insertion", super::blame::location(&site)));
            }
            self.attempts.entry(site.clone()).or_default().push(self.records.len());
            added.extend(created.provisional.into_iter().map(|k| Value::Str(k.to_string())));
            self.created
                .entry(site)
                .and_modify(|current| current.targets.extend(&created.targets))
                .or_insert(created);
        }
        record.push(("created", Value::Array(added)));
        record.push(("text", Value::Str(spelling)));
        self.records.push(json_obj(record));
    }
}

fn skipped_repair(name: &str, reason: &str) -> Value {
    let mut fields = vec![("kind", Value::Str(name.into()))];
    let language = matches!(
        reason,
        "declarator_id" | "specialization_target" | "friend_declaration" | "elaborated_type"
    );
    let reason = if language {
        fields.push(("cause", Value::Str(reason.into())));
        "no_uneditable_old_name"
    } else {
        reason
    };
    fields.push(("reason", Value::Str(reason.into())));
    json_obj(fields)
}

fn wrap(
    cx: Context<'_>,
    r: &Range,
    subjects: &BTreeSet<Digest>,
    ladders: &Ladders,
    round: u64,
) -> Option<(Digest, Wrap, Vec<Slot>)> {
    if cx.rule.from.len() != 1 || cx.rule.to.len() != 1 {
        return None;
    }
    let row = cx.table.declarations.get(&r.path)?.iter().find(|row| {
        row.lo <= r.lo && r.hi <= row.hi && row.keys.len() == 1 && !row.keys.is_disjoint(subjects)
    })?;
    let key = *row.keys.first()?;
    let closed = cx.table.close([key]);
    let runs = cx.table.wrap_runs(&r.path, row, &closed)?;
    let (lo, hi) = row.root_name?;
    let opening = Site::Range(Range { path: r.path.clone(), lo, hi });
    if ladders.sites.get(&opening)?.number() == 0 {
        return None;
    }
    let slot = |at, side, token, path: &[Vec<u8>]| {
        (
            Insertion { path: r.path.clone(), at, side, rank: 1 },
            token,
            format!("}} namespace {} {{ ", MigrateRule::format_path(path)).into_bytes(),
        )
    };
    let mut slots = Vec::with_capacity(2 * runs.len());
    for [lead, trail] in runs {
        slots.push(slot(lead.lo, Side::Before, lead, &cx.rule.from));
        slots.push(slot(trail.hi, Side::After, trail, &cx.rule.to));
    }
    Some((
        key,
        Wrap {
            round,
            subject: key,
            slots: slots.clone(),
            opening,
            close: row.root_close?,
            closed,
            halves: BTreeSet::new(),
        },
        slots,
    ))
}

#[derive(Clone, PartialEq, Eq)]
struct Requested {
    literal: Vec<u8>,
    provisional: [Digest; 2],
    targets: BTreeSet<Digest>,
}

pub(super) struct Import {
    key: Digest,
    subjects: BTreeSet<Digest>,
    slot: Slot,
    created: Requested,
    alias: Option<(Digest, String)>,
}

impl Import {
    fn install(&self, ladders: &mut Ladders, shared: impl FnOnce(&Site) -> bool) -> bool {
        let slot = Site::Insert(self.slot.0.clone());
        if !shared(&slot) && !ladders.insert_repair(std::slice::from_ref(&self.slot), self.key) {
            return false;
        }
        ladders.sites.get_mut(&slot).unwrap().subjects.extend(&self.subjects);
        true
    }
}

/// One trial cut per using-declaration. Physical order breaks ties between
/// live candidate cuts. Only the post-image read can establish coverage.
#[derive(Default)]
pub(super) struct AliasCuts(BTreeMap<Digest, Import>);

impl AliasCuts {
    pub fn offer(
        &mut self,
        cx: Context<'_>,
        ladders: &Ladders,
        at: &Site,
        subjects: &BTreeSet<Digest>,
        stays: &dyn Fn(&Digest) -> bool,
    ) {
        let Site::Range(r) = at else { return };
        if ladders.bodies.contains_key(r) {
            return;
        }
        let Ok(target) = alias_target(cx, r, true, subjects, stays) else { return };
        let Some(candidate) = forwarder(cx, r, stays, ladders, Some((target, &Self::default())))
        else {
            return;
        };
        let key = candidate.created.provisional[0];
        if self.0.get(&key).is_none_or(|prev| prev.slot.0 < candidate.slot.0) {
            self.0.insert(key, candidate);
        }
    }
}

type Members = BTreeSet<(Digest, Digest)>;

fn member_name(
    table: &Physical,
    entity: Digest,
    unit: Digest,
) -> Option<(&[Vec<u8>], &Designator)> {
    let (path, owner) = table.names.get(&unit)?;
    let name = if entity == unit { owner } else { table.enumerators.get(&entity)? };
    Some((path, name))
}

/// A using-declaration imports one name. Every member observed at the
/// refuted extent must be a moving subject of that same qualified name.
fn alias_target<'a>(
    cx: Context<'a>,
    r: &Range,
    direct: bool,
    subjects: &BTreeSet<Digest>,
    stays: &dyn Fn(&Digest) -> bool,
) -> Result<&'a Members, &'a str> {
    if cx.table.aliases_disabled {
        return Err("disabled");
    }
    if !direct {
        return Err("not_direct_base");
    }
    let extent = (r.lo, r.hi);
    if let Some(reason) = cx
        .table
        .alias_skips
        .get(&r.path)
        .and_then(|rows| rows.get(&extent))
        .and_then(BTreeSet::first)
    {
        return Err(reason);
    }
    let Some(rows) = cx.table.old_names.get(&r.path).and_then(|rows| rows.get(&extent)) else {
        return Err("no_old_name_evidence");
    };
    let &(entity, unit) = rows.first().ok_or("no_old_name_evidence")?;
    let (path, name) = member_name(cx.table, entity, unit).ok_or("not_nameable")?;
    for &(found, owner) in rows {
        let (ns, d) = member_name(cx.table, found, owner).ok_or("not_nameable")?;
        if d.how != DesignatorHow::Declared
            || d.spelling.is_empty()
            || d.scope.iter().any(|s| s.unnamed)
            || ns.iter().any(Vec::is_empty)
        {
            return Err("not_nameable");
        }
        if ns != path || d.scope != name.scope || d.name != name.name {
            return Err("multiple_targets");
        }
    }
    if rows.iter().any(|(_, key)| stays(key) || !subjects.contains(key)) {
        return Err("not_moving_subject");
    }
    if cx.table.names.iter().any(|(key, (ns, d))| {
        ns == path && d.scope == name.scope && d.name == name.name && stays(key)
    }) {
        return Err("same_name_stays");
    }
    Ok(rows)
}

fn forwarder_routes(
    table: &Physical,
    r: &Range,
    stays: &dyn Fn(&Digest) -> bool,
) -> BTreeSet<(Digest, Digest)> {
    let mut candidates = BTreeSet::new();
    for row in table.broken(&r.path, r.lo, r.hi, stays) {
        for route in &row.routes {
            let UnitRef::Keyed(found) = route.found else { continue };
            let holders = match &route.kind {
                RouteKind::AdlNs { bringers } => bringers.as_slice(),
                RouteKind::OrdNs | RouteKind::OrdUdir { .. } => row.holder.as_slice(),
            };
            for holder in holders {
                if let UnitRef::Keyed(h) = holder
                    && stays(h) != stays(&found)
                {
                    candidates.insert((found, *h));
                }
            }
        }
    }
    candidates
}

// Propose one named import after a declaration in its own file. Both
// namespace paths and the spelling come from structured front-end facts.
fn forwarder(
    cx: Context<'_>,
    r: &Range,
    stays: &dyn Fn(&Digest) -> bool,
    ladders: &Ladders,
    alias: Option<(&Members, &AliasCuts)>,
) -> Option<Import> {
    let candidates = forwarder_routes(cx.table, r, stays);
    let routes = candidates.into_iter().map(|(found, holder)| (found, found, Some(holder)));
    let aliases = alias.into_iter().flat_map(|(rows, _)| rows.iter().map(|&(e, u)| (e, u, None)));
    let mut proposal: Option<Import> = None;
    for (found, unit, holder) in routes.filter(|_| alias.is_none()).chain(aliases) {
        let (from, designator) = member_name(cx.table, found, unit)?;
        let (into, destination_old, source_old) = if let Some(key) = holder {
            let (path, _) = cx.table.names.get(&key)?;
            (path.as_slice(), stays(&key), stays(&found))
        } else {
            (from, true, false)
        };
        if designator.how != DesignatorHow::Declared
            || designator.spelling.is_empty()
            || designator.scope.iter().any(|s| s.unnamed)
            || !from.starts_with(&cx.rule.from)
            || !into.starts_with(&cx.rule.from)
            || into.iter().any(Vec::is_empty)
        {
            return None;
        }
        let side = |path: &[Vec<u8>], old| {
            let mut result = if old { cx.rule.from.clone() } else { cx.rule.to.clone() };
            result.extend_from_slice(&path[cx.rule.from.len()..]);
            MigrateRule::format_path(&result)
        };
        let Parent::Unit(source) = namespace_parent(from) else { return None };
        let Parent::Unit(parent) = namespace_parent(into) else { return None };
        let target = holder.filter(|_| source_old).unwrap_or(unit);
        let anchor =
            if holder.is_none() {
                alias_anchor(cx.table, ladders, unit, r)
            } else {
                cx.table.declarations.iter().find_map(|(file, rows)| {
                    rows.iter().find_map(|row| {
                        let pair = row.root_close?;
                        (row.keys.contains(&found) && (*file != r.path || pair.1 <= r.lo))
                            .then_some((file, pair, Side::After))
                    })
                })
            };
        let (file, (lo, hi), side_of_cut) = anchor?;
        let mut text = format!(
            " namespace {} {{ using ::{}::",
            side(into, destination_old),
            side(from, source_old)
        )
        .into_bytes();
        text.extend_from_slice(&designator.spelling);
        text.extend_from_slice(b"; } ");
        let created = slip_digest::forwarder_keys(parent, source, &designator.name, found);
        if side_of_cut == Side::Before {
            // The included directive must still start a preprocessing line.
            text.push(b'\n');
        }
        let (file, (lo, hi), side_of_cut) = if let Some((_, cuts)) = alias
            && let Some(candidate) = cuts.0.get(&created[0])
            && candidate.key != unit
        {
            if stays(&candidate.key) || candidate.slot.2 != text {
                return None;
            }
            alias_anchor(cx.table, ladders, candidate.key, r)?
        } else {
            (file, (lo, hi), side_of_cut)
        };
        let offset = if side_of_cut == Side::Before { lo } else { hi };
        let slot = import_slot(file, offset, side_of_cut, &text, ladders)?;
        let mut member = Import {
            key: target,
            subjects: BTreeSet::from([target]),
            created: Requested {
                literal: text.clone(),
                provisional: created,
                targets: BTreeSet::from([found]),
            },
            slot: (slot, TokenRange { lo, hi }, text),
            alias: holder.is_none().then(|| (found, MigrateRule::format_path(into))),
        };
        if let Some(mut prior) = proposal {
            // The declaration key identifies both namespaces and the structured
            // name. Opposite migration directions cannot share an insertion.
            if prior.created.provisional[0] != member.created.provisional[0]
                || prior.slot.2 != member.slot.2
            {
                return None;
            }
            if prior.slot.0 < member.slot.0 {
                std::mem::swap(&mut prior, &mut member);
            }
            prior.created.targets.extend(member.created.targets);
            prior.subjects.extend(member.subjects);
            proposal = Some(prior);
        } else {
            proposal = Some(member);
        }
    }
    proposal
}

fn import_slot(
    file: &[u8],
    at: u64,
    side: Side,
    text: &[u8],
    ladders: &Ladders,
) -> Option<Insertion> {
    let mut slot = Insertion { path: file.to_vec(), at, side, rank: 2 };
    while let Some(existing) = ladders.sites.get(&Site::Insert(slot.clone())) {
        // Several refutations can ask for the same named
        // import. Share it and keep every initiating site.
        if let slip_reduce::ladder::Rung::Write { pieces, .. } = existing.chosen()
            && let [slip_reduce::ladder::Piece::Literal(bytes)] = pieces.as_slice()
            && bytes == text
        {
            break;
        }
        slot.rank = slot.rank.checked_add(1)?;
    }
    Some(slot)
}

type Cut<'a> = (&'a Vec<u8>, (u64, u64), Side);

/// Use the declared unit's live moving opening. The requesting reader
/// must see the target at the proposed cut, not merely by end of file.
fn alias_anchor<'a>(
    table: &'a Physical,
    ladders: &Ladders,
    unit: Digest,
    r: &Range,
) -> Option<Cut<'a>> {
    let visible =
        if table.require_visible_alias { Some(table.alias_visibility.get(r)?) } else { None };
    let anchor = table.roots.iter().find_map(|(file, roots)| {
        let closes = table.root_closes.get(file)?;
        roots.iter().find_map(|root| {
            if !root.units.contains(&unit) {
                return None;
            }
            let pair = *closes.get(&root.open)?;
            if let Some(cuts) = visible
                && cuts.local.is_none()
                && !cuts.closes.iter().any(|t| t.path == *file && (t.lo, t.hi) == pair)
            {
                return None;
            }
            root.sites
                .iter()
                .any(|&(lo, hi)| {
                    ladders
                        .sites
                        .get(&super::sweep::site(file, lo, hi))
                        .is_some_and(|s| s.number() != 0)
                })
                .then_some((file, pair))
        })
    });
    let (file, pair) = anchor?;
    if let Some(local) = visible.and_then(|v| v.local.as_ref()) {
        return Some((&local.path, (local.lo, local.hi), Side::Before));
    }
    (*file != r.path || pair.1 <= r.lo).then_some((file, pair, Side::After))
}

#[cfg(test)]
mod placement_tests {
    use super::*;
    use slip_reduce::fold::{AliasVisibility, DeclarationRoot};
    use slip_reduce::ladder::{Base, Piece, Proposal, Proposals, Rung};

    #[test]
    fn wp556_hidden_or_late_close_cannot_supply_an_alias_even_on_a_live_root() {
        let unit = Digest([1; 32]);
        let at = Range { path: b"table.inc".to_vec(), lo: 22, hi: 30 };
        let root = |f| super::super::sweep::site(f, 10, 16);
        let mut offers = Proposals::default();
        let mut table = Physical::default();
        table.require_visible_alias = true;
        for file in [b"a.h", b"z.h"] {
            offers.add(Proposal {
                site: root(file),
                rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
                subjects: vec![unit],
                unit: vec![],
            });
            table.roots.insert(
                file.to_vec(),
                vec![DeclarationRoot {
                    open: 17,
                    end: 79,
                    sites: [(10, 16)].into(),
                    units: [unit].into(),
                }],
            );
            table.root_closes.insert(file.to_vec(), [(17, (78, 79))].into());
        }
        let mut ladders = offers.reduce(|_, _| Base { rank: 1, start: false });
        assert!(alias_anchor(&table, &ladders, unit, &at).is_none());
        // The first declaration sorts first but its close follows the use.
        // Merely observing that path, or another brace in it, is insufficient.
        let mut seen = AliasVisibility::default();
        seen.closes.insert(Range { path: b"a.h".to_vec(), lo: 38, hi: 39 });
        table.alias_visibility.insert(at.clone(), seen.clone());
        assert!(alias_anchor(&table, &ladders, unit, &at).is_none());
        seen.closes.insert(Range { path: b"z.h".to_vec(), lo: 78, hi: 79 });
        table.alias_visibility.insert(at.clone(), seen.clone());
        assert_eq!(
            alias_anchor(&table, &ladders, unit, &at),
            Some((&b"z.h".to_vec(), (78, 79), Side::After))
        );
        seen.local = Some(Range { path: b"main.cpp".to_vec(), lo: 90, hi: 91 });
        table.alias_visibility.insert(at.clone(), seen);
        assert_eq!(
            alias_anchor(&table, &ladders, unit, &at),
            Some((&b"main.cpp".to_vec(), (90, 91), Side::Before))
        );
        ladders.undo(&root(b"a.h"));
        ladders.undo(&root(b"z.h"));
        assert!(alias_anchor(&table, &ladders, unit, &at).is_none());
    }
}
