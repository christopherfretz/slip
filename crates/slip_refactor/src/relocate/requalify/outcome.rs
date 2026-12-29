//! The front end's outcome digest of a unit, and what it says of two
//! (`spec/landed/migrate/WP-953.md`), in Slip's own words. The front end's types
//! end here.

use std::collections::BTreeMap;

use slip_kiln::Unit;
use slip_kiln::kiln::definition_lookup::DeclIdentityMove;
use slip_kiln::kiln::outcome::{
    Components as KilnComponents, OutcomeMap, RowKind as KilnKind, RowPair, RowState,
    RowVerdict as KilnVerdict, UnitOutcome, UnitVerdict as KilnUnit, compare,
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
pub struct ReaderOutcome(UnitOutcome);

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
                use std::fmt::Write as _;
                let _ = writeln!(
                    log,
                    "unkeyable\\t{side}\\t{key}\\t{reason}\\t{kind:?}\\t{file}\\t{offset}"
                );
            }
            let _ = std::io::stderr().lock().write_all(log.as_bytes());
        }
        Self(out)
    }

    /// Whether the unit was digested. One that has errors, say, was not.
    pub fn has_rows(&self) -> bool {
        self.0.unknown.is_none()
    }

    /// The front end's comparison of the source with the image `after`.
    pub fn compare(&self, after: &Self) -> OutcomeDigest {
        compared(&self.0, &after.0)
    }
}

/// The front end's comparison of two outcomes, as the shard keeps it. The front
/// end gets more verdicts, kinds and components: what this version does not know
/// is `unknown`, in the front end's own words, and never equal. So is a row that
/// lives on one side alone: the front end has no digest for the other.
#[allow(
    unreachable_patterns,
    clippy::match_wildcard_for_single_variants,
    reason = "a later front end has more variants"
)]
fn compared(before: &UnitOutcome, after: &UnitOutcome) -> OutcomeDigest {
    let said = compare(before, after);
    let unit = match said.unit {
        KilnUnit::Equal => UnitVerdict::Equal,
        KilnUnit::EqualInCore => UnitVerdict::EqualInCore,
        KilnUnit::Different => UnitVerdict::Different,
        KilnUnit::Unknown(Some((_, why)))
            if before.unknown.is_some() || after.unknown.is_some() =>
        {
            return OutcomeDigest::unknown(&why.to_string());
        }
        KilnUnit::Unknown(_) => UnitVerdict::Unknown,
        other => {
            return OutcomeDigest::unknown(&format!(
                "the front end's verdict on the unit is {other:?}"
            ));
        }
    };
    if before.scheme != after.scheme || before.config != after.config {
        return OutcomeDigest::unknown(
            "the front end ran with other settings for the source than for the image",
        );
    }
    let (mut live, mut not_live) = (RowCounts::default(), RowCounts::default());
    let mut reasons = BTreeMap::<String, u64>::new();
    // The list has an end, and a difference says more than what is not known.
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
        if list.len() < LISTED_MAX {
            list.push(row(pair, (kind, verdict, components, reason), before, after));
        }
    }
    rows.append(&mut later);
    rows.truncate(LISTED_MAX);
    // The unit is judged by its rows and by what it has beside them.
    // Kiln compares the order only for equal unit items. Its sequence guard
    // can settle order without consulting effects. Label the parts for the log.
    let describe = |part: &str, b, a| match (b, a) {
        (RowState::Digest(b), RowState::Digest(a)) if b == a => String::new(),
        (RowState::Digest(_), RowState::Digest(_)) => format!("{part}: different"),
        (RowState::Unknown(why), _) => format!("{part}: source: {why}"),
        (_, RowState::Unknown(why)) => format!("{part}: image: {why}"),
        states => format!("{part}: {states:?}"),
    };
    let mut unknown = matches!(said.init_order, KilnVerdict::Unknown(..))
        || before.unit.unknown().is_some()
        || after.unit.unknown().is_some();
    let mut beside = describe("unit (items that no row has)", before.unit, after.unit);
    if beside.is_empty() {
        let seq = describe("order.sequence", before.order.sequence, after.order.sequence);
        if !seq.is_empty() {
            unknown |=
                before.order.effects.unknown().is_some() || after.order.effects.unknown().is_some();
            let effects = describe("order.effects", before.order.effects, after.order.effects);
            if !effects.is_empty() {
                beside = format!("{seq}; {effects}");
            }
        }
    }
    // Compared apart from them, and the front end's verdict on the unit has it.
    let order = match said.init_order {
        KilnVerdict::Equal => String::new(),
        KilnVerdict::Different => {
            "init_order: the unit starts its variables in another order, or other ones".to_owned()
        }
        KilnVerdict::Unknown(_, why) => {
            format!("init_order: {why}")
        }
        other => format!("init_order: {other:?}"),
    };
    let beside: Vec<_> = [beside, order].into_iter().filter(|why| !why.is_empty()).collect();
    let beside = beside.join("; ");
    if unknown && unit == UnitVerdict::Different {
        // An unknown state cannot accompany rows marked different in the shard.
        return OutcomeDigest::unknown(&beside);
    }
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
        KilnVerdict::Unknown(_, why) => open(&why.to_string()),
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
