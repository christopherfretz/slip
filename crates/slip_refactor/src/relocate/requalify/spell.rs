//! The written form of an edit P0 proposes (`spec/migrate.md` §11.5; design
//! 195-K §2.5): the pieces that replace a written name's whole claim site, from
//! its first component (or its `::`) through its anchor (R12).
//!
//! **Interim of Kiln KR-5 (ledger rows 108 and 109, closed by K4).** Until Kiln
//! returns the identifiers of a respelled name and says whether a name may be
//! respelled at all, this module reads them from Kiln's records it already has:
//!
//! - **The namespace path derivation (row 108).** A view's components are the
//!   names of the namespaces that hold it (`Decl::ctx`, through linkage and
//!   `export` blocks), each read from the namespace declaration's own name; a
//!   path is accepted only if Kiln's `resolve_ns_path` names the view by it from
//!   the translation unit (for a view that moves, under the counterfactual that
//!   gives the root's content to `--to`).
//! - **The respellable allow-list (row 109).** A name is respelled only when its
//!   anchor's own token is one plain tier-0 identifier of an owned file
//!   (`anchor_piece` → `Sites::name_token`), it ends the claim site, and
//!   (unqualified) starts it; every written component before the anchor names
//!   a namespace; and no component of the view is unnamed, or inline without
//!   the row writing it (R4, item 8: always a refusal, `inline_view`, decided
//!   from Kiln's `is_inline` flag; whether a shorter spelling names the same
//!   set is lookup, Kiln's KR-5, never decided here).
//! - **No trivia inside the name (ledger row 110).** Kiln records each
//!   component's token, not the `::` between them nor any comment; until it
//!   does, a name whose file text between its recorded tokens is anything but
//!   `::` and blanks is `refuse(comment_in_name)` (a respelling would drop it).
//!
//! No byte of the file is read to decide a token: the identifiers come from
//! Kiln's interner, and the token check is `Sites::name_token`'s.

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{QualLink, WrittenRefId};
use slip_kiln::kiln::ast::{Ast, NewNs, NsCounterfactual, NsRef, resolve_ns_path};
use slip_kiln::kiln::source::symbol::Symbol;
use slip_kiln::ranges::{Tier, token_range_or_why};
use slip_kiln::sites::{Located, Sites};
use slip_model::edits::{Piece, Reason, tiers};
use slip_model::migrate::MigrateRule;

use super::rows::Site;
use super::world::Side;

/// Bound on a namespace's depth and on a qualifier chain's length.
const MAX_DEPTH: usize = 256;

/// Which written form an edit takes (195-K §2.5, J0's fixed rungs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rung {
    /// Rung 1 for a `Reroot`: the root's own components respelled under `--to`,
    /// nothing else of the name changes (253r §2.3 row 3).
    Reroot,
    /// Rung 1 for a qualified `Spell`: the written qualifier with its changed
    /// components replaced, `::` kept if written.
    Written,
    /// Rung 3: the full path with `::`.
    Full,
}

/// What an edit wrote: its pieces and the rung it took (a rung 1 that can only
/// be written absolutely is counted as rung 3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Spelled {
    pub(super) pieces: Vec<Piece>,
    pub(super) rung: u8,
    /// The anchor carries no key (`Piece::Identifier` without one).
    pub(super) unkeyed: bool,
}

/// One namespace of a view's path, outermost first.
#[derive(Clone, Copy, Debug)]
struct Component {
    /// The namespace (its primary declaration).
    ns: DeclId,
    /// Its name; `None` for an unnamed namespace.
    name: Option<Symbol>,
    inline: bool,
}

/// The namespaces holding `view` (itself included), outermost first: Kiln's
/// `ctx` chain through linkage and `export` blocks to the translation unit
/// (row 108). `None` when the chain meets anything else or never ends.
fn view_path(ast: &Ast, view: DeclId) -> Option<Vec<Component>> {
    let mut out = Vec::new();
    let mut cur = ast.primary_context(ast.redecl_context(view));
    for _ in 0..MAX_DEPTH {
        match ast.decls.get(cur).kind() {
            DeclKind::TranslationUnit => {
                out.reverse();
                return Some(out);
            }
            DeclKind::Namespace => {
                let anon = ast.is_anonymous_namespace(cur);
                let name = if anon { None } else { ast.decls.get(cur).name().as_ident() };
                if !anon && name.is_none() {
                    return None;
                }
                out.push(Component { ns: cur, name, inline: ast.is_inline_namespace(cur) });
                let parent = ast.decls.get(cur).ctx()?;
                cur = ast.primary_context(ast.redecl_context(parent));
            }
            _ => return None,
        }
    }
    None
}

