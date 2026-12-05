//! The DU-1 keep rule (design 232r §3.4; design 09 R2(c) and U1; WP-245): whether a
//! name found through using-directives is kept as written, or requalified.
//!
//! A name is found through the directives D1..Dn of Kiln's path (`udir_path`, Kiln
//! `spec/ast.md` §18.16.4, entry directive first, Dn nominating the namespace that holds
//! what lookup found). It is **kept** iff:
//!
//! 1. every Di under the rule root ends on the side of the name's context (sides are
//!    positional, 232r Rule C: a directive stays iff its text stays; a directive above the
//!    rule root is not relocated and always applies);
//! 2. the referent's post-image namespace is the one Dn nominates post-image, and each
//!    Di+1 is still a member of the namespace Di nominates post-image (the chain holds:
//!    WP-245's reading of condition 2 for a path of more than one link, see below);
//! 3. the first identifier of the name is not in capture(F), the names the post-image
//!    declares that would capture it at the use F.
//!
//! Otherwise it is requalified: **R3** for a qualified name (a [namespace.qual]/2 lookup
//! whose scope holds the directive), **R4** for an unqualified one, and **`Split`**
//! (`operator_split`) where neither can be written (an operator, a name written in a
//! macro body or in a read-only file). A `FailClosed` path (Kiln found a path it could not
//! verify) is never kept and never requalified on its strength: `FailClosed`
//! (`path_fail_closed`, a refusal of its own, as the requalifier's cause of that name). An
//! `Absent` path is not this rule's: `Keep`.
//!
//! The chain condition. 232r §3.4 states condition 2 for Dn alone. For a path of more than
//! one link, Di+1 is found only while it lies in the namespace Di nominates: a link that
//! moves away from its nominator breaks the path even when every Di is on the name's side
//! (Di above the root, nominating a namespace whose copy holding Di+1 moved). The check
//! can only turn a keep into a requalification, never the other way.
//!
//! The function reads only the path's placement, the name's context and the capture set:
//! it replaces nothing in Kiln and calls no lookup. The caller places each directive
//! (its side and namespaces) from Kiln decl extents and its plan.

/// The side of the relocation a piece of text ends on (232r Rule C, positional).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    /// The text stays (in an `AllStayers` root, or a stayer run of a `Mixed` block).
    Stay,
    /// The text moves with its block.
    Move,
}

/// One directive of a path, placed post-image by the caller. `N` names a namespace (or a
/// block scope) post-image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathLink<N> {
    /// The side the directive's text ends on; `None` for a directive above the rule root
    /// (not relocated: it always applies).
    pub side: Option<Side>,
    /// The scope the directive's text is in, post-image.
    pub inhabits_post: N,
    /// The namespace the directive nominates post-image; `None` when the caller cannot
    /// name it (then the name is never kept).
    pub nominates_post: Option<N>,
}

/// A row's path, as Kiln records it (`RefUdirPath`), with each directive placed. It is
/// `Copy` whatever `N` is (it borrows the links).
#[derive(Debug, PartialEq, Eq)]
pub enum PathView<'a, N> {
    /// The name was not found through a using-directive.
    Absent,
    /// Kiln's first verified path, entry directive first (never empty).
    Complete(&'a [PathLink<N>]),
    /// A path exists, but Kiln could not verify it.
    FailClosed,
}

impl<N> Clone for PathView<'_, N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<N> Copy for PathView<'_, N> {}

/// How the name is written, for the requalification it can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameForm {
    /// An unqualified name: R4 writes it qualified from the global namespace.
    Unqualified,
    /// A qualified name whose scope holds the directive ([namespace.qual]/2): R3
    /// rewrites its qualifier.
    Qualified,
    /// An operator: it has no qualifier to write.
    Operator,
}

/// The name's context: its use F.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NameCtx<'a> {
    /// The side F's text ends on (`Stay` for a use above the rule root).
    pub side: Side,
    /// The first identifier of the written name (its first qualifier, if qualified).
    pub first_ident: &'a [u8],
    /// How the name is written.
    pub form: NameForm,
    /// Whether the transform can write at F (not a macro body, not a read-only file).
    pub writable: bool,
}

/// What DU-1 does with a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DirectiveKeep {
    /// Kept as written.
    Keep,
    /// Requalified from the global namespace (an unqualified name).
    R4,
    /// Its qualifier rewritten (a qualified name whose scope holds the directive).
    R3,
    /// Neither can be written: `operator_split`, a refusal.
    Split,
    /// Kiln found a path it could not verify: `path_fail_closed`, a refusal.
    FailClosed,
}

impl DirectiveKeep {
    /// The refusal's cause: `operator_split` for [`Self::Split`], `path_fail_closed` for
    /// [`Self::FailClosed`]; `None` for a name kept or requalified.
    pub fn refusal(self) -> Option<&'static str> {
        match self {
            Self::Keep | Self::R4 | Self::R3 => None,
            Self::Split => Some("operator_split"),
            Self::FailClosed => Some("path_fail_closed"),
        }
    }
}

