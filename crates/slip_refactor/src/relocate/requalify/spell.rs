//! The written form of an edit P0 proposes (`spec/migrate.md` §11.5; design
//! 195-K §2.5): the pieces that replace a written name's whole claim site, from
//! its first component (or its `::`) through its anchor (R12).
//!
//! **Kiln answers every spelling (WP-405, C-1).** Each question is asked in the
//! plan's exact projection ([`super::retained::session`]: the openings the plan
//! renames in place, its W1 segments and its added directives), never in a view
//! that cuts a namespace and pastes it under `--to`. Slip does not decide what a
//! path names: shadowing, inline and unnamed components, and macros named like
//! a component are Kiln's. The forms, in order (195-K §2.5):
//!
//! 1. the name as written, when Kiln certifies it (`respell_admissible` with no
//!    component replaced, toward the translation unit): a keep;
//! 2. for a name written qualified and not rooted, its namespace components
//!    replaced by the path Kiln returns for the anchor's projected namespace
//!    (`respell_admissible_projected`), not rooted: rung 1;
//! 3. the same path rooted, `::` first: rung 3 (rung 1 when the name was
//!    written rooted).
//!
//! When Kiln refuses all of them the name is `spell_rejected` with Kiln's
//! `RequalReason` of the rooted form as its code (`kiln_<reason>`). A function
//! or variable declarator takes Kiln's declarator queries (an exact-site proof:
//! its type specifier can fuse with a new qualifier).
//!
//! What stays Slip's is placement: the anchor's token ([`anchor_piece`], at the
//! site's tier), no trivia inside the name (ledger row 110, [`only_tokens`]),
//! and the lexer's check that the pieces leave every token where it is
//! ([`spliced`]).

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{QualLink, RefRole, RouteKind, WrittenRef, WrittenRefId};
use slip_kiln::kiln::ast::{Ast, NsRef};
use slip_kiln::kiln::requal::{
    MemberDeclaratorForm, RequalReason, RequalSession, UnchangedDeclarator, respell_admissible,
    respell_admissible_projected, respell_member_declarator_admissible,
    respell_member_declarator_in_place, respell_namespace_declarator_admissible,
    respell_out_of_line_in_place,
};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::kiln::source::{FileId, Span};
use slip_kiln::ranges::{Tier, file_range_of_span_in, token_range_or_why};
use slip_kiln::sites::{Located, Sites};
use slip_model::Digest;
use slip_model::edits::{Piece, Reason, tiers};
use slip_model::migrate::MigrateRule;

use super::rejected::{SpellRejected as R, Why};
use super::retained::Unprojected;
use super::rows::Site;
use super::world::{Side, World};

/// Bound on a qualifier chain's length.
const MAX_DEPTH: usize = 256;

/// Which written form an edit asks for (195-K §2.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rung {
    /// A `Reroot`: the walk is alive once the root's components are respelled.
    Reroot,
    /// A qualified `Spell`: the name as written, else its namespace components
    /// replaced, else rooted.
    Written,
    /// An unqualified `Spell`: the name as written, else rooted.
    Full,
    /// Rule 3's rooted spelling of a landing (§11.8): rooted only.
    Rooted,
}

/// What an edit wrote: its pieces and the rung it took, a keep Kiln certifies
/// with the declarator's binding obligation, or a keep of the name as written.
pub(super) enum Spelled {
    Replace(Replacement),
    KeepCertified(Digest),
    Keep,
}

pub(super) struct Replacement {
    pub(super) pieces: Vec<Piece>,
    pub(super) rung: u8,
    /// The anchor carries no key (`Piece::Identifier` without one).
    pub(super) unkeyed: bool,
}