/// The namespace a qualifier component names (its found declaration, an alias
/// followed by Kiln), and whether it was written as an alias.
fn component_namespace(ast: &Ast, d: DeclId) -> Option<(DeclId, bool)> {
    match ast.decls.get(d).kind() {
        DeclKind::Namespace => Some((ast.primary_context(d), false)),
        DeclKind::NamespaceAlias => {
            let t = ast.resolve_alias(d);
            (ast.decls.get(t).kind() == DeclKind::Namespace).then(|| (ast.primary_context(t), true))
        }
        _ => None,
    }
}

/// The written name's components, leader first, and whether `::` leads it.
fn chain(ast: &Ast, anchor: WrittenRefId) -> Result<(Vec<WrittenRefId>, bool), Reason> {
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
            QualLink::Specifier => return Err(Reason::SpellRejected),
        }
    }
    Err(Reason::SpellRejected)
}

/// The inputs of one spelling.
pub(super) struct Ask<'a> {
    pub(super) unit: &'a Unit<'a>,
    pub(super) rule: &'a MigrateRule,
    pub(super) sites: &'a Sites<'a, 'a>,
    /// The anchor row.
    pub(super) anchor: WrittenRefId,
    /// Its claim site (the whole written name, R12).
    pub(super) site: Site,
    /// The namespace declarations each component before the anchor found
    /// (`Classifier::found`), leader first.
    pub(super) qualifiers: Vec<Vec<DeclId>>,
}

/// The pieces of a `Spell` toward `view` on `side` at `rung` (`Written` or
/// `Full`), or of a `Reroot` (`Rung::Reroot`, `view` unread).
///
/// # Errors
///
/// The reason the name is not respelled: [`Reason::SpellRejected`] (the
/// allow-list, row 109, or the path derivation, row 108),
/// [`Reason::CommentInName`] (row 110), [`Reason::UnnamedView`] or
/// [`Reason::InlineView`] (R4).
pub(super) fn spell(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
    rung: Rung,
    side: Side,
    view: DeclId,
) -> Result<Spelled, Reason> {
    let ast = ask.unit.ast();
    let (components, global) = chain(ast, ask.anchor)?;
    if components.len() != ask.qualifiers.len() + 1 {
        return Err(Reason::SpellRejected);
    }
    let (anchor_text, key) = anchor_piece(ask, keys)?;
    only_tokens(ask, &components, global)?;
    let unqualified = components.len() == 1 && !global;
    let (lead, path): (bool, Vec<Vec<u8>>) = match rung {
        Rung::Reroot => reroot(ask, global)?,
        Rung::Written | Rung::Full => {
            let image = image_path(ask, side, view)?;
            let names: Vec<Vec<u8>> = image.iter().map(|c| c.text.clone()).collect();
            let (lead, dropped) = if rung == Rung::Full || unqualified || global {
                (true, 0)
            } else {
                relative(ask, &names)?
            };
            // R4: an inline component the edit writes past is written only where
            // the row wrote it (a component the leader's lookup supplies is not
            // passed over). Any other is `inline_view`, always: whether the
            // name as written, or a shorter spelling, still names the same set
            // is lookup (Kiln KR-5), never decided from the sides here (WP-249
            // FR1, MF-1: the route can move with the root).
            let written: Vec<DeclId> = ask
                .qualifiers
                .iter()
                .filter_map(|set| one_namespace(ast, set).map(|(ns, _)| ns))
                .collect();
            if image[dropped..].iter().any(|c| c.inline && !written.contains(&c.ns)) {
                return Err(Reason::InlineView);
            }
            (lead, names[dropped..].to_vec())
        }
    };
    let rung_n = match (rung, lead && !global) {
        (Rung::Reroot, _) | (Rung::Written, false) => 1,
        (Rung::Written, true) | (Rung::Full, _) => 3,
    };
    let mut pieces = Vec::with_capacity(path.len() * 2 + 2);
    if lead {
        pieces.push(Piece::Literal(b"::".to_vec()));
    }
    for comp in path {
        pieces.push(Piece::Identifier { text: comp, key: None });
        pieces.push(Piece::Literal(b"::".to_vec()));
    }
    let unkeyed = key.is_none();
    pieces.push(match key {
        Some(key) => Piece::Spelled { key, text: anchor_text },
        None => Piece::Identifier { text: anchor_text, key: None },
    });
    Ok(Spelled { pieces, rung: rung_n, unkeyed })
}

