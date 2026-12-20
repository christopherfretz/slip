//! Forced proposals (WP-277): a measurement switch, off by default.
//!
//! With `SLIP_FORCE_PROPOSE=1` the planner stops deciding by advance proof
//! where it already holds a candidate: a refused written name whose spelling
//! was computed is written with it, a cut or wrap whose closing rule failed
//! is written as proposed, and neither pins. Only what the post-image judge,
//! verify, the compiler or the tests refute is pinned. A site with no
//! candidate refuses as without the switch: that is the floor forcing
//! cannot move.
//!
//! `SLIP_FORCE_REFUTED` names a file of refuted sites, one per line:
//! `<absolute path>\t<lo>\t<hi>` (a pre-image byte range; `lo == hi` for an
//! insertion). A listed site is planned as without the switch, with its
//! refusal and its pins. `SLIP_FORCE_REPIN_ROUNDS=N` bounds the re-plans
//! after the first round (the judge's and verify's pins, the publication
//! gate's repairs; as without the switch when unset): once spent, the round's
//! image publishes as judged. `0` gives the forced image of one round.
//! `SLIP_FORCE_ERROR_LIMIT=N` runs every post-image parse with
//! `-ferror-limit=N` (`0`: no limit); unset, the command's own limit holds.
//!
//! Every forced site carries a report `forced <class>` at its range, so the
//! accepted edit set says which sites it holds by force.
//!
//! The undo ladder: a forced site the publication gate refutes steps down,
//! per site (its path and range), for every reader of the site. A
//! [`Rung::Keep`] site keeps its reference as written and pins nothing; a
//! [`Rung::Refuse`] site is planned as without the switch, with its refusal
//! and its pins (a `SLIP_FORCE_REFUTED` site starts there). The run sets the
//! ladder before each round's plan ([`set_ladder`]): in its own process, and
//! in each map worker from the file `--migrate-force-ladder` names
//! ([`ladder_text`], [`parse_ladder`]). A run whose every forced site is at
//! [`Rung::Refuse`] plans as without the switch.
//!
//! `SLIP_E1=1` (WP-277 E1, a probe switch, off by default; it implies
//! forced proposals) plans one pass by physical closure only: the stay set
//! has no S4 rule, no kind 35 tie and no pin a reference site's refusal
//! offered ([`e1`]). A reference site the planner declines, or the judge
//! refutes, takes rung 0 (keeps its bytes) and pins nothing; a site refuted
//! at rung 0 pins its subject (its [`SUBJECT`] reports); at most
//! [`E1_JUDGE_ROUNDS`] judge rounds run.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::{OnceLock, PoisonError, RwLock};

/// The switch.
pub const ENV: &str = "SLIP_FORCE_PROPOSE";
/// WP-277 E1: one pass by physical closure, references at rung 0 on a
/// refusal or a refutation (implies [`ENV`]).
pub const E1_ENV: &str = "SLIP_E1";
/// WP-277 E1: the judge rounds a run takes at most, by default.
pub const E1_JUDGE_ROUNDS: u64 = 3;
/// WP-277 E1: overrides [`E1_JUDGE_ROUNDS`] (a count from 1; tests).
pub const E1_JUDGE_ROUNDS_ENV: &str = "SLIP_E1_JUDGE_ROUNDS";
/// WP-277 E1: the prefix of a rung-0 site's subject report: the subject's
/// hex digest follows. One report per subject, at the site's range.
pub const SUBJECT: &[u8] = b"rung0_subject ";
/// WP-277 E1: the claim note of a refusal the block planner makes (an
/// opening, a wrap, a cut: a unit's placement, never a reference site's).
/// It keeps its pins (the unit repair) whatever its reason: a macro-written
/// opening's `macro_body` refusal is one. Sorts before any other note, so a
/// joined claim keeps it.
pub const UNIT_NOTE: &[u8] = b"!e1_unit";
/// WP-277 E1: the prefix of a declined reference site's report, naming the
/// planner's decline class (a refusal's reason, with its code where it has
/// one: `spell_rejected:<code>`): the class its rung-0 site is counted by.
pub const DECLINE: &[u8] = b"rung0_decline ";
/// The refuted sites' file.
pub const REFUTED_ENV: &str = "SLIP_FORCE_REFUTED";
/// The bound on the re-plans after the first round.
pub const REPIN_ROUNDS_ENV: &str = "SLIP_FORCE_REPIN_ROUNDS";
/// The error limit of a forced run's post-image parses.
pub const ERROR_LIMIT_ENV: &str = "SLIP_FORCE_ERROR_LIMIT";
/// The prefix of a forced site's report.
pub const NOTE: &[u8] = b"forced ";
/// The prefix of the report, at a using-declaration's site, of a name RQ-24
/// declined through it (`shadow_declined`): the name's `<path>\t<lo>\t<hi>`
/// follows. Written only under the switch, for the run's count of the names
/// whose using-declaration's refusal was forced.
pub const SHADOW_USING: &[u8] = b"shadow_using ";