/// The written name's components, leader first (Kiln's qualifier links), and
/// whether `::` leads it.
fn components(ast: &Ast, anchor: WrittenRefId) -> Result<(Vec<WrittenRefId>, bool), Why> {
    let wr = &ast.written_refs;
    let mut out = vec![anchor];
    let mut cur = anchor;
    for _ in 0..MAX_DEPTH {
        match wr.get(cur).qualifier.link() {
            QualLink::Entry(q) => {
                out.push(q);
                cur = q;
            }
            QualLink::None => {
                out.reverse();
                return Ok((out, false));
            }
            QualLink::Global => {
                out.reverse();
                return Ok((out, true));
            }
            // `decltype(x)::f`, a splice: nothing to respell from.
            QualLink::Specifier => return Err(R::SpecifierQualifier.into()),
        }
    }
    Err(R::QualifierTooDeep.into())
}

/// The inputs of one spelling.
pub(super) struct Ask<'a> {
    pub(super) unit: &'a Unit<'a>,
    pub(super) rule: &'a MigrateRule,
    pub(super) sites: &'a Sites<'a, 'a>,
    pub(super) world: &'a World<'a>,
    /// The unit as it is, for Kiln's in-place declarator queries.
    pub(super) requal: Option<&'a RequalSession<'a, 'static>>,
    /// The plan's exact projection, where Kiln answers every spelling, or why
    /// there is none.
    pub(super) projection: Result<&'a RequalSession<'a, 'static>, &'a Unprojected>,
    /// A retained declarator of a wrapped plan with no projection, which a
    /// paired mover's pin cures: refused `declarator_placement_unknown`.
    pub(super) refuse_wrapped_retained: bool,
    /// The anchor row.
    pub(super) anchor: WrittenRefId,
    /// The terminal row that identifies the entity being declared.
    pub(super) terminal: WrittenRefId,
    /// Its claim site (the whole written name, R12).
    pub(super) site: Site,
    /// The site's tier: plain file text (`Tier::File`), argument text
    /// (`Tier::MacroArgument`, `Row::landing`: every component located at
    /// tier 1) or replacement-list text (`Tier::MacroBody`, `Row::body`:
    /// every component a tier-2 token, `Sites::body_token`).
    pub(super) tier: Tier,
    /// `site` is a head site's (`Row::head`; design macro-viability §3.1,
    /// H2): the head's bytes, leader through the last qualifier component,
    /// without the `::` before the anchor. The spelling is the rooted path
    /// Kiln returns ([`head_replacement`]); the anchor is not written.
    pub(super) head: bool,
}

/// The pieces of an edit at `rung` toward `view` on `side` (`view` is read
/// only by the declarator queries).
///
/// # Errors
///
/// The reason the name is not respelled: `spell_rejected` with Kiln's reason
/// ([`Why::Kiln`]) or Slip's code ([`Why::Spell`]: placement, or a projection
/// Kiln's API does not take), [`Reason::CommentInName`] (row 110), or
/// [`Reason::DeclaratorPlacementUnknown`] for a declarator Kiln does not
/// certify. `spell_rejected` too when the written pieces would not lex as
/// written where they stand ([`spliced`]).
pub(super) fn spell(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    rung: Rung,
    side: Side,
    view: DeclId,
) -> Result<Spelled, Why> {
    let out = pieces_of(ask, keys, rung, side, view)?;
    if let Spelled::Replace(r) = &out
        && !spliced(ask, &r.pieces)
    {
        return Err(R::SpliceJoinsTokens.into());
    }
    Ok(out)
}

/// Whether `pieces`, written over the claim site, leave every token where
/// it is: Kiln's lexer lexes the token before the site, the pieces' bytes and
/// the token after the site as it lexes each alone
/// (`Tokens::splice_keeps_tokens`). A rooted spelling joins a `:` written
/// right before the site (`c?0:legacy::f()` would become `c?0:::acme::f()`,
/// which lexes `::` `:`), at every tier. A `<` joins only before `:::` or
/// `::>` (the digraph rule, [lex.pptoken]/3.2: `<::` followed by anything
/// else lexes `<` `::`), which a rooted spelling, `::` then an identifier,
/// never is; the lexer is asked all the same. The end of a
/// spelling is the anchor as written, so nothing joins there, and the lexer
/// is asked about both ends alike. A site that fails is refused
/// `spell_rejected`, the spelling's own reason, rather than written with a
/// separating blank: a blank is no part of a name's spelling (a stringized
/// copy of a body token would change with it), and a site written so is
/// rare.
fn spliced(ask: &Ask<'_>, pieces: &[Piece]) -> bool {
    let mut text = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Literal(bytes) => text.extend_from_slice(bytes),
            Piece::Spelled { text: t, .. }
            | Piece::Identifier { text: t, .. }
            | Piece::Dependent { text: t, .. } => text.extend_from_slice(t),
            Piece::Copy(_) => return false,
        }
    }
    let (file, lo, hi) = ask.site;
    ask.unit.tokens().splice_keeps_tokens(file, lo, hi, &text)
}