/// The anchor's identifier (its found declaration's name, from Kiln's
/// interner) and the key of the entity it denotes, after the allow-list's token
/// check (row 109).
fn anchor_piece(
    ask: &Ask<'_>,
    keys: &mut Keys<'_>,
) -> Result<(Vec<u8>, Option<slip_model::Digest>), Reason> {
    let ast = ask.unit.ast();
    let r = ast.written_refs.get(ask.anchor);
    let named = r.found.or(r.entity).ok_or(Reason::SpellRejected)?;
    let sym = ast.decls.get(named).name().as_ident().ok_or(Reason::SpellRejected)?;
    let text = ast.symbols().as_str(sym).as_bytes().to_vec();
    let (file, lo, hi) = ask.site;
    match ask.sites.name_token(r.range, &text) {
        Located::At { file: f, lo: l, hi: h, tier: tiers::T0, macro_site: None }
            if f == file && h == u64::from(hi) && l >= u64::from(lo) => {}
        _ => return Err(Reason::SpellRejected),
    }
    // A name with no qualifier: its token is the whole site (no `~`, no
    // `template`, nothing else to keep).
    if !matches!(r.qualifier.link(), QualLink::Entry(_) | QualLink::Global)
        && !matches!(
            ask.sites.name_token(r.range, &text),
            Located::At { lo: l, .. } if l == u64::from(lo)
        )
    {
        return Err(Reason::SpellRejected);
    }
    let key = r.entity.and_then(|e| keys.key_id(slip_kiln::written::origin(ask.unit, e)).ok());
    Ok((text, key))
}

/// Row 110 (WP-249 FR1): the claim site holds the name's recorded tokens and,
/// between them, only `::` and blanks. Kiln records each component's token
/// (`range`) and a leading `::` (the site's start), but neither the `::`
/// between components nor any comment or line splice; a respelling replaces
/// the whole site, so anything else there (`a::/*c*/b`, `a /*c*/ :: b`) would
/// be dropped. This never decides where a token is: the components' ranges are
/// Kiln's (`token_range_or_why`), and a gap that is not exactly `::` once
/// blanks are set aside is refused, whatever it holds.
fn only_tokens(ask: &Ask<'_>, components: &[WrittenRefId], global: bool) -> Result<(), Reason> {
    let ast = ask.unit.ast();
    let (file, lo, hi) = ask.site;
    let text = ask.unit.sm().text(file).as_bytes();
    let mut ranges = Vec::with_capacity(components.len());
    for &c in components {
        match token_range_or_why(ask.unit, ast.written_refs.get(c).range) {
            Ok(r) if r.file == file && r.tier == Tier::File && lo <= r.lo && r.hi <= hi => {
                ranges.push((r.lo, r.hi));
            }
            _ => return Err(Reason::SpellRejected),
        }
    }
    let gap_is = |a: u32, b: u32, want: &[u8]| -> bool {
        let Some(bytes) = text.get(a as usize..b as usize) else { return false };
        let kept: Vec<u8> =
            bytes.iter().copied().filter(|c| !c.is_ascii_whitespace()).collect();
        kept == want
    };
    let lead: &[u8] = if global { b"::" } else { b"" };
    let mut at = lo;
    for (i, &(clo, chi)) in ranges.iter().enumerate() {
        let want = if i == 0 { lead } else { b"::" };
        if clo < at || !gap_is(at, clo, want) {
            return Err(Reason::CommentInName);
        }
        at = chi;
    }
    if at != hi {
        return Err(Reason::SpellRejected);
    }
    Ok(())
}

/// The single namespace a qualifier component's found set names, if one.
fn one_namespace(ast: &Ast, set: &[DeclId]) -> Option<(DeclId, bool)> {
    let mut out: Option<(DeclId, bool)> = None;
    for &d in set {
        let (ns, alias) = component_namespace(ast, d)?;
        match out {
            Some((n, _)) if n != ns => return None,
            Some((n, a)) => out = Some((n, a || alias)),
            None => out = Some((ns, alias)),
        }
    }
    out
}

/// A component of the image path: the namespace it names now (`None` for a
/// namespace `--to` creates) and its text.
struct ImageComponent {
    ns: DeclId,
    text: Vec<u8>,
    inline: bool,
}

