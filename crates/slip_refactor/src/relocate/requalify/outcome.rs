//! The front end's outcome digest of a unit, and what it says of two
//! (`spec/landed/migrate/WP-953.md`), in Slip's own words. The front end's types
//! end here.

use std::collections::BTreeMap;

use slip_kiln::Unit;
use slip_kiln::kiln::definition_lookup::DeclIdentityMove;
use slip_kiln::kiln::outcome::{
    Comparison, Components as KilnComponents, EditSide, OutcomeMap, RowKind as KilnKind, RowPair,
    RowVerdict as KilnVerdict, UnitOutcome, UnitVerdict as KilnUnit, UnknownReason, compare,
};
use slip_model::formats::clip_message;
use slip_model::outcome_digest::{
    Components, LISTED_MAX, OutcomeDigest, OutcomeRow, RowCounts, RowKind, RowVerdict, UnitVerdict,
};

/// The class that the front end itself declares on some targets.
const VA_LIST: &str = "std::__va_list";

/// What the front end's digest has of one unit. It is plain data, and outlives
/// the parse.
#[derive(Debug)]
pub struct ReaderOutcome {
    of: UnitOutcome,
    /// [`Unit::literal_table`]: its `spelled_text` has no place in it.
    literal_table: bool,
}

impl ReaderOutcome {
    /// Of a unit as it is; `None` without a live front end.
    pub fn plain(unit: &Unit<'_>) -> Option<Self> {
        unit.outcome(OutcomeMap::Identity).map(|out| Self::measured(unit, out, "image"))
    }

    /// Of a unit under the names that `map` gives it; `None` without a live
    /// front end.
    pub fn moved(unit: &Unit<'_>, map: &DeclIdentityMove<'_>) -> Option<Self> {
        unit.outcome(OutcomeMap::Move(map)).map(|out| Self::measured(unit, out, "source"))
    }

    // Measurement only. Resolve each declaration in the parse that owns its ID.
    // The worker log keeps the job and side apart. No ID leaves the parse.
    fn measured(unit: &Unit<'_>, out: UnitOutcome, side: &str) -> Self {
        use std::fmt::Write as _;
        use std::io::Write as _;

        if std::env::var_os("SLIP_MEASURE_UNKEYABLE").is_some_and(|v| v == "1") {
            let mut log = String::new();
            for (key, row) in out
                .rows
                .iter()
                .map(|(k, r)| (Some(k), r))
                .chain(out.unkeyed.iter().map(|r| (None, r)))
            {
                let Some(reason) = row.state.unknown() else { continue };
                let Some(id) = reason.decl() else { continue };
                let kind = unit.ast().decls.get(id).kind();
                let place = out.entity(id).and_then(|e| e.place.as_ref());
                let (file, offset) = place.map_or(("-", 0), |p| (p.file.as_ref(), p.offset));
                let key = key.map_or_else(|| "-".to_owned(), |k| format!("{k:032x}"));
                let _ = writeln!(
                    log,
                    "unkeyable\\t{side}\\t{key}\\t{reason}\\t{kind:?}\\t{file}\\t{offset}"
                );
            }
            let _ = std::io::stderr().lock().write_all(log.as_bytes());
        }
        Self { of: out, literal_table: unit.literal_table() }
    }

    /// Why the whole unit was not digested, in the front end's words, if it was
    /// not. One that has errors, say, was not.
    pub fn no_rows(&self) -> Option<String> {
        self.of.unknown.map(|why| why.to_string())
    }

    /// The front end's comparison of the source with the image `after`.
    pub fn compare(&self, after: &Self) -> OutcomeDigest {
        compared(&self.of, &after.of)
    }

    /// Whether the `spelled_text` of a comparison with `after` has no place in it.
    pub fn tells_places(&self, after: &Self) -> bool {
        self.literal_table && after.literal_table
    }
}

/// The front end's comparison of two outcomes, as the shard keeps it.
fn compared(before: &UnitOutcome, after: &UnitOutcome) -> OutcomeDigest {
    told(&compare(before, after), before, after)
}