/// [`spell`] before its pieces are checked where they stand.
fn pieces_of(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    rung: Rung,
    side: Side,
    view: DeclId,
) -> Result<Spelled, Why> {
    let ast = ask.unit.ast();
    let (components, global) = components(ast, ask.anchor)?;
    let qualifiers = &components[..components.len() - 1];
    let replaced = u8::try_from(qualifiers.len()).map_err(|_| R::QualifierTooDeep)?;
    if ask.head {
        // H2: a head's edit is always rooted, the path alone.
        only_tokens(ask, qualifiers, global, None)?;
        let session = ask.projection.map_err(Unprojected::why)?;
        let path = respell_admissible_projected(session, ask.anchor, replaced, true)?;
        return Ok(Spelled::Replace(head_replacement(texts(ast, path))));
    }
    let anchor = anchor_piece(ask, keys)?;
    only_tokens(ask, qualifiers, global, Some(anchor.lo))?;
    let declarator = function_or_variable_declarator(ast, ask.terminal);
    if declarator && side == Side::S && rung != Rung::Reroot && rung != Rung::Rooted {
        // A retained declarator: Kiln's declarator queries in the projection.
        let refuse = Why::from(Reason::DeclaratorPlacementUnknown);
        if ask.refuse_wrapped_retained {
            return Err(refuse);
        }
        let session = ask.projection.map_err(|_| refuse)?;
        return retained_declarator(ask, session, view, qualifiers.len(), anchor)
            .map_err(Why::from);
    }
    // A declarator whose entity moves (a mover's, or one a reroot writes):
    // the projection's answer, else Kiln's in-place declarator query over the
    // openings the plan renames, else `declarator_placement_unknown`.
    let member = ast.written_refs.get(ask.anchor).role == RefRole::Nns;
    let moved = !global && (side == Side::M || rung == Rung::Reroot) && rung != Rung::Rooted;
    if !(declarator && moved) {
        return projected(ask, rung, replaced, global, anchor);
    }
    let owner = if side == Side::M {
        view
    } else {
        let r = ast.written_refs.get(ask.anchor);
        let entity = r.found.or(r.entity).ok_or(R::AnchorUnnamed)?;
        ast.enclosing_namespace(entity)
    };
    let fallback = AnchorPiece { piece: anchor.piece.clone(), lo: anchor.lo };
    projected(ask, rung, replaced, global, anchor).or_else(|why| {
        let in_place = if member {
            in_place_member_path(ask, owner, &components, fallback.lo)
                .map(|path| spelled(false, path, fallback, 1))
                .map_err(Why::from)
        } else {
            in_place_path(ask, owner).map(|path| spelled(true, path, fallback, 3))
        };
        // Kiln's reason for the projection, else the placement's.
        in_place.map(Spelled::Replace).map_err(|_| match why {
            Why::Kiln(_) => why,
            _ => Reason::DeclaratorPlacementUnknown.into(),
        })
    })
}

