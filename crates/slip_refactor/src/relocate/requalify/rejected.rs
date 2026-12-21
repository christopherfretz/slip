//! The sub-reasons of a `spell_rejected` refusal (WP-404): which branch of the
//! spelling (`spell.rs`) or of the claim pass (`claims.rs`) refused the name.
//!
//! Diagnostic only: a sub-reason changes nothing that is refused. A claim
//! refused `spell_rejected` carries its code as a note at its site
//! ([`SPELL_NOTE`] then the code's [`SpellRejected::name`]), which the run reads
//! from the edit set (`pins-explain.<round>`, `sites_by_reason`).
//!
//! Every emission names its code: the requalifier's refusal is a [`Why`], and a
//! `spell_rejected` [`Why`] is either [`Why::Spell`] or [`Why::Admit`], both with codes.
//! [`Why::reason`] is the one place the `spell_rejected` reason is written in the
//! requalifier; a test reads the module's sources for any other.

use slip_kiln::kiln::ast::NsViewError;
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

/// WP-520. Preserve the typed cause of an admission failure through the claim
/// pass. Only the cause name goes in the shard, never a unit-local declaration
/// index or location. Each new Kiln error needs an explicit, stable name.
macro_rules! admit_causes {
    ($($variant:ident $(($field:tt))? $({$rest:tt})? => $name:literal,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum AdmitCause {
            /// The counterfactual cuts an opening of the re-homed child.
            NonPlainChildOpening,
            $($variant,)*
        }

        impl From<NsViewError> for AdmitCause {
            fn from(error: NsViewError) -> Self {
                match error {
                    $(NsViewError::$variant $(($field))? $({$rest})? => Self::$variant,)*
                }
            }
        }

        impl AdmitCause {
            pub(super) const fn name(self) -> &'static str {
                match self {
                    Self::NonPlainChildOpening => "non_plain_child_opening",
                    $(Self::$variant => $name,)*
                }
            }
        }
    };
}

admit_causes! {
    Unanswerable(_) => "unanswerable",
    NotPlainText(_) => "not_plain_text",
    NoSuchDecl(_) => "no_such_decl",
    NoSuchNewNs(_) => "no_such_new_ns",
    NotANamespace(_) => "not_a_namespace",
    RehomeNotNamespace(_) => "rehome_not_namespace",
    InvalidRename(_) => "invalid_rename",
    OverlappingRename(_) => "overlapping_rename",
    MacroNamespaceName { .. } => "macro_namespace_name",
    SharedMacroToken { .. } => "shared_macro_token",
    MacroOperatorOrDirective(_) => "macro_operator_or_directive",
    ImportedOrPchNamespace(_) => "imported_or_pch_namespace",
    RenameComposedWithEdit => "rename_composed_with_edit",
    NamespaceInAddRemove(_) => "namespace_in_add_remove",
    NotAMember { .. } => "not_a_member",
    ParentCycle(_) => "parent_cycle",
    MacroStateDiffers(_) => "macro_state_differs",
    MacroStateUnknown => "macro_state_unknown",
    InlineNamespaceCollision(_) => "inline_namespace_collision",
    SplitRedeclaration(_) => "split_redeclaration",
    PositionBuiltin => "position_builtin",
    InvalidAddedDirective(_) => "invalid_added_directive",
    InvalidDirectivePairs(_) => "invalid_directive_pairs",
    InvalidDirectiveRespelling(_) => "invalid_directive_respelling",
    InvalidSynthetic(_) => "invalid_synthetic",
    Forwarder(_) => "forwarder",
    UsingNamesNothing(_) => "using_names_nothing",
    LayoutNotRecorded => "layout_not_recorded",
}

/// A refusal of the requalifier: `spell_rejected` with its code, or any other
/// reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Spell(SpellRejected),
    /// An `admit_image_lookup_failed` refusal with its Kiln cause.
    Admit(AdmitCause),
    Other(Reason),
}

impl Why {
    /// Stable shard code for the final admitting query's Kiln error.
    pub(super) const fn admit_cause(self) -> Option<&'static str> {
        match self {
            Self::Admit(cause) => Some(cause.name()),
            _ => None,
        }
    }

    /// Only the three lookup refusals in WP-259 supply no answer about
    /// the written image. Structural failures keep their ordinary treatment.
    pub(super) const fn is_admit_lookup_refused(self) -> bool {
        matches!(
            self,
            Self::Admit(
                AdmitCause::NonPlainChildOpening
                    | AdmitCause::PositionBuiltin
                    | AdmitCause::Unanswerable
            )
        )
    }

    /// The refusal's reason (`spec/edits.md` §2.3).
    pub const fn reason(self) -> Reason {
        match self {
            Why::Spell(_) | Why::Admit(_) => Reason::SpellRejected,
            Why::Other(r) => r,
        }
    }

    /// The `spell_rejected` code, if the refusal is one.
    pub const fn spell(self) -> Option<SpellRejected> {
        match self {
            Why::Spell(s) => Some(s),
            Why::Admit(_) => Some(SpellRejected::AdmitImageLookupFailed),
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
    /// class carries a [`Why::spell`] code.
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
