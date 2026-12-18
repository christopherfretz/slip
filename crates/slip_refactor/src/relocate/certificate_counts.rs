//! Counters of Kiln's answers to WP-258's two macro certificates, so a run shows
//! whether its replacement-list sites reach them at all.
//!
//! `m4.renamed_header.*` counts the root-name tokens in replacement lists that a
//! unit delivers as a root opening, each one asked for a whole-root rename of its
//! header ([`RequalSession::header_site`] and the renamed headers).
//! `m4.macro_cert.*` counts the declarative replacement-list landings the
//! requalifier would edit, each one asked for a placement certificate of its root
//! qualifier (`placement_certificate`).
//! `m4.using_cert.*` counts the checked using-declarators written in a
//! replacement list that the requalifier would respell, each one asked for the
//! placement certificate of its body site and for its landings
//! (`checked_using_spelling`).
//!
//! For each family, `attempt` is the number of candidates, and each candidate
//! gets exactly one answer: `certified`, `refused.<reason>` (Kiln refused, under
//! its reason), or `unknown.<why>` (the question could not be asked, or Kiln's
//! answer does not name the candidate). `asked` counts the candidates that
//! reached Kiln's certificate query.
//!
//! [`RequalSession::header_site`]: slip_kiln::kiln::requal::RequalSession::header_site

use std::collections::BTreeMap;

use slip_kiln::kiln::requal::RequalReason;

/// The `m4.renamed_header` family (Rule H's header rename).
pub(crate) const RENAMED_HEADER: &str = "m4.renamed_header";
/// The `m4.macro_cert` family (a declarator's root qualifier in a body).
pub(crate) const MACRO_CERT: &str = "m4.macro_cert";
/// The `m4.using_cert` family (a checked using-declarator in a body).
pub(crate) const USING_CERT: &str = "m4.using_cert";
/// The `m4.using_cert_rooted` family (rule 3's rooted spelling of a checked
/// using-declarator in a body, asked after its own spelling).
pub(crate) const USING_CERT_ROOTED: &str = "m4.using_cert_rooted";

/// Why a candidate was not certified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Miss {
    /// Kiln refused, for this reason.
    Refused(RequalReason),
    /// No usable answer: the question was not asked, or the answer does not
    /// name the candidate.
    Unknown(&'static str),
    /// Not asked: the unit has no plan session, for this reason
    /// (`unknown.no_session.<why>`).
    NoSession(&'static str),
    /// Not asked: Kiln refused the unit's plan session, for this reason
    /// (`unknown.session_refused.<reason>`).
    SessionRefused(RequalReason),
}

impl From<RequalReason> for Miss {
    fn from(reason: RequalReason) -> Self {
        Self::Refused(reason)
    }
}

/// Counts one candidate of `family`: its attempt, whether Kiln was `asked`, and
/// its answer.
pub(crate) fn record<T>(
    counts: &mut BTreeMap<String, u64>,
    family: &str,
    asked: bool,
    answer: &Result<T, Miss>,
) {
    let mut bump = |name: &str| *counts.entry(format!("{family}.{name}")).or_default() += 1;
    bump("attempt");
    if asked {
        bump("asked");
    }
    match answer {
        Ok(_) => bump("certified"),
        Err(Miss::Refused(reason)) => bump(&format!("refused.{}", reason_name(*reason))),
        Err(Miss::Unknown(why)) => bump(&format!("unknown.{why}")),
        Err(Miss::NoSession(why)) => bump(&format!("unknown.no_session.{why}")),
        Err(Miss::SessionRefused(reason)) => {
            bump(&format!("unknown.session_refused.{}", reason_name(*reason)));
        }
    }
}

/// Kiln's refusal as a counter word: `Landing(MacroRedefined)` is
/// `landing.macro_redefined`, `QualifierIsMacro(..)` is `qualifier_is_macro`.
pub(crate) fn reason_name(reason: RequalReason) -> String {
    match reason {
        RequalReason::Landing(landing) => format!("landing.{}", snake(&format!("{landing:?}"))),
        other => {
            let debug = format!("{other:?}");
            snake(debug.split('(').next().unwrap_or(&debug))
        }
    }
}

/// `MacroRedefined` is `macro_redefined`.
fn snake(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::requal::LandingReason;

    use super::*;

    #[test]
    fn reasons_are_counter_words() {
        assert_eq!(
            reason_name(RequalReason::Landing(LandingReason::MacroRedefined)),
            "landing.macro_redefined"
        );
        assert_eq!(reason_name(RequalReason::UnsupportedForm), "unsupported_form");
    }

    #[test]
    fn each_attempt_has_one_answer() {
        let mut counts = BTreeMap::new();
        record::<()>(&mut counts, MACRO_CERT, true, &Ok(()));
        record::<()>(&mut counts, MACRO_CERT, true, &Err(RequalReason::UnsupportedForm.into()));
        record::<()>(&mut counts, MACRO_CERT, false, &Err(Miss::Unknown("no_path")));
        record::<()>(&mut counts, MACRO_CERT, false, &Err(Miss::NoSession("refuse_visibility")));
        let refused = Miss::SessionRefused(RequalReason::NoEvidence);
        record::<()>(&mut counts, MACRO_CERT, false, &Err(refused));
        let got: Vec<_> = counts.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(
            got,
            [
                ("m4.macro_cert.asked", 2),
                ("m4.macro_cert.attempt", 5),
                ("m4.macro_cert.certified", 1),
                ("m4.macro_cert.refused.unsupported_form", 1),
                ("m4.macro_cert.unknown.no_path", 1),
                ("m4.macro_cert.unknown.no_session.refuse_visibility", 1),
                ("m4.macro_cert.unknown.session_refused.no_evidence", 1),
            ]
        );
    }
}