/// The comparison `said` of two outcomes, as the shard keeps it. Its verdicts
/// are taken as they are (`spec/landed/migrate/WP-978.md` §1): the outcomes give
/// the names and places of the rows, and no state of theirs is read. The front
/// end gets more verdicts, kinds and components: what this version does not know
/// is `unknown`, in the front end's own words, and never equal. So is a row that
/// lives on one side alone: the front end has no digest for the other.
#[allow(
    unreachable_patterns,
    clippy::match_wildcard_for_single_variants,
    reason = "a later front end has more variants"
)]
fn told(said: &Comparison, before: &UnitOutcome, after: &UnitOutcome) -> OutcomeDigest {
    let (unit, why) = match said.unit {
        KilnUnit::Equal => (UnitVerdict::Equal, None),
        KilnUnit::EqualInCore => (UnitVerdict::EqualInCore, None),
        KilnUnit::Different => (UnitVerdict::Different, None),
        KilnUnit::Unknown(None)
            if before.scheme != after.scheme || before.config != after.config =>
        {
            return OutcomeDigest::unknown(
                "the front end ran with other settings for the source than for the image",
            );
        }
        KilnUnit::Unknown(why) => (UnitVerdict::Unknown, why),
        other => {
            return OutcomeDigest::unknown(&format!(
                "the front end's verdict on the unit is {other:?}"
            ));
        }
    };
    let (mut live, mut not_live) = (RowCounts::default(), RowCounts::default());
    let mut reasons = BTreeMap::<String, u64>::new();
    // The list has an end, and a difference says more than what is not known. Where
    // nothing differs but the texts of strings, each row is told (WP-963, WP-982).
    let texts = unit == UnitVerdict::EqualInCore
        && said.rows.iter().filter(|pair| pair.live).all(|pair| {
            let (verdict, components, _) = verdict(pair.verdict);
            verdict == RowVerdict::Equal
                || verdict == RowVerdict::EqualInCore && components.is_text()
        });
    let most = if texts { usize::MAX } else { LISTED_MAX };
    let (mut rows, mut later) = (Vec::new(), Vec::new());
    for pair in &said.rows {
        let Some(kind) = kind(pair.kind) else {
            return OutcomeDigest::unknown(&format!(
                "the front end has a row of the kind {:?}",
                pair.kind
            ));
        };
        let (verdict, components, reason) = verdict(pair.verdict);
        if !pair.live {
            not_live.add(verdict);
            continue;
        }
        live.add(verdict);
        if verdict == RowVerdict::Unknown {
            // Each unit of some targets has this class, whatever its source says.
            let builtin = pair.before.and_then(|d| before.entity(d));
            let builtin = builtin.is_some_and(|entity| entity.name == VA_LIST);
            let apart = if builtin {
                format!("{reason}, `{VA_LIST}` of the target")
            } else {
                reason.clone()
            };
            *reasons.entry(clip_message(&apart).to_owned()).or_default() += 1;
        }
        let list = match verdict {
            RowVerdict::Equal => continue,
            RowVerdict::Unknown | RowVerdict::EqualInCore => &mut later,
            RowVerdict::Different | RowVerdict::Added | RowVerdict::Removed => &mut rows,
        };
        if list.len() < most {
            list.push(row(pair, (kind, verdict, components, reason), before, after));
        }
    }
    rows.append(&mut later);
    rows.truncate(most);
    let beside = [why.map(|(side, why)| of_side(side, &why)), start(said), items(said, live)];
    let beside: Vec<_> = beside.into_iter().flatten().collect();
    let beside = beside.join("; ");
    let unit = no_nearer(unit, live, !beside.is_empty());
    OutcomeDigest {
        unit,
        reason: clip_message(&beside).to_owned(),
        live,
        not_live,
        reasons: reasons.into_iter().collect(),
        rows,
    }
}

/// The front end's words for why something is not known, after the side that it
/// is of.
fn of_side(side: EditSide, why: &UnknownReason) -> String {
    let side = match side {
        EditSide::Before => "source",
        EditSide::After => "image",
    };
    format!("{side}: {why}")
}

/// What the front end has against the order in which the unit starts its
/// variables. It compares the order apart from the rows; `None` if it is equal,
/// or if the front end compared nothing of the unit.
#[allow(
    unreachable_patterns,
    clippy::match_wildcard_for_single_variants,
    reason = "a later front end has more verdicts"
)]
fn start(said: &Comparison) -> Option<String> {
    Some(match said.init_order {
        KilnVerdict::Equal => return None,
        KilnVerdict::NotCompared if matches!(said.unit, KilnUnit::Unknown(Some(_))) => return None,
        KilnVerdict::Different => {
            "init_order: the unit starts its variables in another order, or other ones".to_owned()
        }
        KilnVerdict::Unknown(side, why) => format!("init_order: {}", of_side(side, &why)),
        other => format!("init_order: {other:?}"),
    })
}

