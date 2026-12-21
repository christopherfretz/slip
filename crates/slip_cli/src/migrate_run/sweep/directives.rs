//! A diagnostic in a written using-directive belongs to the directive,
//! independently of whether the planner proposed a spelling at that name.
use super::*;
use crate::verify_diagnostics::{Diagnostics, Kind, UnitEvidence};
use slip_model::migrate::MigrateRule;
use slip_reduce::ladder::{Piece, Proposal};

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
pub(super) struct Choice {
    key: Digest,
    text: Vec<u8>,
    later: Option<(String, Vec<u8>)>,
}

fn replacement(
    unit: &UnitEvidence,
    path: &[u8],
    point: u64,
    rule: &MigrateRule,
    old: &[Vec<u8>],
) -> Option<Vec<u8>> {
    let tail = old.strip_prefix(rule.from.as_slice())?;
    let new: Vec<_> = rule.to.iter().chain(tail).cloned().collect();
    let mut text = Vec::new();
    for part in [old, &new] {
        let name = MigrateRule::format_path(part);
        let Some((file, at)) = unit.openings.get(&name) else {
            continue;
        };
        if file == path && *at >= point {
            continue;
        }
        if !text.is_empty() {
            text.extend_from_slice(b"; using namespace ");
        }
        text.extend_from_slice(b"::");
        text.extend_from_slice(name.as_bytes());
    }
    (!text.is_empty()).then_some(text)
}

impl Projection {
    pub(super) fn directive_diagnostics(
        &mut self,
        cx: Context<'_>,
        verdict: &publication::Verdict,
        overlay: &Overlay,
        evidence: &Diagnostics,
    ) {
        self.nominations.clear();
        self.missing_view.clear();
        self.survey.directive_sites.clear();
        let mut readers = BTreeMap::new();
        for &id in verdict.rejected.keys() {
            let Some(unit) = evidence.get(&id).filter(|u| !u.cut_short) else {
                continue;
            };
            for diagnostic in &unit.diagnostics {
                for point in &diagnostic.sites {
                    if !matches!(point.kind, Kind::Caret | Kind::Subject) {
                        continue;
                    }
                    let path = &point.file.path;
                    let offset = u64::from(point.lo);
                    let image = overlay.find(path).map(|i| &overlay.files[i]);
                    let mut pre = offset;
                    if let Some(file) = image {
                        if point.file.content != file.post.content
                            || point.file.size != file.post.size
                        {
                            continue;
                        }
                        let i = file.spans.partition_point(|s| s.post_hi <= offset);
                        // Existing writes are ordinary ladder sites. Never
                        // manufacture a second claim inside such a write.
                        if file.spans.get(i).is_some_and(|s| s.post_lo <= offset) {
                            continue;
                        }
                        if i > 0 {
                            let prev = &file.spans[i - 1];
                            pre = prev.pre_hi + (offset - prev.post_hi);
                        }
                    }
                    if let Some((&(lo, hi), by_reader)) = cx
                        .table
                        .nominees
                        .get(path)
                        .and_then(|rows| rows.range(..=(pre, u64::MAX)).next_back())
                        && pre < hi
                        && by_reader
                            .get(&id)
                            .is_some_and(|rows| rows.iter().any(|r| r.skip == "uneditable"))
                    {
                        let mut charged = false;
                        for row in &by_reader[&id] {
                            let (file, at) =
                                row.expansion.as_ref().map_or((path, lo), |(f, a)| (f, *a));
                            for slot in self.trials.anchors.keys() {
                                if matches!(slot,Site::Insert(i) if &i.path==file && i.at==at)
                                    && self.ladders.sites[slot].number() != 0
                                {
                                    self.anchor_votes.entry(slot.clone()).or_default().insert(id);
                                    charged = true;
                                }
                            }
                        }
                        if !charged {
                            self.directive_skips.entry(site(path, lo, hi)).or_default().insert(id);
                        }
                        continue;
                    }
                    let Some(rows) = cx.table.directives.get(path) else { continue };
                    let Some((&(lo, hi), owners)) = rows.range(..=(pre, u64::MAX)).next_back()
                    else {
                        continue;
                    };
                    if pre >= hi || owners.len() != 1 {
                        continue;
                    }
                    let &(a, b, key, guard) = owners.first().unwrap();
                    let at = site(path, a, b);
                    // An inserted pair can expose a missing original view
                    // in another reader. Attribute that unchanged target
                    // independently of any harm by the second directive.
                    if let Some(pair)=self.paired.iter().find(|s| matches!(s,Site::Insert(i) if &i.path==path && i.at==hi)) {
                        if !self.ladders.sites.contains_key(&at) {
                            let mut offers=Proposals::default();
                            offers.observe(at.clone(),&[key],Reason::None);
                            self.ladders.sites.extend(offers.reduce(|_,_|Base{rank:0,start:true}).sites);
                        }
                        self.survey.directive_sites.insert((path.clone(),offset),at.clone());
                        self.missing_view.insert(pair.clone(),at);
                        continue;
                    }
                    if matches!(&at,Site::Range(r) if self.ladders.nominations.contains_key(r))
                        || self.ladders.sites.get(&at).is_some_and(|l| {
                            l.number() != 0 || l.unit.is_some() || l.rungs().len() > 1
                        })
                    {
                        continue;
                    }
                    if image.is_some_and(|file| file.kept_post_range(lo, hi).is_none()) {
                        continue;
                    }
                    let Some(names) =
                        self.survey.directives.get(&(path.clone(), lo)).filter(|v| v.len() == 1)
                    else {
                        continue;
                    };
                    let Some(text) =
                        replacement(unit, path, offset, cx.rule, names.first().unwrap())
                    else {
                        continue;
                    };
                    self.survey.directive_sites.insert((path.clone(), offset), at.clone());
                    let old = names.first().unwrap();
                    let name = MigrateRule::format_path(old);
                    let later = guard
                        .then(|| {
                            let (file, first) = unit.openings.get(&name)?;
                            if file != path || *first <= offset {
                                return None;
                            }
                            let suffix =
                                slip_refactor::relocate::requalify::guarded_nomination(old)?;
                            Some((name, suffix))
                        })
                        .flatten();
                    self.nominations.entry(at.clone()).or_default().insert(Choice {
                        key,
                        text,
                        later,
                    });
                    readers.entry(at).or_insert(id);
                }
            }
        }
        self.offer_nominations(&readers);
    }