/// The view's path in the image (row 108): its own names for a view that
/// stays (`S`) or is outside the root (`Out`); `--to` and the names below the
/// root for a view that moves (`M`). Accepted only when `resolve_ns_path`
/// names the view by it from the translation unit.
fn image_path(ask: &Ask<'_>, side: Side, view: DeclId) -> Result<Vec<ImageComponent>, Reason> {
    let ast = ask.unit.ast();
    let path = view_path(ast, view).ok_or(Reason::SpellRejected)?;
    if path.iter().any(|c| c.name.is_none()) {
        return Err(Reason::UnnamedView);
    }
    let text = |c: &Component| -> Vec<u8> {
        c.name.map(|s| ast.symbols().as_str(s).as_bytes().to_vec()).unwrap_or_default()
    };
    let target = NsRef::Real(ast.primary_context(ast.redecl_context(view)));
    match side {
        Side::S | Side::Out => {
            let syms: Vec<Symbol> = path.iter().filter_map(|c| c.name).collect();
            let got = resolve_ns_path(ast, &NsCounterfactual::NONE, NsRef::Real(ast.tu), &syms)
                .map_err(|_| Reason::SpellRejected)?;
            if got != Some(target) {
                return Err(Reason::SpellRejected);
            }
            Ok(path
                .iter()
                .map(|c| ImageComponent { ns: c.ns, text: text(c), inline: c.inline })
                .collect())
        }
        Side::M => {
            let from = &ask.rule.from;
            let to = &ask.rule.to;
            // The root's position on the view's path: the view is the root or
            // under it.
            if path.len() < from.len()
                || path[..from.len()].iter().zip(from).any(|(c, f)| text(c) != *f)
            {
                return Err(Reason::SpellRejected);
            }
            let below = &path[from.len()..];
            // The image's components: `--to` (which names no namespace of the
            // unit's path), then the ones below the root.
            let mut syms: Vec<Symbol> = to
                .iter()
                .map(|t| std::str::from_utf8(t).map(|s| ast.symbols().intern(s)))
                .collect::<Result<_, _>>()
                .map_err(|_| Reason::SpellRejected)?;
            syms.extend(below.iter().filter_map(|c| c.name));
            let empty = resolve_ns_path(ast, &NsCounterfactual::NONE, NsRef::Real(ast.tu), &syms)
                .map_err(|_| Reason::SpellRejected)?;
            if empty.is_none() {
                admit_moved(ast, &path, from.len(), &syms[..to.len()], &syms, target)?;
            }
            // `--to`'s components are never inline here: the root keeps its own
            // inline-ness (WB1) and is not one of the view's written components.
            let mut out: Vec<ImageComponent> = to
                .iter()
                .map(|t| ImageComponent { ns: ast.tu, text: t.clone(), inline: false })
                .collect();
            out.extend(below.iter().map(|c| ImageComponent {
                ns: c.ns,
                text: text(c),
                inline: c.inline,
            }));
            Ok(out)
        }
    }
}

/// Admits a moved view's image path when it names no namespace of the unit
/// yet: under the counterfactual that creates the missing components of
/// `--to` and gives it the root's child on the view's path (or, for the root
/// itself, the new `--to`), the path must name the view (or `--to`).
fn admit_moved(
    ast: &Ast,
    path: &[Component],
    root_len: usize,
    to: &[Symbol],
    image: &[Symbol],
    target: NsRef,
) -> Result<(), Reason> {
    let tu = NsRef::Real(ast.tu);
    // The longest prefix of `--to` that exists.
    let mut parent = tu;
    let mut new_ns: Vec<NewNs> = Vec::new();
    for (i, &sym) in to.iter().enumerate() {
        if new_ns.is_empty() {
            let got = resolve_ns_path(ast, &NsCounterfactual::NONE, tu, &to[..=i])
                .map_err(|_| Reason::SpellRejected)?;
            if let Some(n) = got {
                parent = n;
                continue;
            }
        }
        new_ns.push(NewNs { parent, name: sym, inline: false });
        parent = NsRef::New(u32::try_from(new_ns.len() - 1).map_err(|_| Reason::SpellRejected)?);
    }
    let to_ref = parent;
    let rehome: Vec<(DeclId, NsRef)> =
        path.get(root_len).map(|child| vec![(child.ns, to_ref)]).unwrap_or_default();
    let expected = if path.len() == root_len { to_ref } else { target };
    let cf = NsCounterfactual { new_ns: &new_ns, rehome_ns: &rehome, add: &[], remove: &[] };
    match resolve_ns_path(ast, &cf, tu, image) {
        Ok(Some(got)) if got == expected => Ok(()),
        _ => Err(Reason::SpellRejected),
    }
}