/// The forms of 195-K §2.5 in order, each certified by Kiln in the plan's
/// projection: the name as written (a keep; not for rule 3's [`Rung::Rooted`]),
/// its `replaced` namespace components replaced by the anchor's projected
/// namespace path (a name written qualified, not rooted: rung 1), then that
/// path rooted (rung 3, or rung 1 when the name was written rooted); for an
/// unqualified name Kiln refuses rooted, the relative path inserted (rung 1).
/// The refusal is Kiln's reason for the rooted form.
fn projected(
    ask: &Ask<'_>,
    rung: Rung,
    replaced: u8,
    global: bool,
    anchor: AnchorPiece,
) -> Result<Spelled, Why> {
    let ast = ask.unit.ast();
    let session = ask.projection.map_err(Unprojected::why)?;
    if rung != Rung::Rooted
        && respell_admissible(session, ask.anchor, 0, NsRef::Real(ast.tu), false).is_ok()
    {
        return Ok(Spelled::Keep);
    }
    let elided = elided_target(ask, session, replaced);
    if replaced > 0
        && !global
        && rung != Rung::Rooted
        && let Ok(path) = written_shape(session, ask.anchor, replaced, false, elided)
        && !path.is_empty()
    {
        return Ok(Spelled::Replace(spelled(false, texts(ast, path), anchor, 1)));
    }
    let rooted = written_shape(session, ask.anchor, replaced, true, elided);
    let path = match rooted {
        Ok(path) => path,
        // An unqualified name Kiln refuses rooted (a type specifier would absorb
        // the `::`, say): the relative path inserted before it, when certified.
        Err(why) if replaced == 0 && !global && rung != Rung::Rooted => {
            match written_shape(session, ask.anchor, 0, false, elided) {
                Ok(path) if !path.is_empty() => {
                    return Ok(Spelled::Replace(spelled(false, texts(ast, path), anchor, 1)));
                }
                _ => return Err(why.into()),
            }
        }
        Err(why) => return Err(why.into()),
    };
    let rung = if global && matches!(rung, Rung::Written | Rung::Reroot) { 1 } else { 3 };
    Ok(Spelled::Replace(spelled(true, texts(ast, path), anchor, rung)))
}

/// The written shape of a projected spelling (WP-405): the anchor's projected
/// namespace with the inline namespaces it passes over unwritten left out, as
/// the name was written, so the spelling does not pin an inline version. It is
/// Slip's candidate and Kiln certifies it (`respell_admissible`); when Kiln
/// refuses it, the projected path with its inline components.
fn written_shape(
    session: &RequalSession<'_, '_>,
    anchor: WrittenRefId,
    replaced: u8,
    rooted: bool,
    elided: Option<NsRef>,
) -> Result<Vec<Symbol>, RequalReason> {
    if let Some(target) = elided
        && let Ok(path) = respell_admissible(session, anchor, replaced, target, rooted)
    {
        return Ok(path);
    }
    respell_admissible_projected(session, anchor, replaced, rooted)
}

/// The namespace of [`written_shape`]'s candidate: the anchor's projected
/// namespace, when it is an inline namespace of the unit, without its inline
/// namespaces up to the first one that is not. `None` when nothing is left
/// out, when the written name spells the innermost inline namespace (its last
/// qualifier names it), or when the projected namespace is one the projection
/// creates (Kiln's session does not say which of those are inline).
fn elided_target(ask: &Ask<'_>, session: &RequalSession<'_, '_>, replaced: u8) -> Option<NsRef> {
    let ast = ask.unit.ast();
    let NsRef::Real(owner) = session.projected_ref_owner(ask.anchor).ok()? else {
        return None;
    };
    if !ast.is_inline_namespace(owner) {
        return None;
    }
    if replaced > 0 {
        let (components, _) = components(ast, ask.anchor).ok()?;
        let last = ast.written_refs.get(components[components.len().checked_sub(2)?]);
        if last.found.or(last.entity).is_some_and(|ns| ast.is_inline_namespace(ns)) {
            return None;
        }
    }
    let mut ns = owner;
    while ast.decls.get(ns).kind() == DeclKind::Namespace && ast.is_inline_namespace(ns) {
        ns = ast.decls.get(ns).ctx()?;
    }
    Some(NsRef::Real(ns))
}

