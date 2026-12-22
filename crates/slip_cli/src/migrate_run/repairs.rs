//! WP-466. Generate proposals only from the precise rejected site and
//! the base survey. The next normal judge compares the whole image.
use std::collections::{BTreeMap, BTreeSet};

use slip_model::Digest;
use slip_model::designator::DesignatorHow;
use slip_model::edits::{Side, TokenRange};
use slip_model::editset::EditSet;
use slip_model::json::Value;
use slip_model::keys::Parent;
use slip_model::migrate::{MigrateRule, RouteKind, UnitRef, namespace_parent};
use slip_model::overlay::Overlay;
use slip_reduce::fold::Physical;
use slip_reduce::ladder::{Insertion, Ladders, Range, Site};

use super::{json_obj, json_u64};

#[derive(Clone, Default)]
pub(super) struct Trials {
    pub exhausted: BTreeSet<Site>,
    pub hard: BTreeSet<Site>,
    attempted: BTreeSet<(Site, &'static str)>,
    // The trigger, not an entity found by guessing from a diagnostic.
    origins: BTreeMap<Site, BTreeSet<Site>>,
    created: BTreeMap<Site, (&'static str, [Digest; 2])>,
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
}

type Slot = (Insertion, TokenRange, Vec<u8>);

#[derive(Clone, Copy)]
pub(super) struct Context<'a> {
    pub table: &'a Physical,
    pub rule: &'a MigrateRule,
}

impl Trials {
    /// Carry the rejected prefix of the repair order across a rollback.
    pub fn advance_past(&mut self, at: &Site, kind: &str) {
        for name in ["wrap", "forwarder", "co_location"] {
            self.attempted.insert((at.clone(), name));
            if name == kind {
                return;
            }
        }
        self.exhausted.insert(at.clone());
    }

    /// Carry origins only. The new map supplies fresh slots and subjects.
    pub fn active_writes(&self) -> impl Iterator<Item = (&Site, &'static str)> {
        self.origins.values().flatten().map(|source| {
            (source, if self.wraps.contains_key(source) { "wrap" } else { "forwarder" })
        })
    }

    #[cfg(test)]
    pub(super) fn test_forwarder(slot: Site, keys: [Digest; 2]) -> Self {
        Self { created: [(slot, ("forwarder", keys))].into(), ..Self::default() }
    }

    pub fn sources(&self) -> impl Iterator<Item = (&Site, &'static str, Digest)> {
        self.created
            .iter()
            .flat_map(|(site, (kind, keys))| keys.iter().map(move |&key| (site, *kind, key)))
    }

