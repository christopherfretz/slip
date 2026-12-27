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
//! [`Why::reason`] is the one place the `spell_rejected` reason is written in the
//! requalifier; a test reads the module's sources for any other.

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
    /// Kiln refuses any respelling of the name: a qualifier or destructor name
    /// after `.` or `->` on a type-dependent object, looked up in the object's
    /// class at instantiation (`RequalReason::DependentMemberQualifier`), or one
    /// for which that class is not known to keep the definition's answer in this
    /// unit (`RequalReason::ObjectClassLookup`).
    DependentMemberQualifier = "dependent_member_qualifier",
    /// No requalification session to ask whether the name may be respelled.
    RequalNoSession = "requal_no_session",
    /// Kiln gives the name no owner: what it finds depends on a template
    /// argument (`RequalReason::DependentName`).
    RequalDependentName = "requal_dependent_name",
    /// Kiln gives the name no owner: it finds the name of a class inside that
    /// class or a class derived from it (`RequalReason::InjectedClassName`).
    RequalInjectedClassName = "requal_injected_class_name",
    /// Kiln gives the name no owner: its lookup is unresolved, ambiguous or not
    /// recorded exactly (`RequalReason::NoEvidence`).
    RequalNoEvidence = "requal_no_evidence",
    /// Kiln gives the name no owner: it finds no member of a namespace
    /// (`RequalReason::NotNamespaceMember`).
    RequalNotNamespaceMember = "requal_not_namespace_member",
    /// Kiln gives the name no owner: a friend declaration introduces what it
    /// names (`RequalReason::FriendDeclares`).
    RequalFriendDeclares = "requal_friend_declares",
    /// Kiln gives the name no owner: it is a declarator-id of no namespace
    /// member (`RequalReason::DeclaratorId`).
    RequalDeclaratorId = "requal_declarator_id",
    /// Kiln did not answer for the name: the unit or the session cannot be
    /// asked, or the answer belongs to another query.
    RequalUnanswered = "requal_unanswered",
    // pieces_of()
    /// The written chain and the classifier's qualifier sets differ in length.
    QualifierCountMismatch = "qualifier_count_mismatch",
    /// The checked macro-opening split session is unavailable.
    MacroSplitNoSession = "macro_split_no_session",
    /// The projected query's qualifier count does not fit in `u8`.
    MacroSplitTooDeep = "macro_split_too_deep",
    /// Kiln refused the spelling against the macro-opening split.
    MacroSplitKilnRefused = "macro_split_kiln_refused",
    /// A judge-only spelling has no recorded binding for its obligation.
    JudgeBindingUnkeyed = "judge_binding_unkeyed",
    // in_place_path()
    /// The in-place query needs a one-component `--from` and `--to`.
    InPlaceRuleNotSimple = "in_place_rule_not_simple",
    /// The anchor is no redeclaration. Where the in-place query is the fallback of
    /// a moving view's refused image path, that path's code is kept instead.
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
    /// The anchor's name token is located, but not at the site's tier (or in a
    /// macro where the site is a file's).
    AnchorTokenUnlocated = "anchor_token_unlocated",
    /// Kiln refuses the anchor's name token (a macro body, a pasted token, ...).
    AnchorTokenRefused = "anchor_token_refused",
    /// The anchor's offset does not fit 32 bits.
    AnchorOffsetOverflow = "anchor_offset_overflow",
    /// The anchor's token is outside the claim site or does not end it.
    AnchorOutsideSite = "anchor_outside_site",
    /// An unqualified anchor does not start the site.
    AnchorNotAtSiteStart = "anchor_not_at_site_start",
    /// The anchor's name is no identifier, and the anchor is neither the
    /// using-declarator of an operator or a literal operator
    /// (`using_operator_anchor` takes that) nor a redeclaration or an expression
    /// that names one through a qualified route. The route must be the selected
    /// one, except for a name bound to a definition set.
    OperatorNotQualifiedRedecl = "operator_not_qualified_redecl",
    /// The operator anchor has no key.
    OperatorUnkeyed = "operator_unkeyed",
    // operator_anchor(), using_operator_anchor()
    /// The `operator` keyword's end is unknown.
    OperatorKeywordEndUnknown = "operator_keyword_end_unknown",
    /// The `operator` keyword of a redeclaration or an expression is not located at
    /// the site's tier: as a plain file token for a file's site, as a token of a
    /// macro argument for a macro argument's. No site in a macro body passes.
    OperatorKeywordUnlocated = "operator_keyword_unlocated",
    /// The operator's written range has no file range.
    OperatorRangeUnlocated = "operator_range_unlocated",
    /// The operator's written range and the site disagree: on the file, the tier,
    /// the start (that of the `operator` keyword, inside the site) or the end (the
    /// site's). What the range spells is not compared. Also: the range is not in the
    /// file's text, or the `operator` keyword of a using-declarator is not located
    /// at the site's tier.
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
    /// The staying view's path names no namespace from the translation unit.
    ImageNamesNothing = "image_names_nothing",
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
    /// Under the counterfactual, the image path names another namespace than the
    /// view's (or `--to`).
    AdmitNamesOther = "admit_names_other",
    /// Under the counterfactual, the image path names no namespace.
    AdmitNamesNothing = "admit_names_nothing",
    /// Under the counterfactual, the image path's lookup failed.
    AdmitImageLookupFailed = "admit_image_lookup_failed",
    // relative()
    /// The leader's namespace path is unknown.
    LeaderViewPathUnknown = "leader_view_path_unknown",
    // reroot()
    /// A qualifier component names no one namespace.
    RerootQualifierNotNamespace = "reroot_qualifier_not_namespace",
    /// A qualifier component is a namespace alias.
    RerootQualifierAlias = "reroot_qualifier_alias",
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
}

/// A refusal of the requalifier: `spell_rejected` with its code, or any other
/// reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Spell(SpellRejected),
    Other(Reason),
}

impl Why {
    /// The refusal's reason (`spec/edits.md` §2.3).
    pub const fn reason(self) -> Reason {
        match self {
            Why::Spell(_) => Reason::SpellRejected,
            Why::Other(r) => r,
        }
    }

    /// The `spell_rejected` code, if the refusal is one.
    pub const fn spell(self) -> Option<SpellRejected> {
        match self {
            Why::Spell(s) => Some(s),
            Why::Other(_) => None,
        }
    }
}

impl From<SpellRejected> for Why {
    fn from(s: SpellRejected) -> Self {
        Why::Spell(s)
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
        assert!(
            names.iter().all(|n| n
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'))
        );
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
    }
}
