//! A rejected change of view leaves the original directive in place.
//! Keep its nominee visible first, then pin its recorded opening members.
use super::*;
use slip_model::edits::{Side, TokenRange};
use slip_model::keys::Parent;
use slip_model::migrate::{MigrateRule, namespace_parent};
use slip_reduce::ladder::Insertion;

#[derive(Clone)]
pub(in crate::migrate_run) struct Anchor {
    pub origin: Site,
    pub namespace: String,
    pub text: String,
    pub created: BTreeSet<Digest>,
}

impl Anchor {
    pub fn json(&self, slot: &Site) -> Value {
        json_obj(vec![
            ("insertion", blame::location(slot)),
            ("origin", blame::location(&self.origin)),
            ("namespace", Value::Str(self.namespace.clone())),
            ("text", Value::Str(self.text.clone())),
            (
                "created",
                Value::Array(self.created.iter().map(|k| Value::Str(k.to_string())).collect()),
            ),
        ])
    }
}

#[derive(Clone, Default)]
pub(in crate::migrate_run) struct Request {
    pub round: u64,
    pub readers: BTreeSet<Digest>,
    members: BTreeMap<Digest, BTreeSet<Digest>>,
    recheck: bool,
    pub skipped: Vec<Value>,
}

impl Request {
    pub(super) fn pin_subjects(&self, movers: &BTreeSet<Digest>) -> BTreeSet<Digest> {
        self.members.values().flat_map(|keys| keys.intersection(movers).copied()).collect()
    }

    pub(super) fn refresh(&mut self, audit: &evidence::Audit, at: &Site, round: u64) {
        if std::mem::take(&mut self.recheck) {
            let failed = audit.rejecting_readers(at, round);
            self.members.retain(|reader, _| failed.is_some_and(|r| r.contains(reader)));
            self.round = round;
        }
    }

    fn skip(&mut self, kind: &str, reason: &str) {
        self.skipped.push(json_obj(vec![
            ("kind", Value::Str(kind.into())),
            ("reason", Value::Str(reason.into())),
        ]));
    }
}