/// The identifiers of a path Kiln returned.
fn texts(ast: &Ast, path: Vec<Symbol>) -> Vec<Vec<u8>> {
    path.into_iter().map(|s| ast.symbols().as_str(s).as_bytes().to_vec()).collect()
}

/// Adding a leading `::` to these declarators requires exact-site proof.
/// Their type specifier can fuse with the new qualifier.
pub(super) fn function_or_variable_declarator(ast: &Ast, id: WrittenRefId) -> bool {
    let refs = &ast.written_refs;
    let terminal = refs.get(id);
    if matches!(terminal.role, RefRole::Redecl | RefRole::SpecTarget) {
        return refs.declared(id).is_some_and(|definition| {
            let kind = ast.decls.get(definition).kind();
            kind.is_function()
                || matches!(
                    kind,
                    DeclKind::FunctionTemplate
                        | DeclKind::Var
                        | DeclKind::VarTemplate
                        | DeclKind::VarTemplateSpecialization
                        | DeclKind::VarTemplatePartialSpecialization
                )
        });
    }
    false
}

/// Writes the path returned by the exact-site query. For a member anchor
/// the untouched suffix, including the member, lies outside this claim.
fn retained_declarator(
    ask: &Ask<'_>,
    session: &RequalSession<'_, '_>,
    view: DeclId,
    replaced: usize,
    anchor: AnchorPiece,
) -> Result<Spelled, Reason> {
    let refuse = Reason::DeclaratorPlacementUnknown;
    let ast = ask.unit.ast();
    let replaced = u8::try_from(replaced).map_err(|_| refuse)?;
    let target = NsRef::Real(ast.primary_context(view));
    let names = |prefix: Vec<Symbol>| {
        prefix.iter().map(|s| s.as_str(ast.symbols()).as_bytes().to_vec()).collect()
    };
    let declaration = ast.written_refs.declared(ask.terminal).ok_or(refuse)?;
    let member = ast.decls.get(declaration).ctx().is_some_and(|c| ast.decls.record(c).is_some());
    let query = |form| {
        if member {
            respell_member_declarator_admissible(session, ask.terminal, replaced, target, form)
        } else {
            respell_namespace_declarator_admissible(session, ask.terminal, replaced, target, form)
        }
    };
    let (file, lo, hi) = ask.site;
    let sm = ask.unit.sm();
    let unrooted = query(MemberDeclaratorForm::Unrooted);
    if let Ok(edit) = &unrooted
        && let Some(UnchangedDeclarator::CLanguageLinkage(_)) = edit.unchanged
    {
        // Kiln WP-4731 certifies the written declarator-id. Keep its
        // original binding obligation at that exact site without an edit.
        return match anchor.piece {
            Piece::Spelled { key, .. }
                if anchor.lo == lo
                    && sm.offset_of(edit.declarator_id.lo) == Some((file, lo))
                    && sm.offset_of(edit.declarator_id.hi) == Some((file, hi)) =>
            {
                Ok(Spelled::KeepCertified(key))
            }
            _ => Err(refuse),
        };
    }
    if let Ok(prefix) = respell_admissible(session, ask.terminal, replaced, target, true) {
        return Ok(Spelled::Replace(spelled(true, names(prefix), anchor, 3)));
    }
    if let Ok(edit) = unrooted
        && sm.offset_of(edit.declarator_id.lo) == Some((file, lo))
        && sm.offset_of(edit.declarator_id.hi).is_some_and(|(f, end)| f == file && end >= hi)
    {
        return Ok(Spelled::Replace(spelled(false, names(edit.namespace_prefix), anchor, 1)));
    }
    if let Ok(edit) = query(MemberDeclaratorForm::ParenthesizedRooted)
        && !edit.is_unchanged()
        && sm.offset_of(edit.declarator_id.lo) == Some((file, lo))
        && sm.offset_of(edit.declarator_id.hi) == Some((file, hi))
    {
        let mut out = spelled(true, names(edit.namespace_prefix), anchor, 3);
        let Some(Piece::Literal(leading)) = out.pieces.first_mut() else { return Err(refuse) };
        leading.insert(0, b'(');
        out.pieces.push(Piece::Literal(b")".to_vec()));
        return Ok(Spelled::Replace(out));
    }
    Err(refuse)
}