fn switch_on(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty() && v != "0")
}

/// Whether forced proposals are on (`SLIP_FORCE_PROPOSE` or `SLIP_E1` set
/// and not `0`).
pub fn propose() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| switch_on(ENV) || e1())
}

/// Whether WP-277 E1 is on (`SLIP_E1` set and not `0`).
pub fn e1() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| switch_on(E1_ENV))
}

/// WP-277 E1: the judge rounds a run takes at most: `SLIP_E1_JUDGE_ROUNDS`
/// when it is a count from 1, else [`E1_JUDGE_ROUNDS`].
pub fn e1_judge_rounds() -> u64 {
    static CAP: OnceLock<u64> = OnceLock::new();
    *CAP.get_or_init(|| {
        std::env::var(E1_JUDGE_ROUNDS_ENV)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(E1_JUDGE_ROUNDS)
    })
}

/// WP-277 E1: the site refusals that are a unit's (an opening, a block or
/// a declaration the plan cannot write or split), not a reference site's.
/// A unit's refusal keeps its pins (the unit repair, design 3.4); a
/// reference site's takes rung 0 and pins nothing.
pub const UNIT_REFUSALS: [crate::edits::Reason; 7] = {
    use crate::edits::Reason;
    [
        Reason::StayNotHonoured,
        Reason::LinkageIdentity,
        Reason::IncludeSplit,
        Reason::NestedOpening,
        Reason::UnkeyedUnit,
        Reason::InlineMismatch,
        Reason::ToAmbiguous,
    ]
};

/// WP-277 E1: whether a site refusal of `reason` is a unit's
/// ([`UNIT_REFUSALS`]).
pub fn unit_refusal(reason: crate::edits::Reason) -> bool {
    UNIT_REFUSALS.contains(&reason)
}

/// WP-277 E1: whether `class` (a refusal class's name) is a unit
/// refusal's ([`UNIT_REFUSALS`]).
pub fn unit_refusal_class(class: &str) -> bool {
    UNIT_REFUSALS.iter().any(|reason| reason.name() == class)
}

/// WP-277 E1: the report of a declined reference site's `class`.
pub fn decline_note(class: &str) -> Vec<u8> {
    let mut out = DECLINE.to_vec();
    out.extend_from_slice(class.as_bytes());
    out
}

/// WP-277 E1: the decline class of a report, if `message` is one.
pub fn decline_of(message: &[u8]) -> Option<&str> {
    std::str::from_utf8(message.strip_prefix(DECLINE)?).ok()
}

/// WP-277 E1: the report of a rung-0 site's subject `key`.
pub fn subject_note(key: &crate::Digest) -> Vec<u8> {
    let mut out = SUBJECT.to_vec();
    out.extend_from_slice(key.to_string().as_bytes());
    out
}

/// WP-277 E1: the subject of a rung-0 site's report, if `message` is one.
pub fn subject_of(message: &[u8]) -> Option<crate::Digest> {
    crate::Digest::from_hex(std::str::from_utf8(message.strip_prefix(SUBJECT)?).ok()?)
}

/// The report of a site forced past a refusal of `class`.
pub fn note(class: &str) -> Vec<u8> {
    let mut out = NOTE.to_vec();
    out.extend_from_slice(class.as_bytes());
    out
}

/// The class of a forced site's report, if `message` is one.
pub fn class_of(message: &[u8]) -> Option<&str> {
    std::str::from_utf8(message.strip_prefix(NOTE)?).ok()
}

/// The re-plans after the first round a forced run may take.
pub fn repin_rounds() -> Option<u64> {
    if !propose() {
        return None;
    }
    std::env::var(REPIN_ROUNDS_ENV).ok().and_then(|v| v.trim().parse().ok())
}