    /// Only an applied insertion can authorize created keys. A suppressed
    /// or withdrawn proposal remains in history but has no declared effect.
    pub fn created(&self, set: &EditSet) -> BTreeSet<Digest> {
        if self.created.is_empty() {
            return BTreeSet::new();
        }
        set.insertions
            .edits
            .iter()
            .filter_map(|edit| {
                let site = Site::Insert(Insertion {
                    path: set.files[edit.file as usize].path.clone(),
                    at: edit.at,
                    side: edit.side,
                    rank: edit.rank,
                });
                self.created.get(&site).map(|&(_, keys)| keys)
            })
            .flatten()
            .collect()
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

    // The comparison and the later withdrawal must attribute failed
    // inserted text and protected openings to the same origins.
    pub fn rejected_origins(
        &self,
        ladders: &Ladders,
        failures: &BTreeMap<Site, &'static str>,
    ) -> BTreeSet<Site> {
        let mut rejected: BTreeSet<_> = self
            .origins
            .iter()
            .filter(|(at, source)| {
                ladders.sites[*at].number() != 0
                    && (failures.contains_key(*at)
                        || source.iter().any(|s| failures.contains_key(s)))
            })
            .flat_map(|(_, sources)| sources.iter().cloned())
            .collect();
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
            failures.entry(source.clone()).or_insert("repair");
        }
        self.origins.retain(|at, sources| {
            if rejected.is_disjoint(sources) {
                return true;
            }
            failures.remove(at);
            ladders.undo(at);
            false
        });
        !rejected.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn choose(
        &mut self,
        cx: Context<'_>,
        ladders: &mut Ladders,
        at: &Site,
        subjects: BTreeSet<Digest>,
        movers: &BTreeSet<Digest>,
        pins: &BTreeSet<Digest>,
        round: u64,
        allow_pin: bool,
    ) -> Choice {
        let stays = |key: &Digest| !movers.contains(key) || pins.contains(key);
        let mut kind = "hard_pin";
        let mut keys = subjects;
        let mut added = Vec::new();
        let mut spelling = String::new();
        let mut skipped = Vec::new();
        let mut attempt = |name, missing: &str| {
            let fresh = self.attempted.insert((at.clone(), name));
            skipped.push(json_obj(vec![
                ("kind", Value::Str(name.into())),
                ("reason", Value::Str(if fresh { missing } else { "already_tried" }.into())),
            ]));
            fresh
        };
        // A second diagnostic inside the same cut can name a definition
        // in a macro body too. Judge it with the pending wrap first.
        if let Site::Range(r) = at
            && !keys.is_empty()
            && self.wraps.values().any(|w| {
                w.round == round
                    && keys.is_subset(&w.closed)
                    && keys.iter().all(|k| self.pending.contains_key(k))
                    && w.contains(r)
            })
        {
            keys.clear();
            skipped.push(json_obj(vec![
                ("kind", Value::Str("wrap".into())),
                ("reason", Value::Str("covered_by_same_round_wrap".into())),
            ]));
        } else if let Site::Range(r) = at
            && !ladders.bodies.contains_key(r)
        {
            if attempt("wrap", "no_single_moving_declaration_or_free_cut")
                && let Some((key, mut trial, slots)) = wrap(cx, r, &keys, ladders, round)
                // Separate openings need separate cuts for a key whose
                // pin is still tentative. A settled pin cannot take one.
                && movers.contains(&key)
                && (!pins.contains(&key) || self.pending.contains_key(&key))
                && ladders.insert_repair(&slots, key)
            {
                keys = BTreeSet::from([key]);
                kind = "wrap";
                for (slot, _, _) in slots {
                    let s = Site::Insert(slot);
                    trial.halves.insert(s.clone());
                    self.origins.entry(s).or_default().insert(at.clone());
                }
                self.wraps.insert(at.clone(), trial);
            } else if attempt("forwarder", "no_cross_side_named_route_or_free_anchor")
                && let Some((key, slot, created)) = forwarder(cx, r, &stays, ladders)
                && (self.created.get(&Site::Insert(slot.0.clone()))
                    == Some(&("forwarder", created))
                    || ladders.insert_repair(std::slice::from_ref(&slot), key))
            {
                spelling = String::from_utf8_lossy(&slot.2).into_owned();
                let s = Site::Insert(slot.0);
                self.origins.entry(s.clone()).or_default().insert(at.clone());
                self.created.insert(s, ("forwarder", created));
                added.extend(created.into_iter().map(|k| Value::Str(k.to_string())));
                kind = "forwarder";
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
            for name in ["wrap", "forwarder", "co_location"] {
                attempt(name, "atomic_definition_or_insertion");
            }
            if matches!(at, Site::Range(_)) {
                kind = "macro_body";
            }
        }
        if !allow_pin && matches!(kind, "hard_pin" | "macro_body") && !keys.is_empty() {
            return Choice {
                kind: "provisional",
                keys: BTreeSet::new(),
                direct: keys,
                trial: false,
            };
        }
        let direct = keys;
        let keys: BTreeSet<_> =
            cx.table.close(direct.iter().copied()).intersection(movers).copied().collect();
        if kind == "hard_pin" && keys.iter().any(|k| !pins.contains(k)) {
            self.hard.insert(at.clone());
        }
        if kind == "hard_pin" && keys.is_empty() {
            kind = "no_subject";
            if !self.unbound.insert(at.clone()) {
                return Choice { direct, kind, keys, trial: false };
            }
        }
        let choice = Choice { direct, kind, keys, trial: matches!(kind, "wrap" | "forwarder") };
        self.record(&choice, at, round, skipped, added, spelling);
        choice
    }

    fn record(
        &mut self,
        choice: &Choice,
        at: &Site,
        round: u64,
        skipped: Vec<Value>,
        added: Vec<Value>,
        spelling: String,
    ) {
        let (path, lo, hi, _) = super::sweep::coordinates(at);
        self.records.push(json_obj(vec![
            ("kind", Value::Str(choice.kind.into())),
            ("skipped", Value::Array(skipped)),
            ("verify_round", json_u64(round)),
            ("path", Value::Str(String::from_utf8_lossy(path).into_owned())),
            ("lo", json_u64(lo)),
            ("hi", json_u64(hi)),
            ("keys", Value::Array(choice.keys.iter().map(|k| Value::Str(k.to_string())).collect())),
            ("created", Value::Array(added)),
            ("text", Value::Str(spelling)),
        ]));
    }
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

// Propose one named import after a declaration in its own file. Both
// namespace paths and the spelling come from structured front-end facts.
fn forwarder(
    cx: Context<'_>,
    r: &Range,
    stays: &dyn Fn(&Digest) -> bool,
    ladders: &Ladders,
) -> Option<(Digest, Slot, [Digest; 2])> {
    let mut candidates = BTreeSet::new();
    for row in cx.table.broken(&r.path, r.lo, r.hi, stays) {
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
    for (found, holder) in candidates {
        let Some((from, designator)) = cx.table.names.get(&found) else { continue };
        let Some((into, _)) = cx.table.names.get(&holder) else { continue };
        if designator.how != DesignatorHow::Declared
            || designator.scope.iter().any(|s| s.unnamed)
            || !from.starts_with(&cx.rule.from)
            || !into.starts_with(&cx.rule.from)
            || into.iter().any(Vec::is_empty)
        {
            continue;
        }
        let side = |path: &[Vec<u8>], old| {
            let mut result = if old { cx.rule.from.clone() } else { cx.rule.to.clone() };
            result.extend_from_slice(&path[cx.rule.from.len()..]);
            MigrateRule::format_path(&result)
        };
        let Parent::Unit(source) = namespace_parent(from) else { continue };
        let Parent::Unit(parent) = namespace_parent(into) else { continue };
        let target = if stays(&found) { holder } else { found };
        for (file, rows) in &cx.table.declarations {
            for row in rows {
                let Some((lo, hi)) = row.root_close else { continue };
                if !row.keys.contains(&found) || (*file == r.path && hi > r.lo) {
                    continue;
                }
                let mut text = format!(
                    " namespace {} {{ using ::{}::",
                    side(into, stays(&holder)),
                    side(from, stays(&found))
                )
                .into_bytes();
                text.extend_from_slice(&designator.spelling);
                text.extend_from_slice(b"; } ");
                let mut slot = Insertion { path: file.clone(), at: hi, side: Side::After, rank: 2 };
                while let Some(existing) = ladders.sites.get(&Site::Insert(slot.clone())) {
                    // Several refutations can ask for the same named
                    // import. Share it and keep every initiating site.
                    if let slip_reduce::ladder::Rung::Write { pieces, .. } = existing.chosen()
                        && let [slip_reduce::ladder::Piece::Literal(bytes)] = pieces.as_slice()
                        && *bytes == text
                    {
                        break;
                    }
                    slot.rank = slot.rank.checked_add(1)?;
                }
                let created = slip_digest::forwarder_keys(parent, source, &designator.name, found);
                return Some((target, (slot, TokenRange { lo, hi }, text), created));
            }
        }
    }
    None
}