fn spelled(lead: bool, path: Vec<Vec<u8>>, anchor: AnchorPiece, rung: u8) -> Replacement {
    let mut pieces = Vec::with_capacity(path.len() * 2 + 2);
    if lead {
        pieces.push(Piece::Literal(b"::".to_vec()));
    }
    for comp in path {
        pieces.push(Piece::Identifier { text: comp, key: None });
        pieces.push(Piece::Literal(b"::".to_vec()));
    }
    let unkeyed = matches!(anchor.piece, Piece::Identifier { key: None, .. });
    pieces.push(anchor.piece);
    Replacement { pieces, rung, unkeyed }
}

/// The whole-namespace view may need to move an unrelated reopening.
/// Kiln can instead check the declarator at its written position using
/// exactly the lexical openings that the plan renames in place.
fn in_place_path(ask: &Ask<'_>, view: DeclId) -> Result<Vec<Vec<u8>>, Why> {
    let ast = ask.unit.ast();
    let refs = &ast.written_refs;
    let ([_], [new_root]) = (ask.rule.from.as_slice(), ask.rule.to.as_slice()) else {
        return Err(R::InPlaceRuleNotSimple.into());
    };
    if refs.get(ask.anchor).role != RefRole::Redecl {
        return Err(R::InPlaceNotRedecl.into());
    }
    let definition = refs.declared(ask.anchor).ok_or(R::InPlaceNoDeclaration)?;
    let decl = ast.decls.get(definition);
    if ast.decls.lexical_ctx(definition) != Some(ast.tu)
        || decl.ctx().is_none_or(|owner| {
            ast.decls.get(owner).kind() != DeclKind::Namespace
                || ast.primary_context(owner) != ast.primary_context(view)
        })
    {
        return Err(R::InPlaceNotNamespaceMember.into());
    }
    let openings = ask.world.in_place_openings(view).ok_or(R::InPlaceOpeningsUnknown)?;
    if openings.is_empty() {
        return Err(R::InPlaceNoOpenings.into());
    }
    let session = ask.requal.ok_or(R::InPlaceNoSession)?;
    let name = std::str::from_utf8(new_root).map_err(|_| R::InPlaceToNotUtf8)?;
    respell_out_of_line_in_place(session, ask.anchor, &openings, ast.symbols().intern(name))
        .map(|path| {
            path.into_iter().map(|part| ast.symbols().as_str(part).as_bytes().to_vec()).collect()
        })
        .map_err(|_| R::InPlaceKilnRefused.into())
}

/// A class-name anchor can replace the certified namespace prefix while
/// leaving the rest of the declarator verbatim. Kiln certifies the terminal
/// redeclaration from its original scope under the selected root openings.
fn in_place_member_path(
    ask: &Ask<'_>,
    view: DeclId,
    components: &[WrittenRefId],
    anchor_lo: u32,
) -> Result<Vec<Vec<u8>>, Reason> {
    let refusal = Reason::DeclaratorPlacementUnknown;
    let ast = ask.unit.ast();
    let refs = &ast.written_refs;
    let ([_], [new_root]) = (ask.rule.from.as_slice(), ask.rule.to.as_slice()) else {
        return Err(refusal);
    };
    let session = ask.requal.ok_or(refusal)?;
    let openings = ask.world.in_place_openings(view).ok_or(refusal)?;
    let name = std::str::from_utf8(new_root).map_err(|_| refusal)?;
    let edit = respell_member_declarator_in_place(
        session,
        ask.terminal,
        &openings,
        ast.symbols().intern(name),
        MemberDeclaratorForm::Unrooted,
    )
    .map_err(|_| refusal)?;

    let prefix = edit.replace_namespace;
    let (file, lo, _) = ask.site;
    let first = refs.get(*components.first().ok_or(refusal)?);
    let class = refs.get(ask.anchor);
    if prefix.lo != first.range.lo
        || prefix.hi != class.range.lo
        || ask.unit.sm().offset_of(prefix.lo) != Some((file, lo))
        || ask.unit.sm().offset_of(prefix.hi) != Some((file, anchor_lo))
    {
        return Err(refusal);
    }
    Ok(edit
        .declarator
        .namespace_prefix
        .into_iter()
        .map(|part| ast.symbols().as_str(part).as_bytes().to_vec())
        .collect())
}

