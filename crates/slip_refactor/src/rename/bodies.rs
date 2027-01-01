//! A reference written in a macro's replacement list (tier 2;
//! `spec/edits.md` §9.3, `spec/landed/edits/WP-1103.md`).
//!
//! Its bytes are edited under the proof the migration uses for the same text
//! (`relocate::requalify::bodies`, `spec/landed/migrate/WP-373.md` §3): the
//! front end's record of what became of the body token, in every expansion of
//! every definition read from those bytes, shows that each copy the parser
//! received is a reference this observer replaces there, and that no copy was
//! pasted, invoked, read by a directive or only stringized. One cause against
//! it refuses the site. Other observers are reduce's to join: one that reads
//! another entity there claims a `keep`, and the site is `contested`.
//!
//! A declaration's own name in a replacement list is no reference and stays
//! refused ([`Claims::replace_declared`]).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use slip_kiln::kiln::source::{FileId, Loc, Span};
use slip_kiln::sites::{Located, Reason, Sites};
use slip_kiln::{Unit, ranges};
use slip_model::edits::{KeyId, Stance, tiers};

use super::claims::{Claims, Derivation, Written};
use crate::relocate::requalify::bodies::{self, Cause};
use crate::relocate::requalify::rows::BodyKey;

/// The bytes of a body token: its file and range there.
type At = (FileId, u64, u64);

/// The derivation of stance `stance` at the replacement-list bytes of the
/// name token `name`; `None` when they may not be edited (a read-only file,
/// the command line, a file the front end recoded, another spelling).
/// [`Claims::prove_bodies`] adds the `#define` it lies in.
pub(super) fn derivation(
    sites: &Sites<'_, '_>,
    name: Span,
    old: &[u8],
    stance: Stance,
    written: Option<Written>,
    subjects: &[KeyId],
) -> Option<Derivation> {
    let (file, lo, hi) = sites.body_token(name, old)?;
    Some(Derivation {
        at: Some((file, u64::from(lo), u64::from(hi))),
        stance,
        written,
        subjects: subjects.iter().copied().collect(),
        reason: slip_model::edits::Reason::None,
        tier: tiers::T2,
        macro_site: None,
    })
}

/// One site: its definitions, and where the parser received the names
/// replaced there. `keys` is `Err` when the front end does not say in which
/// definition one of them is written.
struct Body {
    keys: Result<BTreeSet<BodyKey>, Cause>,
    received: HashSet<Loc>,
}

impl Claims {
    /// [`Claims::replace`] for the name a declaration declares: one written in
    /// a macro's body is refused, whatever its expansions are.
    pub fn replace_declared(
        &mut self,
        sites: &Sites<'_, '_>,
        name: Span,
        subjects: &[KeyId],
        written: Written,
    ) {
        match sites.name_token(name, &self.old) {
            Located::Refused { reason: reason @ Reason::MacroBody, .. } => {
                self.refuse(sites, name, subjects, reason.wire());
            }
            _ => self.replace(sites, name, subjects, written),
        }
    }

    /// Checks each site in a macro's body that this observer replaces, and
    /// refuses one the record does not prove, with every cause in its notes.
    /// To be called once, when every claim is made.
    pub fn prove_bodies(&mut self, unit: &Unit<'_>) {
        let mut found: BTreeMap<At, Body> = BTreeMap::new();
        for (&(lo, hi, stance), d) in &mut self.derivations {
            let (Some(at), tiers::T2, Stance::Replace | Stance::Keep) = (d.at, d.tier, stance)
            else {
                continue;
            };
            let name = Span::new(Loc::from_raw(lo), Loc::from_raw(hi));
            let body = ranges::body_range(unit, name);
            d.macro_site = body.and_then(|b| bodies::define_site(unit, b.def, at.0));
            if stance == Stance::Keep {
                continue;
            }
            let site = found
                .entry(at)
                .or_insert_with(|| Body { keys: Ok(BTreeSet::new()), received: HashSet::new() });
            site.received.insert(name.lo);
            match (body, &mut site.keys) {
                (Some(b), Ok(keys)) => {
                    keys.insert(BodyKey { def: b.def, toks: b.toks });
                }
                (None, keys) => *keys = Err(Cause::RecordGap),
                (Some(_), Err(_)) => {}
            }
        }
        for (at, site) in found {
            let causes = match site.keys.and_then(|keys| bodies::site_fates(unit, &keys)) {
                Ok(tokens) => bodies::judge(&tokens, &site.received).causes,
                Err(cause) => BTreeSet::from([cause]),
            };
            if let Some(first) = causes.first() {
                self.refuse_body(at, first.reason());
                let notes = causes.iter().map(|c| format!("cause {}", c.name()).into_bytes());
                self.body_notes.insert(at, notes.collect());
            }
        }
    }

    /// Every `replace` at the body bytes `at` becomes a `refuse` for `reason`.
    fn refuse_body(&mut self, at: At, reason: slip_model::edits::Reason) {
        let here = |d: &Derivation| d.at == Some(at) && d.tier == tiers::T2;
        let refused: Vec<_> = self
            .derivations
            .iter()
            .filter(|(key, d)| key.2 == Stance::Replace && here(d))
            .map(|(&key, _)| key)
            .collect();
        for key in refused {
            if let Some(d) = self.derivations.remove(&key) {
                let name = Span::new(Loc::from_raw(key.0), Loc::from_raw(key.1));
                self.add(name, Derivation { stance: Stance::Refuse, written: None, reason, ..d });
            }
        }
    }
}