    fn offer_nominations(&mut self, readers: &BTreeMap<Site, Digest>) {
        for (at, choices) in &self.nominations {
            let Site::Range(r) = at else {
                continue;
            };
            let mut offers = Proposals::default();
            if choices.len() == 1 {
                let Choice { key, text, later } = choices.first().unwrap();
                let mut rungs = vec![(1, Rung::replace(vec![Piece::Literal(text.clone())]))];
                if let Some((name, suffix)) = later {
                    let mut guarded = text.clone();
                    guarded.extend_from_slice(b"; ");
                    guarded.extend(suffix);
                    rungs.push((2, Rung::replace(vec![Piece::Literal(guarded)])));
                    self.guards.insert(at.clone(), (*key, name.clone()));
                }
                offers.add(Proposal {
                    site: at.clone(),
                    rungs,
                    subjects: vec![*key],
                    unit: vec![],
                });
                self.ladders.nominations.insert(r.clone(), readers[at]);
            } else {
                offers.observe(at.clone(), &[], Reason::None);
            }
            self.ladders.sites.extend(offers.reduce(|_, _| Base { rank: 0, start: true }).sites);
        }
    }

    pub(super) fn step_nomination(
        &mut self,
        at: &Site,
        number: usize,
        limit: bool,
        context: Option<Context<'_>>,
        round: u64,
    ) -> bool {
        if number == 0 {
            if self.requests.contains_key(at) || limit
                || self.nominations.get(at).is_none_or(|choices| choices.len() != 1)
                || !self.ladders.advance(at)
            {
                return false;
            }
            if let Some(cx) = context {
                self.trace.ledger.audit.nomination(
                    round,
                    at,
                    at,
                    "directive_retarget",
                    cx.table,
                    &self.ladders,
                );
            }
            return true;
        }
        if !matches!(at, Site::Range(r) if self.ladders.nominations.contains_key(r)) {
            if !limit
                && self.ladders.sites[at].unit.is_none()
                && let Some(pair) = self.splits.get(at).filter(|p| p.len() == 1)
                && let Some(cx) = context
                && let Some(slot) = pair.first().unwrap().try_pair(at, &mut self.ladders, cx.rule)
            {
                self.trace.ledger.audit.nomination(
                    round,
                    at,
                    &slot,
                    "directive_pair",
                    cx.table,
                    &self.ladders,
                );
                self.paired.insert(slot);
                self.ladders.undo(at);
                return true;
            }
            return false;
        }
        // The visible part parsed, but R1 proved a dropped view.
        // Only now may an empty opening precede a later part.
        if !limit
            && number == 1
            && self.guards.contains_key(at)
            && self.splits.get(at).is_some_and(|p| p.len() == 1)
            && self.ladders.advance(at)
        {
            if let Some(cx) = context {
                self.trace.ledger.audit.nomination(
                    round,
                    at,
                    at,
                    "directive_pair",
                    cx.table,
                    &self.ladders,
                );
            }
            self.paired.insert(at.clone());
        } else {
            self.ladders.undo(at);
            if !limit && let Some(cx) = context {
                return self.after_nomination(at, cx, round);
            }
        }
        true
    }

    pub(super) fn live_guards(&self) -> Vec<Value> {
        self.guards
            .iter()
            .filter_map(|(at, (directive, name))| {
                let ladder = self.ladders.sites.get(at)?;
                if ladder.number() != 2 {
                    return None;
                }
                let (file, lo, _, _) = coordinates(at);
                Some(json_obj(vec![
                    ("file", Value::Str(String::from_utf8_lossy(file).into_owned())),
                    ("lo", json_u64(lo)),
                    ("directive", Value::Str(directive.to_string())),
                    ("namespace", Value::Str(name.clone())),
                ]))
            })
            .collect()
    }
}