/// The anchor's piece and the byte where it starts inside the claim.
struct AnchorPiece {
    piece: Piece,
    lo: u32,
}

/// An identifier or a recorded namespace operator redeclaration. Identifiers
/// can be unkeyed. An operator's multi-token name must retain its selected key.
fn anchor_piece(ask: &Ask<'_>, keys: &mut Keys<'_>) -> Result<AnchorPiece, Why> {
    let ast = ask.unit.ast();
    let r = ast.written_refs.get(ask.anchor);
    let named = r.found.or(r.entity).ok_or(R::AnchorUnnamed)?;
    let name = ast.decls.get(named).name();
    let key = r.entity.and_then(|e| keys.key_id(slip_kiln::written::origin(ask.unit, e)).ok());
    if let Some(sym) = name.as_ident() {
        let text = ast.symbols().as_str(sym).as_bytes().to_vec();
        let (file, lo, hi) = ask.site;
        let (f, l, h) = if ask.tier == Tier::MacroBody {
            let (f, l, h) =
                ask.sites.body_token(r.range, &text).ok_or(R::AnchorBodyTokenUnlocated)?;
            (f, u64::from(l), u64::from(h))
        } else {
            anchor_token_at(&ask.sites.name_token(r.range, &text), ask.tier)?
        };
        let l = u32::try_from(l).map_err(|_| R::AnchorOffsetOverflow)?;
        if f != file || h != u64::from(hi) || l < lo {
            return Err(R::AnchorOutsideSite.into());
        }
        if !matches!(r.qualifier.link(), QualLink::Entry(_) | QualLink::Global) && l != lo {
            return Err(R::AnchorNotAtSiteStart.into());
        }
        let piece = match key {
            Some(key) => Piece::Spelled { key, text },
            None => Piece::Identifier { text, key: None },
        };
        return Ok(AnchorPiece { piece, lo: l });
    }

    let refs = &ast.written_refs;
    if r.role != RefRole::Redecl
        || name.as_operator().is_none()
        || !refs.routes(ask.anchor).iter().any(|route| {
            matches!(route.kind, RouteKind::Qualified { .. })
                && refs.route_selected(ask.anchor, route)
        })
    {
        return Err(R::OperatorNotQualifiedRedecl.into());
    }
    let text = ast.names.simple_spelling(name, ast.symbols()).ok_or(R::OperatorNoSpelling)?;
    let lo = operator_anchor(ask, r, text.as_bytes())?;
    let piece = Piece::Spelled { key: key.ok_or(R::OperatorUnkeyed)?, text: text.into_bytes() };
    Ok(AnchorPiece { piece, lo })
}

/// WP-404: the anchor's name token where the site's tier allows it: a tier-0
/// token outside every macro for a file site, a tier-1 token for a macro
/// argument site. A token Kiln refuses is `anchor_token_refused`; a located one
/// at another tier is `anchor_token_unlocated`.
fn anchor_token_at(located: &Located, tier: Tier) -> Result<(FileId, u64, u64), R> {
    match *located {
        Located::At { file, lo, hi, tier: tiers::T0, macro_site: None } if tier == Tier::File => {
            Ok((file, lo, hi))
        }
        Located::At { file, lo, hi, tier: tiers::T1, .. } if tier == Tier::MacroArgument => {
            Ok((file, lo, hi))
        }
        Located::Refused { .. } => Err(R::AnchorTokenRefused),
        Located::At { .. } => Err(R::AnchorTokenUnlocated),
    }
}