/// Rung 1 of a qualified `Spell` not led by `::`: when the written leader
/// names the root or a namespace above it (`legacy::…`, `outer::legacy::…`:
/// rooted by its spelling), the image path without the path of the namespace
/// that holds the leader, when the image path starts with it (only the
/// changed components replaced); else the absolute form (`lead`), counted as
/// rung 3. A leader below the root, an alias or no namespace takes the
/// absolute form: its lookup starts at the holder, whose scope the move may
/// change (the reference rewriter's rule; review `detail` on both sides).
fn relative(ask: &Ask<'_>, image: &[Vec<u8>]) -> Result<(bool, usize), Reason> {
    let ast = ask.unit.ast();
    let Some((c0, alias)) = ask.qualifiers.first().and_then(|set| one_namespace(ast, set)) else {
        return Ok((true, 0));
    };
    if alias {
        return Ok((true, 0));
    }
    let leader_path = view_path(ast, c0).ok_or(Reason::SpellRejected)?;
    if leader_path.iter().any(|c| c.name.is_none()) {
        return Ok((true, 0));
    }
    let leader_names: Vec<Vec<u8>> = leader_path
        .iter()
        .filter_map(|c| c.name.map(|s| ast.symbols().as_str(s).as_bytes().to_vec()))
        .collect();
    if leader_names.len() > ask.rule.from.len()
        || ask.rule.from[..leader_names.len()] != leader_names[..]
    {
        return Ok((true, 0));
    }
    let base: Vec<Vec<u8>> = leader_names[..leader_names.len() - 1].to_vec();
    if image.len() > base.len() && image[..base.len()] == base[..] {
        Ok((false, base.len()))
    } else {
        Ok((true, 0))
    }
}

/// Rung 1 of a `Reroot`: the written components that name the root and the
/// namespaces above it, replaced by `--to` relative to where the leader is
/// looked up (or absolutely when `--to` is not under it, or `::` was
/// written); the components after the root re-emitted from their namespaces'
/// own names.
fn reroot(ask: &Ask<'_>, global: bool) -> Result<(bool, Vec<Vec<u8>>), Reason> {
    let ast = ask.unit.ast();
    let from = &ask.rule.from;
    let to = &ask.rule.to;
    let mut named: Vec<DeclId> = Vec::with_capacity(ask.qualifiers.len());
    for set in &ask.qualifiers {
        match one_namespace(ast, set) {
            Some((ns, false)) => named.push(ns),
            // An alias, or a component naming no one namespace: not respelled.
            _ => return Err(Reason::SpellRejected),
        }
    }
    let paths: Vec<Vec<Component>> = named
        .iter()
        .map(|&ns| view_path(ast, ns).ok_or(Reason::SpellRejected))
        .collect::<Result<_, _>>()?;
    let text = |c: &Component| -> Option<Vec<u8>> {
        c.name.map(|s| ast.symbols().as_str(s).as_bytes().to_vec())
    };
    // The component that names the root.
    let j = paths
        .iter()
        .position(|p| {
            p.len() == from.len() && p.iter().zip(from).all(|(c, f)| text(c).as_ref() == Some(f))
        })
        .ok_or(Reason::SpellRejected)?;
    // Components 0..=j name `from[len - (j + 1)..]`, each the previous one's
    // child.
    if j + 1 > from.len() {
        return Err(Reason::SpellRejected);
    }
    for i in 1..=j {
        let parent = paths[i].len().checked_sub(2).map(|k| paths[i][k].ns);
        if parent != Some(named[i - 1]) {
            return Err(Reason::SpellRejected);
        }
    }
    let base = &from[..from.len() - (j + 1)];
    let (lead, mut out) = if global || !to.starts_with(base) {
        (true, to.clone())
    } else {
        (false, to[base.len()..].to_vec())
    };
    if out.is_empty() {
        return Err(Reason::SpellRejected);
    }
    for (i, p) in paths.iter().enumerate().skip(j + 1) {
        let parent = p.len().checked_sub(2).map(|k| p[k].ns);
        if parent != Some(named[i - 1]) {
            return Err(Reason::SpellRejected);
        }
        let last = p.last().ok_or(Reason::SpellRejected)?;
        out.push(text(last).ok_or(Reason::UnnamedView)?);
    }
    Ok((lead, out))
}
