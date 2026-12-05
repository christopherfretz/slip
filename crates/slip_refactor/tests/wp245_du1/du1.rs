//! WP-245 (DU-1, design 232r §3.4): the reference render's use of
//! [`slip_refactor::relocate::directives::directive_keep`].
//!
//! Each observer's parse records, from Kiln's written references, every reference in an
//! owned file found through a using-directive path (`udir_path`, Kiln `spec/ast.md`
//! §18.16.4), with each directive's position and nominee from Kiln's decl records. The
//! render places each directive and the use on their side (positional, 232r Rule C: the
//! side the reference render's own M1/M3 edits put the text on) and asks `directive_keep`
//! whether the name is kept; R4 and R3 write it qualified from the global namespace, and
//! `Split` (`operator_split`) and `FailClosed` (`path_fail_closed`) leave it as written and
//! are reported.
//!
//! Nothing here reads text for `using namespace` or re-runs lookup: positions, nominees,
//! paths and referents are Kiln's.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{QualLink, WrittenRefId};
use slip_kiln::kiln::source::{Loc, Span};
use slip_kiln::written::{DetailedRef, DirectivePath, Role, all_written_refs};
use slip_model::migrate::{BlockDecision, BlockDisposition, MigrateRule};
use slip_model::transform::{FileClass, Ownership};
use slip_refactor::relocate::directives::{
    DirectiveKeep, NameCtx, NameForm, PathLink, PathView, Side, directive_keep,
};

use super::{Done, Mark, Views, mark_text, ns_str};

/// A directive of a row's path, as Kiln records it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DirLink {
    /// The file and byte offset of the directive (its expansion, for a macro-written one).
    pub file: Vec<u8>,
    pub at: usize,
    /// The namespace the directive is a member of (`""`: the global namespace); `None`
    /// for a block-scope directive.
    pub scope: Option<String>,
    /// The namespace it nominates, pre-image.
    pub nominee: String,
    /// Its nominee is written from the global namespace or through the rule root's first
    /// component (`::x`, `legacy::in`): it names the pre-image namespace wherever the
    /// directive ends.
    pub anchored: bool,
    /// The nominee's written name (`first..hi`) in `file`, when it is file text: a mark
    /// over it respells what the directive nominates.
    pub nominee_span: Option<(usize, usize)>,
}

/// A reference in an owned file found through a using-directive path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[allow(clippy::struct_excessive_bools, reason = "one flag per fact the render reads off the row")]
pub(crate) struct UdirRow {
    pub file: Vec<u8>,
    /// The first token of the written name and the end of the name.
    pub first: usize,
    pub lo: usize,
    pub hi: usize,
    /// The name and its first token are file text, not a macro expansion.
    pub writable: bool,
    pub operator: bool,
    pub qualified: bool,
    pub first_ident: Vec<u8>,
    /// The namespace enclosing the use (`""`: the global namespace).
    pub use_ns: String,
    /// The referent's display name (parameters and template arguments cut).
    pub referent: String,
    /// Its whole display name (the ownership facts' name of its unit).
    pub referent_display: String,
    /// Where its definition (else its declaration) is written: a unit with no key ends on
    /// the side of its text.
    pub referent_at: Option<(Vec<u8>, usize)>,
    /// The namespace the referent is a member of.
    pub referent_ns: String,
    pub referent_is_ns: bool,
    pub fail_closed: bool,
    /// A directive of the path the render cannot place (never kept: `Split`).
    pub unplaced: bool,
    pub links: Vec<DirLink>,
}

/// What one observer's parse records for DU-1.
#[derive(Clone, Debug, Default)]
pub(crate) struct Collected {
    pub rows: BTreeSet<UdirRow>,
    /// `(namespace, identifier)` of every declaration in a namespace under the rule's
    /// destination, pre-image: what can capture a name whose use moves there.
    pub dest: BTreeSet<(String, Vec<u8>)>,
}

impl Collected {
    pub(crate) fn merge(&mut self, o: Collected) {
        self.rows.extend(o.rows);
        self.dest.extend(o.dest);
    }
}