/// The front end counts the items of the unit that no row has, such as `asm` at
/// namespace scope, in its verdict alone. So a verdict that no live row and no
/// order of the start explains is theirs.
fn items(said: &Comparison, live: RowCounts) -> Option<String> {
    let one_side = || {
        said.rows.iter().any(|pair| pair.live && matches!(pair.verdict, KilnVerdict::LiveOnOneSide))
    };
    let what = match said.unit {
        KilnUnit::Different if live.different + live.added + live.removed == 0 && !one_side() => {
            "different"
        }
        KilnUnit::EqualInCore
            if live.equal_in_core == 0 && matches!(said.init_order, KilnVerdict::Equal) =>
        {
            "equal in core"
        }
        _ => return None,
    };
    Some(format!("unit (items that no row has): {what}"))
}

/// The verdict on a unit, but not one that is nearer to equal than what is
/// against it. The front end gives none; a row that this version does not know is
/// `unknown` here and need not be there.
fn no_nearer(said: UnitVerdict, live: RowCounts, beside: bool) -> UnitVerdict {
    if live.different + live.added + live.removed > 0 {
        return UnitVerdict::Different;
    }
    match said {
        UnitVerdict::Equal | UnitVerdict::EqualInCore if live.unknown > 0 => UnitVerdict::Unknown,
        UnitVerdict::Equal if beside => UnitVerdict::Unknown,
        UnitVerdict::Equal if live.equal_in_core > 0 => UnitVerdict::EqualInCore,
        said => said,
    }
}

#[allow(unreachable_patterns, reason = "a later front end has more kinds")]
fn kind(of: KilnKind) -> Option<RowKind> {
    Some(match of {
        KilnKind::Function => RowKind::Function,
        KilnKind::Variable => RowKind::Variable,
        KilnKind::MemberInit => RowKind::MemberInitializer,
        KilnKind::Class => RowKind::Class,
        KilnKind::Enumeration => RowKind::Enumeration,
        KilnKind::Declared => RowKind::Declared,
        _ => return None,
    })
}

#[allow(
    unreachable_patterns,
    clippy::match_wildcard_for_single_variants,
    reason = "a later front end has more verdicts"
)]
fn verdict(of: KilnVerdict) -> (RowVerdict, Components, String) {
    let plain = |verdict| (verdict, Components::default(), String::new());
    let open =
        |why: &str| (RowVerdict::Unknown, Components::default(), clip_message(why).to_owned());
    match of {
        KilnVerdict::Equal => plain(RowVerdict::Equal),
        KilnVerdict::Different => plain(RowVerdict::Different),
        KilnVerdict::Added => plain(RowVerdict::Added),
        KilnVerdict::Removed => plain(RowVerdict::Removed),
        KilnVerdict::EqualInCore(KilnComponents { position, name_text, spelled_text, .. })
            if position || name_text || spelled_text =>
        {
            let components = Components { position, name_text, spelled_text };
            (RowVerdict::EqualInCore, components, String::new())
        }
        KilnVerdict::Unknown(side, why) => open(&of_side(side, &why)),
        other => open(&format!("{other:?}")),
    }
}

fn row(
    pair: &RowPair,
    (kind, verdict, components, reason): (RowKind, RowVerdict, Components, String),
    before: &UnitOutcome,
    after: &UnitOutcome,
) -> OutcomeRow {
    let source = || before.entity(pair.before?);
    let entity = source().or_else(|| after.entity(pair.after?));
    let place = entity.and_then(|entity| entity.place.as_ref());
    OutcomeRow {
        kind,
        verdict,
        components,
        reason,
        name: entity.map_or_else(String::new, |entity| clip_message(&entity.name).to_owned()),
        file: place.map_or_else(Vec::new, |place| place.file.as_bytes().to_vec()),
        offset: place.map_or(0, |place| place.offset.into()),
        key: pair.key,
    }
}

#[cfg(test)]
mod tests;