/// The error limit a forced run's post-image parses run with
/// (`SLIP_FORCE_ERROR_LIMIT=N`: `-ferror-limit=N`, `0` for none), else the
/// command's own (unset). Off without the switch.
///
/// # Panics
///
/// When the variable is set and is not a number: a measurement switch's
/// setup error.
pub fn error_limit() -> Option<u64> {
    static LIMIT: OnceLock<Option<u64>> = OnceLock::new();
    if !propose() {
        return None;
    }
    *LIMIT.get_or_init(|| {
        let value = std::env::var(ERROR_LIMIT_ENV).ok().filter(|v| !v.is_empty())?;
        let limit = value.trim().parse();
        Some(limit.unwrap_or_else(|_| panic!("{ERROR_LIMIT_ENV}={value}: not a number")))
    })
}

type Sites = BTreeMap<Vec<u8>, BTreeSet<(u64, u64)>>;

fn refuted_sites() -> &'static Sites {
    static SITES: OnceLock<Sites> = OnceLock::new();
    SITES.get_or_init(|| {
        let mut out = Sites::new();
        let Some(path) = std::env::var_os(REFUTED_ENV) else { return out };
        // A measurement switch: an unreadable or malformed file is a setup
        // error the operator must see, not a silent empty list.
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{REFUTED_ENV} {}: {e}", path.to_string_lossy()));
        for (i, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let parsed = match (fields.next(), fields.next(), fields.next(), fields.next()) {
                (Some(file), Some(lo), Some(hi), None) => {
                    lo.parse::<u64>().ok().zip(hi.parse::<u64>().ok()).map(|r| (file, r))
                }
                _ => None,
            };
            let Some((file, (lo, hi))) = parsed.filter(|(_, (lo, hi))| lo <= hi) else {
                panic!(
                    "{REFUTED_ENV} {}: line {}: not <path>\\t<lo>\\t<hi>",
                    path.to_string_lossy(),
                    i + 1
                );
            };
            out.entry(file.as_bytes().to_vec()).or_default().insert((lo, hi));
        }
        out
    })
}

/// A forced site's step on the undo ladder.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Rung {
    /// Step 0: written as forced, pinning nothing.
    Forced = 0,
    /// Step 1: the reference kept as written, pinning nothing.
    Keep = 1,
    /// Step 2: planned as without the switch, with its refusal and pins.
    Refuse = 2,
    /// Stepped back (WP-277 (5)): a site whose refusal offered no pin keeps
    /// its bytes whatever its claims, pinning nothing and forcing nothing,
    /// so the rest of the set can publish and be judged. Only the run sets
    /// it, at a stop for want of a pin; nothing steps it further.
    Back = 3,
}

impl Rung {
    /// The rung's step number (`0`, `1`, `2`, `3`).
    pub fn step(self) -> u8 {
        self as u8
    }

    fn from_step(step: u64) -> Option<Rung> {
        match step {
            0 => Some(Rung::Forced),
            1 => Some(Rung::Keep),
            2 => Some(Rung::Refuse),
            3 => Some(Rung::Back),
            _ => None,
        }
    }
}

/// The ladder: by path, by `(lo, hi)`, each site's rung past
/// [`Rung::Forced`] (a site not listed is forced).
pub type Ladder = BTreeMap<Vec<u8>, BTreeMap<(u64, u64), Rung>>;

static LADDER: RwLock<Ladder> = RwLock::new(BTreeMap::new());

/// Sets the run's ladder for this process (each round, before it plans).
pub fn set_ladder(ladder: Ladder) {
    *LADDER.write().unwrap_or_else(PoisonError::into_inner) = ladder;
}

/// The ladder as a file: one site per line, `<path>\t<lo>\t<hi>\t<step>`.
pub fn ladder_text(ladder: &Ladder) -> String {
    let mut out = String::new();
    for (path, sites) in ladder {
        let path = String::from_utf8_lossy(path);
        for ((lo, hi), rung) in sites {
            let _ = writeln!(out, "{path}\t{lo}\t{hi}\t{}", rung.step());
        }
    }
    out
}

/// Reads [`ladder_text`]'s form.
///
/// # Errors
///
/// A line that is not `<path>\t<lo>\t<hi>\t<step>` with `lo <= hi` and a
/// step of `0` to `3`.
pub fn parse_ladder(text: &str) -> Result<Ladder, String> {
    let mut out = Ladder::new();
    for (i, line) in text.lines().enumerate() {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let parsed = match fields.as_slice() {
            [path, lo, hi, step] => lo
                .parse::<u64>()
                .ok()
                .zip(hi.parse::<u64>().ok())
                .zip(step.parse::<u64>().ok().and_then(Rung::from_step))
                .filter(|((lo, hi), _)| lo <= hi)
                .map(|(range, rung)| (*path, range, rung)),
            _ => None,
        };
        let Some((path, range, rung)) = parsed else {
            return Err(format!("line {}: not <path>\\t<lo>\\t<hi>\\t<step>", i + 1));
        };
        out.entry(path.as_bytes().to_vec()).or_default().insert(range, rung);
    }
    Ok(out)
}

