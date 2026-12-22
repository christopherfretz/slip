//! A nomination and its second directive share the first one's semicolon.
use super::*;
use slip_model::edits::Side;
use slip_model::migrate::MigrateRule;
use slip_reduce::ladder::{Insertion, Piece};

pub(super) fn remember(
    l: &Ladders,
    changes: &mut BTreeMap<Delta, Change>,
    at: &Site,
    rung: Rung,
) -> Delta {
    let d = step(l, at, &rung);
    changes.insert(d.clone(), Change::Step(at.clone(), rung, l.sites[at].chosen().clone()));
    d
}

pub(super) fn step_unit(
    p: &Projection,
    cx: Context<'_>,
    changes: &mut BTreeMap<Delta, Change>,
    at: &Site,
    rung: &Rung,
) -> Option<Unit> {
    let retire = companion(p, cx, at, rung).ok()?;
    let mut unit = Unit::one(remember(&p.ladders, changes, at, rung.clone()));
    if let Some(slot) = retire {
        unit.deltas.insert(remember(&p.ladders, changes, &slot, Rung::Base));
    }
    Some(unit)
}

/// A planner pair can predate the first judgment, so the set of pairs
/// installed by this driver alone cannot identify the duplicate. Retire
/// only the exact destination insertion and do it in the retarget's unit.
fn companion(
    p: &Projection,
    cx: Context<'_>,
    at: &Site,
    rung: &Rung,
) -> std::result::Result<Option<Site>, ()> {
    let Site::Range(r) = at else { return Ok(None) };
    if rung == &Rung::Base || !p.ladders.nominations.contains_key(r) {
        return Ok(None);
    }
    let Some((&(start, end), owners)) =
        cx.table.directives.get(&r.path).and_then(|ds| ds.range(..=(r.lo, u64::MAX)).next_back())
    else {
        return Ok(None);
    };
    let slot =
        Site::Insert(Insertion { path: r.path.clone(), at: end, side: Side::After, rank: 2 });
    let Some(other) = p.ladders.sites.get(&slot).filter(|l| l.number() != 0) else {
        return Ok(None);
    };
    let &(lo, hi, _, _) = owners.first().ok_or(())?;
    let paths = p.survey.directives.get(&(r.path.clone(), start)).ok_or(())?;
    if owners.len() != 1 || (lo, hi) != (r.lo, r.hi) || paths.len() != 1 {
        return Err(());
    }
    let old = paths.first().ok_or(())?;
    let suffix = old.strip_prefix(cx.rule.from.as_slice()).ok_or(())?;
    let to: Vec<_> = cx.rule.to.iter().chain(suffix).cloned().collect();
    let name = MigrateRule::format_path(&to);
    let new = format!("::{name}");
    let both = format!("::{}; using namespace {new}", MigrateRule::format_path(old));
    let Rung::Write { pieces, token: None } = rung else { return Err(()) };
    let [Piece::Literal(text)] = pieces.as_slice() else { return Err(()) };
    // The optional guard comes after the generated nomination. Never
    // infer a namespace from source bytes or remove a different insertion.
    if ![new, both].iter().any(|form| {
        text == form.as_bytes()
            || text
                .strip_prefix(form.as_bytes())
                .and_then(|tail| tail.strip_prefix(b"; "))
                .is_some_and(|suffix| {
                    slip_refactor::relocate::requalify::guarded_nomination(old)
                        .is_some_and(|guard| guard == suffix)
                })
    }) {
        return Ok(None);
    }
    if other.unit.is_some()
        || p.ladders.dropped.contains_key(&slot)
        || !duplicate(other.chosen(), end, &name)
    {
        return Err(());
    }
    Ok(Some(slot))
}

