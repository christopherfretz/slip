//! The sub-reasons of a `spell_rejected` refusal (WP-404): which branch of the
//! spelling (`spell.rs`) or of the claim pass (`claims.rs`) refused the name.
//!
//! Diagnostic only: a sub-reason changes nothing that is refused. A claim
//! refused `spell_rejected` carries its code as a note at its site
//! ([`SPELL_NOTE`] then the code's [`SpellRejected::name`]), which the run reads
//! from the edit set (`pins-explain.<round>`, `sites_by_reason`).
//!
//! Every emission names its code: the requalifier's refusal is a [`Why`], and a
//! `spell_rejected` [`Why`] is built only as [`Why::Spell`], which holds a code.
//! [`Why::reason`] is the one place `Reason::SpellRejected` is written in the
//! requalifier; a test reads the module's sources for any other.

use slip_kiln::kiln::requal::RequalReason;
use slip_model::edits::Reason;

/// The prefix of the note a `spell_rejected` refusal carries at its site,
/// followed by its [`SpellRejected::name`].
pub const SPELL_NOTE: &str = "spell_rejected: ";

macro_rules! codes {
    ($($(#[$doc:meta])* $v:ident = $name:literal,)*) => {
        /// Why a name is refused `spell_rejected`: one code per branch or
        /// condition (WP-404). Names are stable; a new condition takes a new code.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum SpellRejected {
            $($(#[$doc])* $v,)*
        }

        impl SpellRejected {
            /// Every code, in declaration order.
            pub const ALL: &'static [SpellRejected] = &[$(SpellRejected::$v,)*];

            /// The code's stable name (`specifier_qualifier`, …).
            pub const fn name(self) -> &'static str {
                match self {
                    $(SpellRejected::$v => $name,)*
                }
            }
        }
    };
}

codes! {
    // chain()
    /// A component is qualified by a specifier (`decltype(x)::f`, a splice).
    SpecifierQualifier = "specifier_qualifier",
    /// The qualifier chain is deeper than the walk's bound.
    QualifierTooDeep = "qualifier_too_deep",
    // spell()
    /// The pieces would not lex as written where they stand (`spliced`).
    SpliceJoinsTokens = "splice_joins_tokens",
    // pieces_of()
    /// The written chain and the classifier's qualifier sets differ in length.
    QualifierCountMismatch = "qualifier_count_mismatch",
    // in_place_path()
    /// The in-place query needs a one-component `--from` and `--to`.
    InPlaceRuleNotSimple = "in_place_rule_not_simple",
    /// The anchor is no redeclaration.
    InPlaceNotRedecl = "in_place_not_redecl",
    /// The anchor's redeclaration names no declaration.
    InPlaceNoDeclaration = "in_place_no_declaration",
    /// The declaration is not a member of the view's namespace written at file scope.
    InPlaceNotNamespaceMember = "in_place_not_namespace_member",
    /// The world records no in-place openings for the view.
    InPlaceOpeningsUnknown = "in_place_openings_unknown",
    /// The view has no in-place opening.
    InPlaceNoOpenings = "in_place_no_openings",
    /// No requalification session.
    InPlaceNoSession = "in_place_no_session",
    /// `--to` is not UTF-8.
    InPlaceToNotUtf8 = "in_place_to_not_utf8",
    /// Kiln's in-place respelling refuses.
    InPlaceKilnRefused = "in_place_kiln_refused",
    // anchor_piece()
    /// The anchor names no found declaration and no entity.
    AnchorUnnamed = "anchor_unnamed",
    /// The anchor's replacement-list token is not located.
    AnchorBodyTokenUnlocated = "anchor_body_token_unlocated",
    /// The anchor's name token is not located at the site's tier.
    AnchorTokenUnlocated = "anchor_token_unlocated",
    /// The anchor's offset does not fit 32 bits.
    AnchorOffsetOverflow = "anchor_offset_overflow",
    /// The anchor's token is outside the claim site or does not end it.
    AnchorOutsideSite = "anchor_outside_site",
    /// An unqualified anchor does not start the site.
    AnchorNotAtSiteStart = "anchor_not_at_site_start",
    /// A non-identifier anchor is no qualified, selected operator redeclaration.
    OperatorNotQualifiedRedecl = "operator_not_qualified_redecl",
    /// The operator's name has no simple spelling.
    OperatorNoSpelling = "operator_no_spelling",
    /// The operator anchor has no key.
    OperatorUnkeyed = "operator_unkeyed",
    // operator_anchor()
    /// The `operator` keyword's end is unknown.
    OperatorKeywordEndUnknown = "operator_keyword_end_unknown",
    /// The `operator` keyword is not a plain file token.
    OperatorKeywordUnlocated = "operator_keyword_unlocated",
    /// The operator's written range has no file range.
    OperatorRangeUnlocated = "operator_range_unlocated",
    /// The operator's written range does not spell Kiln's name over the site.
    OperatorRangeMismatch = "operator_range_mismatch",
    // only_tokens()
    /// A qualifier component's token has no range.
    QualifierTokenUnlocated = "qualifier_token_unlocated",
    /// A qualifier component's token is outside the site or at another tier.
    QualifierTokenOutsideSite = "qualifier_token_outside_site",
    /// A head site holds no qualifier or does not end at its last one.
    HeadExtentMismatch = "head_extent_mismatch",
    // image_path()
    /// The view's namespace path is unknown.
    ImageViewPathUnknown = "image_view_path_unknown",
    /// Looking the staying view's path up from the translation unit fails.
    ImageLookupFailed = "image_lookup_failed",
    /// The staying view's path names another namespace from the translation unit.
    ImageNamesOther = "image_names_other",
    /// A moving view's path does not start with `--from`.
    MovedViewOutsideFrom = "moved_view_outside_from",
    /// `--to` is not UTF-8.
    MovedToNotUtf8 = "moved_to_not_utf8",
    /// Looking the moving view's image path up fails.
    MovedLookupFailed = "moved_lookup_failed",
    // admit_moved()
    /// Looking a prefix of `--to` up fails.
    AdmitToLookupFailed = "admit_to_lookup_failed",
    /// Too many new namespaces for the counterfactual.
    AdmitNewNsOverflow = "admit_new_ns_overflow",
    /// Under the counterfactual, the image path does not name the view.
    AdmitNamesOther = "admit_names_other",
    // relative()
    /// The leader's namespace path is unknown.
    LeaderViewPathUnknown = "leader_view_path_unknown",
    // reroot()
    /// A qualifier component is an alias or names no one namespace.
    RerootQualifierNotNamespace = "reroot_qualifier_not_namespace",
    /// A qualifier component's namespace path is unknown.
    RerootViewPathUnknown = "reroot_view_path_unknown",
    /// No qualifier component names the root.
    RerootNoRootComponent = "reroot_no_root_component",
    /// The component naming the root is deeper than `--from`.
    RerootRootTooDeep = "reroot_root_too_deep",
    /// A component up to the root is not the previous one's child.
    RerootChainBrokenAbove = "reroot_chain_broken_above",
    /// The rerooted spelling would be empty.
    RerootEmptySpelling = "reroot_empty_spelling",
    /// A component below the root is not the previous one's child.
    RerootChainBrokenBelow = "reroot_chain_broken_below",
    /// A component below the root has an empty path.
    RerootEmptyPath = "reroot_empty_path",
    // claims.rs
    /// A test declined the claim by hand (`write_claims_declining`; no product path).
    DeclinedByHand = "declined_by_hand",
    /// Rule 3's rooted spelling has no target view.
    RootedNoTarget = "rooted_no_target",
    /// Rule 3's rooted spelling came back a certified keep, which writes nothing.
    RootedKeepCertified = "rooted_keep_certified",
    /// A destructor name's companion binding conflicts with the move.
    DestructorConflict = "destructor_conflict",
    // retained.rs: the plan's projection (WP-405) has no Kiln session
    /// Kiln's projection takes a one-component `--from` and `--to`.
    ProjectionRuleNotSimple = "projection_rule_not_simple",
    /// The plan refuses an opening this round, so its partition is unknown.
    ProjectionOpeningsRefused = "projection_openings_refused",
    /// The plan renames no opening of the root in this unit.
    ProjectionNoRenamedOpening = "projection_no_renamed_opening",
    /// The unit has no preprocessing record.
    ProjectionNoPpRecord = "projection_no_pp_record",
    /// The plan respells a namespace alias's target, outside Kiln's projection.
    ProjectionAliasEdit = "projection_alias_edit",
    /// The plan rewrites a using-directive other than by an added pair.
    ProjectionDirectiveEdit = "projection_directive_edit",
}

/// A refusal of the requalifier: `spell_rejected` with its code, `spell_rejected`
/// with Kiln's own reason (WP-405: the projection refused every spelling), or any
/// other reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Spell(SpellRejected),
    Kiln(RequalReason),
    Other(Reason),
}

/// The note name of Kiln's refusal, `kiln_` and the reason in `snake_case`
/// (a landing's reason after it; a macro's symbol is not part of the name).
pub fn kiln_code(reason: RequalReason) -> String {
    let variant = match reason {
        RequalReason::QualifierIsMacro(_) => "QualifierIsMacro".to_owned(),
        RequalReason::Landing(l) => format!("Landing{l:?}"),
        other => format!("{other:?}"),
    };
    let mut out = String::from("kiln_");
    for (i, c) in variant.chars().filter(char::is_ascii_alphanumeric).enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

impl Why {
    /// The refusal's reason (`spec/edits.md` §2.3).
    pub const fn reason(self) -> Reason {
        match self {
            Why::Spell(_) | Why::Kiln(_) => Reason::SpellRejected,
            Why::Other(r) => r,
        }
    }

    /// The `spell_rejected` code, if the refusal is one of Slip's.
    pub const fn spell(self) -> Option<SpellRejected> {
        match self {
            Why::Spell(s) => Some(s),
            Why::Kiln(_) | Why::Other(_) => None,
        }
    }

    /// The note's code of a `spell_rejected` refusal: Slip's code, or Kiln's
    /// reason ([`kiln_code`]).
    pub fn code(self) -> Option<String> {
        match self {
            Why::Spell(s) => Some(s.name().to_owned()),
            Why::Kiln(r) => Some(kiln_code(r)),
            Why::Other(_) => None,
        }
    }
}

impl From<SpellRejected> for Why {
    fn from(s: SpellRejected) -> Self {
        Why::Spell(s)
    }
}

impl From<RequalReason> for Why {
    fn from(r: RequalReason) -> Self {
        Why::Kiln(r)
    }
}

impl From<Reason> for Why {
    /// Any reason but `spell_rejected`, which is built from its code alone.
    fn from(r: Reason) -> Self {
        debug_assert!(r.name() != "spell_rejected", "{r:?}");
        Why::Other(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP-404: the codes' names are distinct and in `snake_case`.
    #[test]
    fn wp404_codes_distinct() {
        let names: std::collections::BTreeSet<&str> =
            SpellRejected::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(names.len(), SpellRejected::ALL.len());
        assert!(names.iter().all(|n| n.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')));
    }

    /// WP-404: no `spell_rejected` emission of the requalifier lacks a code. The
    /// reason is written in one place, [`Why::reason`]; every other refusal of the
    /// class is a [`Why::Spell`] of a code.
    #[test]
    fn wp404_every_spell_rejected_has_a_code() {
        let needle = ["Reason::", "SpellRejected"].concat();
        for (file, text) in [
            ("spell.rs", include_str!("spell.rs")),
            ("claims.rs", include_str!("claims.rs")),
            ("rows.rs", include_str!("rows.rs")),
            ("propose.rs", include_str!("propose.rs")),
            ("retained.rs", include_str!("retained.rs")),
            ("bodies.rs", include_str!("bodies.rs")),
            ("landings.rs", include_str!("landings.rs")),
            ("udir.rs", include_str!("udir.rs")),
            ("world.rs", include_str!("world.rs")),
            ("mod.rs", include_str!("mod.rs")),
        ] {
            assert!(!text.contains(&needle), "{file} writes `{needle}`: use a `Why::Spell` code");
        }
        let own = include_str!("rejected.rs");
        assert_eq!(own.matches(&needle).count(), 1, "rejected.rs: only `Why::reason`");
    }

    #[test]
    fn wp404_why_reason() {
        assert_eq!(Why::Spell(SpellRejected::DestructorConflict).reason().name(), "spell_rejected");
        assert_eq!(Why::from(Reason::InlineView).reason(), Reason::InlineView);
        assert_eq!(Why::from(Reason::InlineView).spell(), None);
        assert_eq!(Why::from(RequalReason::QualifierUnstable).reason().name(), "spell_rejected");
    }

    /// WP-405: Kiln's reason is noted verbatim, in `snake_case`.
    #[test]
    fn wp405_kiln_codes() {
        use slip_kiln::kiln::requal::LandingReason;
        let code = |r| Why::from(r).code().unwrap();
        assert_eq!(code(RequalReason::QualifierUnstable), "kiln_qualifier_unstable");
        assert_eq!(code(RequalReason::NoEvidence), "kiln_no_evidence");
        assert_eq!(
            code(RequalReason::Landing(LandingReason::NoLandingRow)),
            "kiln_landing_no_landing_row"
        );
        assert_eq!(Why::from(Reason::InlineView).code(), None);
    }
}