/// The rung of `[lo, hi)` of the file at `path`: [`Rung::Refuse`] when the
/// switch is off, else its rung on the run's ladder, at least
/// [`Rung::Refuse`] for a site `SLIP_FORCE_REFUTED` lists (such a site
/// starts at its own refusal and may still step back).
pub fn rung(path: &[u8], lo: u64, hi: u64) -> Rung {
    if !propose() {
        return Rung::Refuse;
    }
    let ladder = LADDER.read().unwrap_or_else(PoisonError::into_inner);
    let on_ladder = ladder.get(path).and_then(|s| s.get(&(lo, hi))).copied();
    let rung = on_ladder.unwrap_or(Rung::Forced);
    if refuted_sites().get(path).is_some_and(|s| s.contains(&(lo, hi))) {
        rung.max(Rung::Refuse)
    } else {
        rung
    }
}

/// Whether forcing applies at `[lo, hi)` of the file at `path`: the switch
/// is on and the site is at [`Rung::Forced`].
pub fn forces(path: &[u8], lo: u64, hi: u64) -> bool {
    rung(path, lo, hi) == Rung::Forced
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A forced site's report names its class, and nothing else is one.
    #[test]
    fn notes_round_trip() {
        assert_eq!(
            class_of(&note("spell_rejected:admit_names_other")),
            Some("spell_rejected:admit_names_other")
        );
        assert_eq!(class_of(b"stringized x"), None);
    }

    /// WP-277 E1: a rung-0 site's subject report round-trips, and a forced
    /// note is not one.
    #[test]
    fn wp277_e1_subject_notes_round_trip() {
        let key = crate::Digest([0xab; 32]);
        assert_eq!(subject_of(&subject_note(&key)), Some(key));
        assert_eq!(subject_of(&note("spell_rejected")), None);
        assert_eq!(class_of(&subject_note(&key)), None);
        assert_eq!(decline_of(&decline_note("spell_rejected:x")), Some("spell_rejected:x"));
        assert_eq!(decline_of(&note("spell_rejected")), None);
        assert_eq!(class_of(&decline_note("spell_rejected")), None);
    }

    /// WP-277 E1: the unit refusals keep their pins; a reference site's
    /// refusal classes are not among them.
    #[test]
    fn wp277_e1_unit_refusals_are_the_openings_and_declarations() {
        use crate::edits::Reason;
        for reason in [Reason::StayNotHonoured, Reason::LinkageIdentity, Reason::IncludeSplit] {
            assert!(unit_refusal(reason), "{}", reason.name());
            assert!(unit_refusal_class(reason.name()), "{}", reason.name());
        }
        assert!(!unit_refusal_class("spell_rejected:a"));
        for reason in [
            Reason::SpellRejected,
            Reason::ShadowDeclined,
            Reason::TagDeclares,
            Reason::FoundSplit,
            Reason::InlineView,
            Reason::MacroBody,
        ] {
            assert!(!unit_refusal(reason), "{}", reason.name());
        }
    }

    /// The ladder's file form round-trips, and a malformed line is refused.
    #[test]
    fn wp277_ladder_round_trips() {
        let ladder = Ladder::from([
            (b"/s/a.h".to_vec(), BTreeMap::from([((4, 9), Rung::Keep), ((12, 12), Rung::Refuse)])),
            (b"/s/b.cc".to_vec(), BTreeMap::from([((0, 3), Rung::Forced), ((5, 8), Rung::Back)])),
        ]);
        let text = ladder_text(&ladder);
        assert_eq!(
            text,
            "/s/a.h\t4\t9\t1\n/s/a.h\t12\t12\t2\n/s/b.cc\t0\t3\t0\n/s/b.cc\t5\t8\t3\n"
        );
        assert_eq!(parse_ladder(&text).unwrap(), ladder);
        assert!(parse_ladder("/s/a.h\t9\t4\t1\n").is_err());
        assert!(parse_ladder("/s/a.h\t4\t9\t4\n").is_err());
        assert!(parse_ladder("/s/a.h\t4\t9\n").is_err());
    }
}