/// The display name of `d`, a trailing parameter list and template arguments cut (an
/// unnamed namespace's or class's `(…)` component kept: such a name cannot be written).
fn name_of(ast: &Ast, d: DeclId) -> String {
    let mut n = slip_digest::display_name(ast, d);
    if n.ends_with(')') {
        let mut depth = 0usize;
        let mut cut = None;
        for (i, c) in n.char_indices().rev() {
            match c {
                ')' => depth += 1,
                '(' => {
                    depth -= 1;
                    if depth == 0 {
                        cut = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        if let Some(i) = cut
            && i > 0
            && !n[..i].ends_with("::")
        {
            n.truncate(i);
        }
    }
    if !n.contains("operator") {
        let cut = n.find('<').unwrap_or(n.len());
        n.truncate(cut);
    }
    n
}

/// The namespace that `d` (a declaration or a scope) lies in, walking out through every
/// enclosing declaration (`""`: the global namespace).
fn namespace_of(ast: &Ast, d: Option<DeclId>) -> String {
    let mut cur = d;
    for _ in 0..64 {
        let Some(c) = cur else { return String::new() };
        match ast.decls.get(c).kind() {
            DeclKind::Namespace => return name_of(ast, c),
            DeclKind::TranslationUnit => return String::new(),
            _ => cur = ast.decls.get(c).ctx(),
        }
    }
    String::new()
}

/// The namespace a directive is a member of, through linkage and export blocks; `None`
/// at block scope.
fn directive_scope(ast: &Ast, d: DeclId) -> Option<String> {
    let mut cur = ast.decls.get(d).ctx();
    for _ in 0..64 {
        let Some(c) = cur else { return Some(String::new()) };
        match ast.decls.get(c).kind() {
            DeclKind::LinkageSpec | DeclKind::Export => cur = ast.decls.get(c).ctx(),
            DeclKind::Namespace => return Some(name_of(ast, c)),
            DeclKind::TranslationUnit => return Some(String::new()),
            _ => return None,
        }
    }
    None
}

/// The identifier at a Kiln token start (after a leading `::`).
fn ident_at(text: &[u8], at: usize) -> Vec<u8> {
    let mut i = at;
    if text[i..].starts_with(b"::") {
        i += 2;
    }
    let j = text[i..]
        .iter()
        .position(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
        .map_or(text.len(), |k| i + k);
    text[i..j].to_vec()
}

/// Where a row's name is written: the name, its first component, its role and enclosing
/// declaration; `spelled` is false when the first component is not an entry's name.
struct Site {
    name: Span,
    first: Loc,
    role: Role,
    enclosing: Option<DeclId>,
    spelled: bool,
}

impl Site {
    fn of(r: &DetailedRef) -> Site {
        Site { name: r.name, first: r.first, role: r.role, enclosing: r.enclosing, spelled: true }
    }

    /// A dependent entry's site, its first component read off the qualifier links.
    fn of_entry(ast: &Ast, id: WrittenRefId) -> Site {
        let e = ast.written_refs.get(id);
        let (mut first, mut spelled) = (e.range.lo, true);
        let mut link = e.qualifier.link();
        let mut hops = 0;
        while let QualLink::Entry(q) = link {
            let qe = ast.written_refs.get(q);
            first = qe.range.lo;
            link = qe.qualifier.link();
            hops += 1;
            if hops > 64 {
                spelled = false;
                break;
            }
        }
        if !matches!(link, QualLink::None) {
            spelled = false;
        }
        Site { name: e.range, first, role: e.role, enclosing: e.enclosing, spelled }
    }
}

/// Records the DU-1 rows of one parsed unit (owned files only) and the declarations under
/// the destination.
pub(crate) fn collect(unit: &Unit<'_>, rule: &MigrateRule, own: &Ownership) -> Collected {
    let ast = unit.ast();
    let sm = unit.sm();
    let to_full = ns_str(&rule.to);
    let from_first = String::from_utf8_lossy(&rule.from[0]).into_owned();
    // A position's file and offset; a macro location at its expansion when `expand`.
    let place = |loc: Loc, expand: bool| -> Option<(Vec<u8>, usize, &[u8])> {
        let l = if loc.is_macro() {
            if !expand {
                return None;
            }
            sm.expansion_loc(loc)
        } else {
            loc
        };
        let (f, o) = sm.offset_of(l)?;
        Some((unit.real_path(f)?.to_vec(), o as usize, sm.text(f).as_bytes()))
    };
    let refs = all_written_refs(unit);
    // The nominee row of each directive (`Role::UsingDirective`, enclosed by it).
    let mut nominee_rows: BTreeMap<DeclId, (bool, Loc, Loc)> = BTreeMap::new();
    for r in &refs {
        if r.role == Role::UsingDirective
            && let Some(d) = r.enclosing
        {
            nominee_rows.insert(d, (r.global, r.first, r.name.hi));
        }
    }
    let mut out = Collected::default();
    // Every main-table row with a path, and every per-specialisation row with one (a
    // dependent name's path is its specialisations', Kiln §18.16.4): `(site, referent,
    // fail closed, directives)`. A dependent entry has no referent, so it is not among
    // `refs`: its site is read off the entry (its qualifier chain gives the first
    // component; a chain ending at `::` or a specifier is not rewritten here).
    let mut sources: Vec<(Site, DeclId, bool, Vec<DeclId>)> = Vec::new();
    let by_id: BTreeMap<WrittenRefId, &DetailedRef> = refs.iter().map(|r| (r.id, r)).collect();
    for r in &refs {
        if r.udir_path != DirectivePath::Absent {
            let path = r.udir_path.directives(ast).to_vec();
            sources.push((Site::of(r), r.referent, r.udir_path.is_fail_closed(), path));
        }
    }
    for (_, spec) in ast.written_refs.specs() {
        let status = DirectivePath::from_kiln(ast.spec_udir_path_status(spec));
        if status == DirectivePath::Absent {
            continue;
        }
        let Some(entity) = spec.entity else { continue };
        let site = match by_id.get(&spec.entry) {
            Some(r) => Site::of(r),
            None => Site::of_entry(ast, spec.entry),
        };
        sources.push((site, entity, status.is_fail_closed(), ast.spec_udir_path(spec).to_vec()));
    }
    for (r, referent, fail_closed, path) in sources {
        let Some((file, lo, text)) = place(r.name.lo, true) else { continue };
        if own.class(&file) != FileClass::Owned {
            continue;
        }
        let writable = r.spelled && !r.name.lo.is_macro() && !r.first.is_macro();
        let (first, hi) = if writable {
            (place(r.first, false).map_or(lo, |p| p.1), place(r.name.hi, false).map_or(lo, |p| p.1))
        } else {
            (lo, lo)
        };
        let operator = r.role == Role::Operator;
        // The referent's unit: a specialisation is named by its template.
        let referent = slip_kiln::written::origin(unit, referent);
        let referent_is_ns = matches!(
            ast.decls.get(referent).kind(),
            DeclKind::Namespace | DeclKind::NamespaceAlias
        );
        let mut links = Vec::new();
        let mut unplaced = false;
        for &d in &path {
            // An unnamed namespace's implicit directive has no text of its own: it is
            // placed with the namespace's opening (Kiln's decl location of the nominee).
            let placed = place(ast.decls.get(d).loc(), true)
                .or_else(|| ast.using_target(d).and_then(|t| place(ast.decls.get(t).loc(), true)));
            let Some((dfile, at, dtext)) = placed else {
                unplaced = true;
                continue;
            };
            let nominee = ast.using_target(d).map_or_else(String::new, |t| name_of(ast, t));
            let row = nominee_rows.get(&d).copied();
            let anchored = row.is_some_and(|(global, f, _)| {
                global
                    || place(f, false)
                        .is_some_and(|(_, o, _)| ident_at(dtext, o) == from_first.as_bytes())
            });
            let nominee_span =
                row.and_then(|(_, f, h)| Some((place(f, false)?.1, place(h, false)?.1)));
            links.push(DirLink {
                file: dfile,
                at,
                scope: directive_scope(ast, d),
                nominee,
                anchored,
                nominee_span,
            });
        }
        out.rows.insert(UdirRow {
            file,
            first,
            lo,
            hi,
            writable,
            operator,
            qualified: writable && first != lo,
            first_ident: if operator || !writable { Vec::new() } else { ident_at(text, first) },
            use_ns: namespace_of(ast, r.enclosing),
            referent: name_of(ast, referent),
            referent_display: slip_digest::display_name(ast, referent),
            referent_at: place(
                ast.decls.get(ast.definition(referent).unwrap_or(referent)).loc(),
                true,
            )
            .map(|(f, o, _)| (f, o)),
            referent_ns: namespace_of(ast, ast.decls.get(referent).ctx()),
            referent_is_ns,
            fail_closed,
            unplaced,
            links,
        });
    }
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if matches!(node.kind(), DeclKind::UsingDirective | DeclKind::TranslationUnit) {
            continue;
        }
        let ns = namespace_of(ast, node.ctx());
        if !(ns == to_full || ns.starts_with(&format!("{to_full}::"))) {
            continue;
        }
        let n = name_of(ast, d);
        let leaf = n.rsplit("::").next().unwrap_or(&n);
        if !leaf.is_empty() {
            out.dest.insert((ns, leaf.as_bytes().to_vec()));
        }
    }
    out
}

/// What the reference render does with one DU-1 row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Decision {
    pub row: UdirRow,
    pub keep: DirectiveKeep,
    /// The text R4/R3 writes over `first..hi`.
    pub text: Option<String>,
}

fn under(ns: &str, root: &str) -> bool {
    ns == root || ns.strip_prefix(root).is_some_and(|r| r.starts_with("::"))
}

/// The side the reference render puts the text at `off` of `file` on (its M1/M3 edits),
/// `None` outside every relocated root.
fn text_side(blocks: &[BlockDecision], views: &Views, file: &[u8], off: usize) -> Option<Side> {
    let off = off as u64;
    let contains = |o: &BlockDecision, c: &BlockDecision| {
        o.open_offset != c.open_offset && o.body_lo <= c.open_offset && c.close_offset <= o.body_hi
    };
    let root = blocks
        .iter()
        .find(|b| b.body_lo <= off && off < b.body_hi && !blocks.iter().any(|o| contains(o, b)))?;
    let included =
        views.get(&(file.to_vec(), root.open_offset)).is_some_and(|v| v.iter().any(|x| x.1));
    if included || root.disposition == BlockDisposition::AllStayers {
        return Some(Side::Stay);
    }
    // The last wrap edge at or before `off` among the root's Mixed blocks: a run's start
    // reopens the chain on the stay side, its end on the move side.
    let mut last: Option<(u64, Side)> = None;
    for b in blocks.iter().filter(|b| b.open_offset == root.open_offset || contains(root, b)) {
        if b.disposition != BlockDisposition::Mixed {
            continue;
        }
        for r in &b.runs {
            for (at, side) in [(r.lo, Side::Stay), (r.hi, Side::Move)] {
                if at <= off && last.is_none_or(|(l, _)| l <= at) {
                    last = Some((at, side));
                }
            }
        }
    }
    Some(last.map_or(Side::Move, |(_, s)| s))
}

/// Every DU-1 decision of the render for the owned file `file`, rows under a mark left
/// out (the mark requalifies them).
pub(crate) fn decisions(done: &Done, file: &[u8], marks: &[Mark]) -> Vec<Decision> {
    let fx = &done.fx;
    let from_full = ns_str(&fx.rule.from);
    let to_full = ns_str(&fx.rule.to);
    let respell = |ns: &str| -> String {
        if under(ns, &from_full) {
            format!("{to_full}{}", &ns[from_full.len()..])
        } else {
            ns.to_owned()
        }
    };
    let views = fx.views();
    let blocks_of = |f: &[u8]| -> &[BlockDecision] {
        done.out.file_parts.get(f).map_or(&[], |p| p.blocks.as_slice())
    };
    let names = fx.names();
    // Whether a namespace exists post-image on the stay / move side: a view of it or of a
    // namespace nested in it (`namespace inner::deep` opens `inner` too).
    let ns_sides = |ns: &str| -> (bool, bool) {
        let (mut stay, mut mv) = (false, false);
        for ((f, open), v) in &views {
            if !v.iter().any(|(p, _)| under(&ns_str(p), ns)) {
                continue;
            }
            let bl = blocks_of(f);
            match bl.iter().find(|b| b.open_offset == *open) {
                None => stay = true,
                Some(b) => {
                    let mut probe = vec![b.body_lo as usize];
                    for r in &b.runs {
                        probe.extend([r.lo as usize, r.hi as usize]);
                    }
                    for o in probe.into_iter().filter(|&o| (o as u64) < b.body_hi) {
                        match text_side(bl, &views, f, o) {
                            Some(Side::Move) => mv = true,
                            _ => stay = true,
                        }
                    }
                }
            }
        }
        (stay, mv)
    };
    let mut out = Vec::new();
    for row in fx.du.rows.iter().filter(|r| r.file == file) {
        if marks.iter().any(|m| m.lo < row.hi.max(row.lo + 1) && row.first < m.hi) {
            continue;
        }
        let ctx_side = text_side(blocks_of(file), &views, file, row.lo).unwrap_or(Side::Stay);
        let links: Vec<PathLink<String>> = row
            .links
            .iter()
            .map(|l| {
                let scope = l.scope.clone();
                let side = text_side(blocks_of(&l.file), &views, &l.file, l.at).or_else(|| {
                    scope.as_deref().is_some_and(|s| under(s, &from_full)).then_some(Side::Stay)
                });
                let moved = side == Some(Side::Move);
                let inhabits_post = match &scope {
                    Some(s) if moved => respell(s),
                    Some(s) => s.clone(),
                    None => format!("{{block {}}}", l.at),
                };
                let marked = l.nominee_span.and_then(|(a, b)| {
                    let (_, _, ms) = fx.sources.iter().find(|(r, _, _)| fx.path(r) == l.file)?;
                    let m = ms.iter().find(|m| m.lo <= a && b <= m.hi)?;
                    Some(mark_text(done, m).trim_start_matches("::").to_owned())
                });
                let nominates_post = marked.unwrap_or_else(|| {
                    if moved && !l.anchored { respell(&l.nominee) } else { l.nominee.clone() }
                });
                PathLink { side, inhabits_post, nominates_post: Some(nominates_post) }
            })
            .collect();
        let dn = links.last().and_then(|l| l.nominates_post.clone());
        let referent_under_from = under(&row.referent_ns, &from_full)
            || (row.referent_is_ns && under(&row.referent, &from_full));
        let referent_post: Option<String> = if !referent_under_from {
            Some(row.referent_ns.clone())
        } else if row.referent_is_ns {
            let (stay, mv) = ns_sides(&row.referent);
            let (p_stay, p_move) = (row.referent_ns.clone(), respell(&row.referent_ns));
            match (stay, mv) {
                (true, true) if dn.as_deref() == Some(p_move.as_str()) => Some(p_move),
                (true, _) => Some(p_stay),
                (false, true) => Some(p_move),
                (false, false) => None,
            }
        } else {
            let key = names.get(&row.referent_display).copied().or_else(|| {
                let mut hits = names
                    .iter()
                    .filter(|(n, _)| n.split('(').next() == Some(row.referent.as_str()));
                match (hits.next(), hits.next()) {
                    (Some((_, k)), None) => Some(*k),
                    _ => None,
                }
            });
            let moved = match key {
                Some(k) => Some(!done.out.stay_set.contains(&k)),
                None => row
                    .referent_at
                    .as_ref()
                    .map(|(f, o)| text_side(blocks_of(f), &views, f, *o) == Some(Side::Move)),
            };
            moved.map(|m| if m { respell(&row.referent_ns) } else { row.referent_ns.clone() })
        };
        let path = if row.fail_closed { PathView::FailClosed } else { PathView::Complete(&links) };
        let use_post =
            if ctx_side == Side::Move { respell(&row.use_ns) } else { row.use_ns.clone() };
        let capture = |ident: &[u8]| {
            ctx_side == Side::Move
                && fx.du.dest.iter().any(|(ns, n)| n == ident && under(&use_post, ns))
        };
        let form = if row.operator {
            NameForm::Operator
        } else if row.qualified {
            NameForm::Qualified
        } else {
            NameForm::Unqualified
        };
        // A referent in an unnamed namespace or class has no name R4/R3 could write.
        let spellable =
            !row.referent.contains('(') && referent_post.as_ref().is_none_or(|p| !p.contains('('));
        let name = NameCtx {
            side: ctx_side,
            first_ident: &row.first_ident,
            form,
            writable: row.writable && spellable,
        };
        let keep = if row.unplaced {
            DirectiveKeep::Split
        } else {
            directive_keep(path, &name, referent_post.as_ref(), capture)
        };
        let text = matches!(keep, DirectiveKeep::R4 | DirectiveKeep::R3).then(|| {
            let leaf = row.referent.rsplit("::").next().unwrap_or(&row.referent);
            let home = referent_post.clone().unwrap_or_else(|| row.referent_ns.clone());
            if home.is_empty() { format!("::{leaf}") } else { format!("::{home}::{leaf}") }
        });
        out.push(Decision { row: row.clone(), keep, text });
    }
    out
}

/// The render's DU-1 edits for `file`: `(offset, deleted, inserted)`, an edit inside a
/// wider one dropped (the wider one writes the whole name).
pub(crate) fn edits(done: &Done, file: &[u8], marks: &[Mark]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut by_range: BTreeMap<(usize, std::cmp::Reverse<usize>), String> = BTreeMap::new();
    for d in decisions(done, file, marks) {
        if let Some(t) = d.text {
            by_range.insert((d.row.first, std::cmp::Reverse(d.row.hi)), t);
        }
    }
    let mut out: Vec<(usize, usize, Vec<u8>)> = Vec::new();
    let mut end = 0usize;
    for ((lo, std::cmp::Reverse(hi)), t) in by_range {
        if lo < end {
            continue;
        }
        end = hi;
        out.push((lo, hi - lo, t.into_bytes()));
    }
    out
}