/// Checks the compiler's multi-token operator name against the exact written
/// range. The keyword goes through the same file, ownership and macro checks
/// as an identifier. The full range has to spell Kiln's name byte for byte.
fn operator_anchor(ask: &Ask<'_>, row: &WrittenRef, text: &[u8]) -> Result<u32, Why> {
    let (file, lo, hi) = ask.site;
    let keyword_end = ask.unit.token_end(row.range.lo).ok_or(R::OperatorKeywordEndUnknown)?;
    let keyword = Span::new(row.range.lo, keyword_end);
    let Located::At {
        file: keyword_file, lo: keyword_lo, tier: tiers::T0, macro_site: None, ..
    } = ask.sites.name_token(keyword, b"operator")
    else {
        return Err(R::OperatorKeywordUnlocated.into());
    };
    let range =
        file_range_of_span_in(&ask.unit.tokens(), row.range).ok_or(R::OperatorRangeUnlocated)?;
    if keyword_file != file
        || range.file != file
        || range.tier != Tier::File
        || row.range.hi.is_macro()
        || u64::from(range.lo) != keyword_lo
        || range.lo < lo
        || range.hi != hi
        || ask.unit.sm().text(file).as_bytes().get(range.lo as usize..hi as usize) != Some(text)
    {
        return Err(R::OperatorRangeMismatch.into());
    }
    Ok(range.lo)
}

/// Row 110 (WP-249 FR1, length rule FR2): the claim site holds the name's
/// recorded tokens and, between them, exactly the bytes a `::` takes. Kiln
/// records each component's token (`range`) and a leading `::` (the site's
/// start), but neither the `::` between components nor any blank, comment or
/// line splice; a respelling replaces the whole site, so anything else there
/// (`a::/*c*/b`, `a /*c*/ :: b`, `a :: b`) would be dropped. The gaps' bytes
/// are never read: each gap between component tokens is 2 bytes long, the
/// leading gap 2 when Kiln records a leading `::` and 0 otherwise, or the site
/// is refused `comment_in_name`. Removal: Kiln WP-4309
/// (`RequalReason::TriviaInExtent` from the respell/requalify queries, with
/// KR-4/5).
fn only_tokens(
    ask: &Ask<'_>,
    qualifiers: &[WrittenRefId],
    global: bool,
    anchor_lo: Option<u32>,
) -> Result<(), Why> {
    let ast = ask.unit.ast();
    let (file, lo, hi) = ask.site;
    let tier = ask.tier;
    let mut at = lo;
    for (i, &c) in qualifiers.iter().enumerate() {
        let r = token_range_or_why(ask.unit, ast.written_refs.get(c).range)
            .map_err(|_| R::QualifierTokenUnlocated)?;
        if r.file != file || r.tier != tier || r.lo < lo || r.hi > hi {
            return Err(R::QualifierTokenOutsideSite.into());
        }
        let want = if i > 0 || global { 2 } else { 0 };
        if r.lo.checked_sub(at) != Some(want) {
            return Err(Reason::CommentInName.into());
        }
        at = r.hi;
    }
    // A head site ends at its last qualifier component (H2).
    let Some(anchor_lo) = anchor_lo else {
        return if qualifiers.is_empty() || at != hi {
            Err(R::HeadExtentMismatch.into())
        } else {
            Ok(())
        };
    };
    let want = if !qualifiers.is_empty() || global { 2 } else { 0 };
    if anchor_lo.checked_sub(at) != Some(want) {
        return Err(Reason::CommentInName.into());
    }
    Ok(())
}

/// A head's pieces: `::` before each component of `path`, each an
/// identifier without a key; rung 3.
fn head_replacement(path: Vec<Vec<u8>>) -> Replacement {
    let mut pieces = Vec::with_capacity(path.len() * 2);
    for text in path {
        pieces.push(Piece::Literal(b"::".to_vec()));
        pieces.push(Piece::Identifier { text, key: None });
    }
    Replacement { pieces, rung: 3, unkeyed: false }
}