fn duplicate(rung: &Rung, end: u64, name: &str) -> bool {
    let Rung::Write { pieces, token: Some(token) } = rung else { return false };
    if token.hi != end || token.lo.checked_add(1) != Some(end) {
        return false;
    }
    let mut bytes = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Literal(text) | Piece::Identifier { text, key: None } => {
                bytes.extend_from_slice(text);
            }
            _ => return false,
        }
    }
    bytes == format!("using namespace ::{name};").as_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::edits::TokenRange;
    use slip_reduce::ladder::Proposal;

    #[test]
    fn wp550_retarget_retires_only_the_matching_planned_second_directive() {
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let mut table = Physical::default();
        let key = Digest([31; 32]);
        let at = site(b"/file", 16, 22);
        let Site::Range(r) = &at else { unreachable!() };
        let slot =
            Site::Insert(Insertion { path: r.path.clone(), at: 23, side: Side::After, rank: 2 });
        let write = |s: &[u8]| Rung::replace(vec![Piece::Literal(s.to_vec())]);
        let mut offers = Proposals::default();
        let new = write(b"::acme");
        offers.add(Proposal {
            site: at.clone(),
            rungs: vec![(1, new.clone())],
            subjects: vec![key],
            unit: vec![],
        });
        let token = Some(TokenRange { lo: 22, hi: 23 });
        let inserted = Rung::Write {
            pieces: vec![
                Piece::Literal(b"using namespace ::".to_vec()),
                Piece::Identifier { text: b"acme".to_vec(), key: None },
                Piece::Literal(b";".to_vec()),
            ],
            token,
        };
        offers.add(Proposal {
            site: slot.clone(),
            rungs: vec![(0, inserted.clone())],
            subjects: vec![key],
            unit: vec![],
        });
        let mut p = Projection {
            ladders: offers.reduce(|s, _| Base { rank: 1, start: s == &at }),
            ..Projection::default()
        };
        p.ladders.nominations.insert(r.clone(), Digest([17; 32]));
        p.survey.directives.entry((r.path.clone(), 0)).or_default().insert(rule.from.clone());
        table
            .directives
            .entry(r.path.clone())
            .or_default()
            .entry((0, 23))
            .or_default()
            .insert((16, 22, key, true));
        let cx = Context { table: &table, rule: &rule };
        assert_eq!(p.ladders.sites[&at].number(), 0);
        assert_eq!(p.ladders.sites[&slot].chosen(), &inserted);
        assert!(p.paired.is_empty());
        let mut changes = BTreeMap::new();
        let unit = step_unit(&p, cx, &mut changes, &at, &new).unwrap();
        assert_eq!(unit.deltas.len(), 2);
        for delta in &unit.deltas {
            let Change::Step(site, after, before) = &changes[delta] else { panic!() };
            assert_eq!(p.ladders.sites[site].chosen(), before);
            assert!(p.ladders.retry(site, after));
        }
        assert_eq!(p.ladders.sites[&at].chosen(), &new);
        assert_eq!(p.ladders.sites[&slot].number(), 0);
        for delta in &unit.deltas {
            let Change::Step(site, _, before) = &changes[delta] else { panic!() };
            assert!(p.ladders.retry(site, before));
        }
        assert_eq!(p.ladders.sites[&at].number(), 0);
        assert_eq!(p.ladders.sites[&slot].chosen(), &inserted);
        let reset = Ok(Some(slot.clone()));
        assert_eq!(companion(&p, cx, &at, &new), reset);
        assert_eq!(companion(&p, cx, &at, &write(b"::legacy; using namespace ::acme")), reset);
        assert_eq!(
            companion(
                &p,
                cx,
                &at,
                &write(b"::acme; namespace legacy { } using namespace ::legacy")
            ),
            reset
        );
        assert_eq!(companion(&p, cx, &at, &write(b"::legacy")), Ok(None));
        assert_eq!(companion(&p, cx, &at, &Rung::Base), Ok(None));
        assert!(!duplicate(&inserted, 24, "acme"));
        assert!(!duplicate(&inserted, 23, "other"));
        p.ladders.sites.get_mut(&slot).unwrap().unit = Some(key);
        assert_eq!(companion(&p, cx, &at, &new), Err(()));
        p.ladders.sites.get_mut(&slot).unwrap().unit = None;
        p.ladders.undo(&slot);
        assert_eq!(companion(&p, cx, &at, &new), Ok(None));
    }
}
