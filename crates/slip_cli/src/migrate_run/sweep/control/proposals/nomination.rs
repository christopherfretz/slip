//! A using-directive and the second one the planner may have written behind
//! its semicolon. Both can end up naming the destination, so the first
//! one's step also decides the second one.
use super::*;
use slip_model::edits::Side;
use slip_model::migrate::MigrateRule;
use slip_reduce::ladder::{Insertion, Piece};

/// Empty the slot of a second directive for the write of its owner. The
/// planned write is kept to put it back with the owner's original name.
#[derive(Clone)]
pub(super) struct Retirement {
    pub slot: Site,
    pub write: Rung,
    owner: Site,
    rung: Rung,
}

impl Retirement {
    /// The reset only means something beside its own retarget. Bind it to
    /// that write, or a refuted attempt would rule out the owner's next one.
    pub fn delta(&self, l: &Ladders) -> Delta {
        let Delta::Step { site, .. } = step(l, &self.slot, &self.write) else {
            unreachable!("a step")
        };
        let mut e = Encoder::new();
        ledger::SiteId::new(l, &self.owner, &self.rung).encode(&mut e);
        e.digest(&self.rung.content_id());
        Delta::Step { site, write: tagged_digest("slip.control.retire.v1", e.as_bytes()).0 }
    }
}

/// A step ready to be proposed.
pub(super) struct Next {
    pub unit: Unit,
    pub names_destination: bool,
    /// The slot this unit empties.
    pub retired: Option<Site>,
}

/// What stands in the companion slot while a directive takes a write.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Companion {
    /// Nothing there names the destination a second time.
    None,
    /// The exact second directive, to be reset in the same unit.
    Exact(Site, Rung),
    /// A write this step may not remove, yet cannot stand beside either.
    Unclear,
}

fn remember(l: &Ladders, changes: &mut BTreeMap<Delta, Change>, at: &Site, rung: Rung) -> Delta {
    let d = step(l, at, &rung);
    changes.insert(d.clone(), Change::Step(at.clone(), rung, l.sites[at].chosen().clone()));
    d
}

/// The step with the reset it needs. None if the slot holds anything but
/// the exact companion, or the records do not identify the directive.
pub(super) fn step_unit(
    p: &Projection,
    cx: Context<'_>,
    changes: &mut BTreeMap<Delta, Change>,
    at: &Site,
    rung: &Rung,
) -> Option<Next> {
    if rung == &Rung::Base {
        let unit = Unit::new(original(&p.ladders, changes, at));
        return Some(Next { unit, names_destination: false, retired: None });
    }
    let found = destination(p, cx, at, rung).ok()?;
    let companion = match &found {
        Some((end, name)) => companion(p, changes, at, *end, name),
        None => Companion::None,
    };
    if companion == Companion::Unclear {
        return None;
    }
    let mut unit = Unit::one(remember(&p.ladders, changes, at, rung.clone()));
    let mut retired = None;
    if let Companion::Exact(slot, write) = companion {
        let reset = Retirement { slot: slot.clone(), write, owner: at.clone(), rung: rung.clone() };
        let d = reset.delta(&p.ladders);
        changes.insert(d.clone(), Change::Retire(reset));
        unit.deltas.insert(d);
        retired = Some(slot);
    }
    Some(Next { unit, names_destination: found.is_some(), retired })
}

/// The original spelling, and the companion a control reset for this site.
/// Without the latter the directive would lose the destination's view.
pub(super) fn original(
    l: &Ladders,
    changes: &mut BTreeMap<Delta, Change>,
    at: &Site,
) -> BTreeSet<Delta> {
    let mut deltas = BTreeSet::from([remember(l, changes, at, Rung::Base)]);
    if let Some((slot, write)) = retired(changes, at) {
        deltas.insert(remember(l, changes, &slot, write));
    }
    deltas
}

/// Between generations only the recipes of accepted units are kept, so a
/// recorded reset is one the control holds.
fn retired(changes: &BTreeMap<Delta, Change>, at: &Site) -> Option<(Site, Rung)> {
    changes.values().find_map(|c| match c {
        Change::Retire(r) if &r.owner == at => Some((r.slot.clone(), r.write.clone())),
        _ => None,
    })
}

/// The end of the directive and the namespace path it takes over there, if
/// this write names the destination. Err if the records do not tell.
fn destination(
    p: &Projection,
    cx: Context<'_>,
    at: &Site,
    rung: &Rung,
) -> std::result::Result<Option<(u64, String)>, ()> {
    let Site::Range(r) = at else { return Ok(None) };
    let Rung::Write { pieces, token } = rung else { return Ok(None) };
    if !p.ladders.nominations.contains_key(r) {
        return Ok(None);
    }
    let (&(start, end), owners) = cx
        .table
        .directives
        .get(&r.path)
        .and_then(|ds| ds.range(..=(r.lo, u64::MAX)).next_back())
        .ok_or(())?;
    let &(lo, hi, _, _) = owners.first().ok_or(())?;
    let paths = p.survey.directives.get(&(r.path.clone(), start)).ok_or(())?;
    if owners.len() != 1 || (lo, hi) != (r.lo, r.hi) || paths.len() != 1 {
        return Err(());
    }
    let old = paths.first().ok_or(())?;
    let rest = old.strip_prefix(cx.rule.from.as_slice()).ok_or(())?;
    let to: Vec<_> = cx.rule.to.iter().chain(rest).cloned().collect();
    let name = MigrateRule::format_path(&to);
    let kept = format!("::{}", MigrateRule::format_path(old));
    let ([Piece::Literal(text)], None) = (pieces.as_slice(), token) else { return Err(()) };
    // An empty opening may follow the nomination and name the original
    // namespace again. It never names the destination.
    let guard = slip_refactor::relocate::requalify::guarded_nomination(old);
    let spells = |form: &str| {
        text.strip_prefix(form.as_bytes()).is_some_and(|tail| {
            tail.is_empty() || tail.strip_prefix(b"; ").is_some_and(|t| guard.as_deref() == Some(t))
        })
    };
    if spells(&format!("::{name}")) || spells(&format!("{kept}; using namespace ::{name}")) {
        Ok(Some((end, name)))
    } else if spells(&kept) {
        Ok(None)
    } else {
        Err(())
    }
}

/// The planner can write the second directive before the first judgment, so
/// the pairs installed by this driver do not identify it. It is matched by
/// its recorded slot, token and content.
fn companion(
    p: &Projection,
    changes: &BTreeMap<Delta, Change>,
    at: &Site,
    end: u64,
    name: &str,
) -> Companion {
    // An earlier retarget's reset stays part of the unit replacing it.
    if let Some((slot, write)) = retired(changes, at) {
        return Companion::Exact(slot, write);
    }
    let Site::Range(r) = at else { return Companion::None };
    let slot =
        Site::Insert(Insertion { path: r.path.clone(), at: end, side: Side::After, rank: 2 });
    let Some(other) = p.ladders.sites.get(&slot).filter(|l| l.number() != 0) else {
        return Companion::None;
    };
    // A pair this driver installed belongs to a unit the control accepted.
    // That unit cannot lose one of its writes to another.
    if other.unit.is_some()
        || p.paired.contains(&slot)
        || p.ladders.dropped.contains_key(&slot)
        || !names_only(other.chosen(), end, name)
    {
        return Companion::Unclear;
    }
    Companion::Exact(slot, other.chosen().clone())
}

/// One plain directive for the path, bound to the semicolon ending at `end`.
fn names_only(rung: &Rung, end: u64, name: &str) -> bool {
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
mod tests;