/// Decides DU-1 for one name (design 232r §3.4; see the module documentation).
/// `referent_post` is the namespace the referent is a member of post-image (`None` when
/// the caller cannot name it: never kept); `capture` tells whether an identifier is in
/// capture(F).
pub fn directive_keep<N: PartialEq>(
    path: PathView<'_, N>,
    name: &NameCtx<'_>,
    referent_post: Option<&N>,
    capture: impl Fn(&[u8]) -> bool,
) -> DirectiveKeep {
    let links = match path {
        PathView::Absent => return DirectiveKeep::Keep,
        PathView::FailClosed => return DirectiveKeep::FailClosed,
        PathView::Complete(links) => links,
    };
    if keeps(links, name, referent_post, &capture) {
        return DirectiveKeep::Keep;
    }
    match (name.writable, name.form) {
        (false, _) | (true, NameForm::Operator) => DirectiveKeep::Split,
        (true, NameForm::Qualified) => DirectiveKeep::R3,
        (true, NameForm::Unqualified) => DirectiveKeep::R4,
    }
}

/// The three keep conditions of 232r §3.4 over a complete path.
fn keeps<N: PartialEq>(
    links: &[PathLink<N>],
    name: &NameCtx<'_>,
    referent_post: Option<&N>,
    capture: &impl Fn(&[u8]) -> bool,
) -> bool {
    let Some(last) = links.last() else {
        // Kiln never records an empty complete path; an empty one is not a path to keep by.
        return false;
    };
    // 1. Every directive under the root ends on the side of the name's context.
    let sides = links.iter().all(|l| l.side.is_none_or(|s| s == name.side));
    // 2. Dn nominates, post-image, the referent's namespace, and the chain holds.
    let nominates = matches!((&last.nominates_post, referent_post), (Some(n), Some(r)) if n == r);
    let chain = links
        .windows(2)
        .all(|w| w[0].nominates_post.as_ref().is_some_and(|n| *n == w[1].inhabits_post));
    // 3. The first identifier is not captured at the use.
    let free = !capture(name.first_ident);
    sides && nominates && chain && free
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(
        side: Option<Side>,
        inhabits: &'static str,
        nominates: &'static str,
    ) -> PathLink<&'static str> {
        PathLink { side, inhabits_post: inhabits, nominates_post: Some(nominates) }
    }

    fn ctx(side: Side, form: NameForm) -> NameCtx<'static> {
        NameCtx { side, first_ident: b"E", form, writable: true }
    }

    fn none(_: &[u8]) -> bool {
        false
    }

    /// The N-3 shape: the directive in `legacy::in` moves, `S`'s use of `E` stays.
    #[test]
    fn keep_needs_every_link_on_the_context_side() {
        let moved = [link(Some(Side::Move), "acme::in", "ext")];
        let kept = [link(Some(Side::Stay), "legacy::in", "ext")];
        let c = ctx(Side::Stay, NameForm::Unqualified);
        assert_eq!(
            directive_keep(PathView::Complete(&moved), &c, Some(&"ext"), none),
            DirectiveKeep::R4
        );
        assert_eq!(
            directive_keep(PathView::Complete(&kept), &c, Some(&"ext"), none),
            DirectiveKeep::Keep
        );
        // Both sides moving together keep the name.
        let both = [link(Some(Side::Move), "acme::in", "ext")];
        let cm = ctx(Side::Move, NameForm::Unqualified);
        assert_eq!(
            directive_keep(PathView::Complete(&both), &cm, Some(&"ext"), none),
            DirectiveKeep::Keep
        );
    }

    /// An outer link split with the inner one on the name's side (M1: reading only the
    /// innermost link keeps it), and an inner link split with the entry on the name's side
    /// (M2: reading only the entry keeps it).
    #[test]
    fn keep_reads_every_link_not_one_end() {
        let c = ctx(Side::Stay, NameForm::Unqualified);
        let outer_split = [
            link(Some(Side::Move), "acme::u", "legacy::b"),
            link(Some(Side::Stay), "legacy::b", "ext"),
        ];
        assert_eq!(
            directive_keep(PathView::Complete(&outer_split), &c, Some(&"ext"), none),
            DirectiveKeep::R4
        );
        let inner_split = [
            link(Some(Side::Stay), "legacy::u", "legacy::b"),
            link(Some(Side::Move), "acme::b", "ext"),
        ];
        assert_eq!(
            directive_keep(PathView::Complete(&inner_split), &c, Some(&"ext"), none),
            DirectiveKeep::R4
        );
        let middle_split = [
            link(Some(Side::Stay), "legacy::u", "legacy::c"),
            link(Some(Side::Move), "acme::c", "legacy::b"),
            link(Some(Side::Stay), "legacy::b", "ext"),
        ];
        assert_eq!(
            directive_keep(PathView::Complete(&middle_split), &c, Some(&"ext"), none),
            DirectiveKeep::R4
        );
    }

    /// A directive above the rule root always applies, whatever the name's side.
    #[test]
    fn keep_ignores_the_side_of_a_link_above_the_root() {
        let above = [link(None, "", "ext")];
        for side in [Side::Stay, Side::Move] {
            let c = ctx(side, NameForm::Unqualified);
            assert_eq!(
                directive_keep(PathView::Complete(&above), &c, Some(&"ext"), none),
                DirectiveKeep::Keep
            );
        }
    }

    /// Condition 2: the referent's post-image namespace is the one Dn nominates (M5:
    /// without it the moved referent is kept and found nowhere, or found elsewhere).
    #[test]
    fn keep_needs_dn_to_nominate_the_referent_post_image() {
        let c = ctx(Side::Stay, NameForm::Unqualified);
        let p = [link(Some(Side::Stay), "legacy::u", "legacy::b")];
        assert_eq!(
            directive_keep(PathView::Complete(&p), &c, Some(&"acme::b"), none),
            DirectiveKeep::R4
        );
        assert_eq!(directive_keep(PathView::Complete(&p), &c, None, none), DirectiveKeep::R4);
        let unknown =
            [PathLink { side: Some(Side::Stay), inhabits_post: "legacy::u", nominates_post: None }];
        assert_eq!(
            directive_keep(PathView::Complete(&unknown), &c, Some(&"legacy::b"), none),
            DirectiveKeep::R4
        );
    }

    /// The chain condition: D2 left the namespace D1 nominates, though every link is on
    /// the name's side (D1 above the root).
    #[test]
    fn keep_needs_the_chain_to_hold() {
        let c = ctx(Side::Stay, NameForm::Unqualified);
        let broken = [link(None, "", "legacy::c"), link(Some(Side::Stay), "acme::c", "ext")];
        assert_eq!(
            directive_keep(PathView::Complete(&broken), &c, Some(&"ext"), none),
            DirectiveKeep::R4
        );
        let whole = [link(None, "", "legacy::c"), link(Some(Side::Stay), "legacy::c", "ext")];
        assert_eq!(
            directive_keep(PathView::Complete(&whole), &c, Some(&"ext"), none),
            DirectiveKeep::Keep
        );
    }

    /// Condition 3: the first identifier in capture(F) is requalified (M4).
    #[test]
    fn keep_needs_the_first_identifier_free() {
        let c = ctx(Side::Move, NameForm::Unqualified);
        let p = [link(Some(Side::Move), "acme::in", "ext")];
        assert_eq!(
            directive_keep(PathView::Complete(&p), &c, Some(&"ext"), |i| i == b"E"),
            DirectiveKeep::R4
        );
        assert_eq!(
            directive_keep(PathView::Complete(&p), &c, Some(&"ext"), |i| i == b"F"),
            DirectiveKeep::Keep
        );
    }

    /// The outcomes: R4 unqualified, R3 qualified, `Split` (`operator_split`) for an
    /// operator or a name the transform cannot write, `FailClosed` (`path_fail_closed`, its
    /// own cause: review 245 SF-2) for a `FailClosed` path (M3: never `Keep`), `Keep` for
    /// `Absent`.
    #[test]
    fn outcomes() {
        let moved = [link(Some(Side::Move), "acme::in", "ext")];
        let p = PathView::Complete(&moved);
        let r = Some(&"ext");
        assert_eq!(
            directive_keep(p, &ctx(Side::Stay, NameForm::Unqualified), r, none),
            DirectiveKeep::R4
        );
        assert_eq!(
            directive_keep(p, &ctx(Side::Stay, NameForm::Qualified), r, none),
            DirectiveKeep::R3
        );
        assert_eq!(
            directive_keep(p, &ctx(Side::Stay, NameForm::Operator), r, none),
            DirectiveKeep::Split
        );
        let macro_body = NameCtx { writable: false, ..ctx(Side::Stay, NameForm::Unqualified) };
        assert_eq!(directive_keep(p, &macro_body, r, none), DirectiveKeep::Split);
        assert_eq!(DirectiveKeep::Split.refusal(), Some("operator_split"));
        for side in [Side::Stay, Side::Move] {
            for form in [NameForm::Unqualified, NameForm::Qualified, NameForm::Operator] {
                let c = ctx(side, form);
                let k = directive_keep(PathView::<&str>::FailClosed, &c, r, none);
                assert_eq!((k, k.refusal()), (DirectiveKeep::FailClosed, Some("path_fail_closed")));
            }
            let c = ctx(side, NameForm::Unqualified);
            assert_eq!(directive_keep(PathView::<&str>::Absent, &c, r, none), DirectiveKeep::Keep);
        }
        assert_eq!(
            directive_keep(
                PathView::<&str>::Complete(&[]),
                &ctx(Side::Stay, NameForm::Unqualified),
                r,
                none
            ),
            DirectiveKeep::R4
        );
    }
}