impl Projection {
    // An expansion diagnostic can point at the definition. Only
    // Kiln's recorded expansion links it back to a changed directive.
    pub(super) fn macro_nomination(
        &mut self,
        table: &Physical,
        path: &[u8],
        pre: u64,
        id: Digest,
    ) -> bool {
        if let Some((&(lo, hi), by_reader)) =
            table.nominees.get(path).and_then(|rows| rows.range(..=(pre, u64::MAX)).next_back())
            && pre < hi
            && by_reader.get(&id).is_some_and(|rows| rows.iter().any(|r| r.skip == "uneditable"))
        {
            let mut charged = false;
            for row in &by_reader[&id] {
                let (file, at) =
                    row.expansion.as_ref().map_or((path, lo), |(f, a)| (f.as_slice(), *a));
                for slot in self.trials.anchors.keys() {
                    if matches!(slot,Site::Insert(i) if i.path==file && i.at==at)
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
            return true;
        }
        false
    }

    pub(super) fn skipped_directives(&self) -> Value {
        Value::Array(
            self.directive_skips
                .iter()
                .map(|(at, ids)| {
                    json_obj(vec![
                        ("origin", blame::location(at)),
                        (
                            "readers",
                            Value::Array(ids.iter().map(|d| Value::Str(d.to_string())).collect()),
                        ),
                        ("namespace_anchor", Value::Str("uneditable".into())),
                        ("hard_pin", Value::Str("opening_unknown".into())),
                    ])
                })
                .collect(),
        )
    }

    pub(super) fn after_nomination(&mut self, at: &Site, cx: Context<'_>, round: u64) -> bool {
        let Some((evidence, readers)) = self.trace.ledger.audit.nomination_evidence(at, round)
        else {
            return false;
        };
        let mut request = Request { round: evidence, readers, ..Request::default() };
        match self.anchor(at, cx, &mut request) {
            Ok((slot, anchor)) => {
                let record = anchor.json(&slot);
                self.trace.ledger.audit.anchor(round, at, &slot, &record, cx.table, &self.ladders);
                self.trials.anchors.insert(slot, anchor);
                self.trials.requests.insert(at.clone(), request);
                true
            }
            Err(reason) => {
                request.skip("namespace_anchor", reason);
                // A simultaneous repair can restore the original view.
                // Judge it once before pinning any known opening members.
                request.recheck = reason == "banked_anchor"
                    || request.members.values().any(|keys| !keys.is_empty());
                if !request.recheck {
                    request.skip("hard_pin", "opening_unknown");
                }
                let recheck = request.recheck;
                self.trials.requests.insert(at.clone(), request);
                recheck
            }
        }
    }

    fn anchor(
        &mut self,
        at: &Site,
        cx: Context<'_>,
        request: &mut Request,
    ) -> std::result::Result<(Site, Anchor), &'static str> {
        let Site::Range(r) = at else { return Err("uneditable") };
        let (&extent, owners) = cx
            .table
            .directives
            .get(&r.path)
            .and_then(|rows| rows.range(..=(r.lo, u64::MAX)).next_back())
            .ok_or("uneditable")?;
        let &(a, b, key, _) = owners.first().ok_or("uneditable")?;
        if owners.len() != 1 || a > r.lo || b < r.hi {
            return Err("uneditable");
        }
        let rows = cx
            .table
            .nominees
            .get(&r.path)
            .and_then(|rows| rows.get(&extent))
            .ok_or("opening_unknown")?;
        let mut keys = BTreeMap::<_, BTreeSet<Digest>>::new();
        for id in &request.readers {
            for row in rows.get(id).ok_or("opening_unknown")? {
                if row.skip == "uneditable" {
                    return Err("uneditable");
                }
                keys.entry(*id).or_default().extend(row.members.as_ref().ok_or("opening_unknown")?);
            }
        }
        request.members = keys;
        let nominee = self
            .survey
            .directives
            .get(&(r.path.clone(), extent.0))
            .filter(|v| v.len() == 1)
            .and_then(|v| v.first());
        if cx.table.anchors_disabled {
            return Err("disabled");
        }
        let mut records = request.readers.iter().flat_map(|id| &rows[id]);
        let first = records.next().ok_or("opening_unknown")?;
        for row in std::iter::once(first).chain(records) {
            if !row.skip.is_empty() {
                return Err(match row.skip.as_str() {
                    "block_scope" => "block_scope",
                    "enclosing_scope" => "enclosing_scope",
                    "namespace_alias" => "namespace_alias",
                    "uneditable" => "uneditable",
                    _ => "opening_unknown",
                });
            }
            if row.token_end != first.token_end || row.inline != first.inline {
                return Err("different_openings");
            }
        }
        let path = nominee.ok_or("opening_unknown")?;
        if path.len() != first.inline.len() || path.is_empty() {
            return Err("unwritten_path");
        }
        let mut created = BTreeSet::new();
        let mut text = String::new();
        for (i, part) in path.iter().enumerate() {
            if first.inline[i] {
                text.push_str("inline ");
            }
            text.push_str("namespace ");
            text.push_str(std::str::from_utf8(part).map_err(|_| "uneditable")?);
            text.push_str(" {");
            if i + 1 < path.len() {
                text.push(' ');
            }
            if let Parent::Unit(id) = namespace_parent(&path[..=i]) {
                created.insert(id);
            }
        }
        text.push_str(&"} ".repeat(path.len()));
        text.pop();
        let slot = Insertion { path: r.path.clone(), at: extent.0, side: Side::Before, rank: 2 };
        // A simultaneous rollback may already have restored the opening
        // supplied at this directive by the previous image. Compare it again.
        if self.restored_anchor(&slot, &created) {
            return Err("banked_anchor");
        }
        let token = TokenRange { lo: extent.0, hi: first.token_end };
        if !self.ladders.insert_repair(&[(slot.clone(), token, text.as_bytes().to_vec())], key) {
            return Err("no_free_anchor");
        }
        Ok((
            Site::Insert(slot),
            Anchor { origin: at.clone(), namespace: MigrateRule::format_path(path), text, created },
        ))
    }

    fn restored_anchor(&self, slot: &Insertion, created: &BTreeSet<Digest>) -> bool {
        let Some((lo, keys)) = self.banked_anchors.get(&Site::Insert(slot.clone())) else {
            return false;
        };
        keys == created && !self.ladders.sites.iter().any(|(at, ladder)| {
            ladder.number() != 0
                && matches!(at, Site::Range(r) if r.path == slot.path && r.lo < slot.at && r.hi > *lo)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_reduce::ladder::{Piece, Proposal};

    #[test]
    fn wp518_banked_opening_must_match_the_entire_path_and_survive_the_current_choices() {
        let path = b"/shared.h".to_vec();
        let mut slot = Insertion { path: path.clone(), at: 42, side: Side::Before, rank: 2 };
        let inner = Digest([1; 32]);
        let outer = Digest([2; 32]);
        let keys = BTreeSet::from([inner, outer]);
        let opening = site(&path, 12, 18);
        let mut sweep = Sweep::default();
        sweep.proposals.add(Proposal {
            site: opening.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![outer],
            unit: vec![],
        });
        let mut p = sweep.finish(&Offers::default(), &ContestTally::default());
        p.banked_anchors.insert(Site::Insert(slot.clone()), (2, keys.clone()));
        assert!(!p.restored_anchor(&slot, &keys));
        p.ladders.undo(&opening);
        assert!(p.restored_anchor(&slot, &keys));
        assert!(!p.restored_anchor(&slot, &BTreeSet::from([outer])));
        slot.at += 1;
        assert!(!p.restored_anchor(&slot, &keys));
    }

    fn refused_anchor(banked: bool) -> (Projection, Physical, Site) {
        use slip_reduce::fold::Nominee;

        let path = b"/shared.h".to_vec();
        let reader = Digest([9; 32]);
        let key = Digest([3; 32]);
        let extent = (10, 32);
        let at = site(&path, 26, 32);

        let mut table = Physical::default();
        table
            .directives
            .entry(path.clone())
            .or_default()
            .insert(extent, BTreeSet::from([(26, 32, key, false)]));
        if banked {
            table.nominees.entry(path.clone()).or_default().insert(
                extent,
                BTreeMap::from([(
                    reader,
                    BTreeSet::from([Nominee {
                        token_end: 15,
                        skip: String::new(),
                        inline: vec![false],
                        expansion: None,
                        members: Some(BTreeSet::new()),
                    }]),
                )]),
            );
        }

        let mut sweep = Sweep::default();
        sweep.proposals.add(Proposal {
            site: at.clone(),
            rungs: vec![(0, Rung::replace(vec![Piece::Literal(b"acme".to_vec())]))],
            subjects: vec![],
            unit: vec![],
        });
        let mut p = sweep.finish(&Offers::default(), &ContestTally::default());
        p.survey
            .directives
            .insert((path.clone(), extent.0), BTreeSet::from([vec![b"legacy".to_vec()]]));
        if banked {
            let Parent::Unit(ns_key) = namespace_parent(&[b"legacy".to_vec()]) else {
                unreachable!()
            };
            let slot = Insertion { path: path.clone(), at: extent.0, side: Side::Before, rank: 2 };
            p.banked_anchors.insert(Site::Insert(slot), (2, BTreeSet::from([ns_key])));
        }

        let mut round_blame = blame::Round::default();
        round_blame.sites.insert(
            at.clone(),
            blame::Signals {
                readers: BTreeSet::from([reader]),
                helped: BTreeSet::new(),
                first: Some(true),
                vote: false,
            },
        );
        let current = ledger::Baseline {
            pins: BTreeSet::new(),
            chosen: BTreeMap::new(),
            rejected: BTreeSet::new(),
            accepted: BTreeSet::new(),
            base_readers: BTreeSet::new(),
            refuted: BTreeSet::new(),
            confirmed: BTreeSet::new(),
            overlay: Digest([0; 32]),
            verify_round: 1,
            score: (0, 0, 0, 0),
        };
        p.trace.ledger.audit.measure(None, &current, &mut round_blame, &p.ladders, &table);

        (p, table, at)
    }

    #[test]
    fn wp518_banked_anchor_rechecks_even_with_empty_opening_members() {
        let (mut p, table, at) = refused_anchor(true);
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &table, rule: &rule };
        assert!(
            p.after_nomination(&at, cx, 1),
            "banked_anchor must schedule a recheck even when opening members are empty"
        );
        let req = &p.trials.requests[&at];
        assert!(req.recheck);
        let skipped: Vec<_> = req
            .skipped
            .iter()
            .map(|row| {
                (row.get("kind").and_then(Value::as_str), row.get("reason").and_then(Value::as_str))
            })
            .collect();
        assert_eq!(skipped, vec![(Some("namespace_anchor"), Some("banked_anchor"))]);
    }

    #[test]
    fn wp518_unknown_opening_without_a_banked_anchor_skips_the_pin_and_recheck() {
        let (mut p, table, at) = refused_anchor(false);
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let cx = Context { table: &table, rule: &rule };
        assert!(
            !p.after_nomination(&at, cx, 1),
            "an unknown opening with no banked anchor must not schedule a recheck"
        );
        let req = &p.trials.requests[&at];
        assert!(!req.recheck);
        assert!(req.members.values().all(BTreeSet::is_empty));
        let skipped: Vec<_> = req
            .skipped
            .iter()
            .map(|row| {
                (row.get("kind").and_then(Value::as_str), row.get("reason").and_then(Value::as_str))
            })
            .collect();
        assert_eq!(
            skipped,
            vec![
                (Some("namespace_anchor"), Some("opening_unknown")),
                (Some("hard_pin"), Some("opening_unknown"))
            ]
        );
    }

    mod zz_review356_empty_members;
}
