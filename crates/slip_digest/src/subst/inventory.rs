//! THROWAWAY: the declarations that an associated namespace has of a
//! looked-up name at the END of the unit, in place of the namespace's own
//! key. Without a record of the front end for what a compiler that goes on
//! after a failure may still try: that is a stated limit.

use std::sync::Arc;

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::{DeclKind, NamespaceData};
use slip_kiln::kiln::ast::names::DeclName;
use slip_kiln::kiln::ast::written_refs::{SubstKeyId, SubstRef};

use crate::keys::KeyRes;
use crate::stream::Stream;
use crate::walk::{FastMap, Walk};

/// The unit's declarations by namespace and name, and the inline
/// namespaces by parent.
#[derive(Default)]
struct Table {
    decls: FastMap<(DeclId, DeclName), Vec<DeclId>>,
    inline: FastMap<DeclId, Vec<DeclId>>,
}

/// What the walk keeps for this module.
#[derive(Default)]
pub(crate) struct State {
    table: Option<Arc<Table>>,
    keys: FastMap<DeclId, Vec<u8>>,
}

fn table(w: &mut Walk<'_>) -> Arc<Table> {
    if let Some(t) = &w.inventory.table {
        return Arc::clone(t);
    }
    let ast = w.ast;
    let mut t = Table::default();
    for d in ast.decls.ids() {
        let kind = ast.decls.get(d).kind();
        if kind == DeclKind::Namespace {
            if ast.decls.namespace(d).is_some_and(|n| n.flags & NamespaceData::INLINE != 0)
                && let Some(p) = ast.semantic_parent(d)
            {
                let (p, d) = (w.entity(p), w.entity(d));
                let all = t.inline.entry(p).or_default();
                if !all.contains(&d) {
                    all.push(d);
                }
            }
            continue;
        }
        if !matches!(
            kind,
            DeclKind::Function
                | DeclKind::FunctionTemplate
                | DeclKind::Var
                | DeclKind::VarTemplate
                | DeclKind::CXXRecord
                | DeclKind::ClassTemplate
                | DeclKind::Enum
                | DeclKind::Typedef
                | DeclKind::TypeAlias
                | DeclKind::TypeAliasTemplate
                | DeclKind::Concept
                | DeclKind::BuiltinTemplate
                | DeclKind::UsingShadow
        ) || ast.spec_info(d).is_some()
        {
            continue;
        }
        let Some(p) = ast.semantic_parent(d) else { continue };
        if !matches!(ast.decls.get(p).kind(), DeclKind::Namespace | DeclKind::TranslationUnit) {
            continue;
        }
        let name = ast.decls.get(ast.strip_shadow(d)).name();
        let e = if kind == DeclKind::UsingShadow { d } else { w.entity(d) };
        let all = t.decls.entry((w.entity(p), name)).or_default();
        if !all.contains(&e) {
            all.push(e);
        }
    }
    let t = Arc::new(t);
    w.inventory.table = Some(Arc::clone(&t));
    t
}

fn key(w: &mut Walk<'_>, d: DeclId) -> Vec<u8> {
    if let Some(k) = w.inventory.keys.get(&d) {
        return k.clone();
    }
    let shadow = w.ast.decls.get(d).kind() == DeclKind::UsingShadow;
    let e = w.entity(w.ast.strip_shadow(d));
    let mut s = Stream::new();
    s.uv(u64::from(shadow));
    if let KeyRes::Key { id, .. } = w.key(e) {
        s.digest(&id);
    }
    let k = s.as_bytes().to_vec();
    w.inventory.keys.insert(d, k.clone());
    k
}

/// The names of the row's lookup (none: not known) and what its
/// namespaces, with the inline ones in them, declare of these names.
fn items(w: &mut Walk<'_>, row: &SubstRef) -> (Vec<DeclName>, Vec<(Vec<u8>, DeclId)>) {
    let ast = w.ast;
    let names: Vec<_> = match row.routes {
        Some(r) => ast.written_refs.lookup_names_of(r).to_vec(),
        None => row
            .found
            .or(row.entity)
            .map(|d| ast.decls.get(ast.strip_shadow(d)).name())
            .into_iter()
            .collect(),
    };
    let mut out = Vec::new();
    if let Some(id) = row.adl {
        let t = table(w);
        let mut todo: Vec<_> =
            ast.written_refs.adl_set_of(id).namespaces().iter().map(|&n| w.entity(n)).collect();
        let mut seen = Vec::new();
        while let Some(ns) = todo.pop() {
            if seen.contains(&ns) {
                continue;
            }
            seen.push(ns);
            todo.extend(t.inline.get(&ns).into_iter().flatten());
            for &n in &names {
                for &d in t.decls.get(&(ns, n)).into_iter().flatten() {
                    out.push((key(w, d), d));
                }
            }
        }
    }
    out.sort();
    out.dedup_by(|a, b| a.0 == b.0);
    (names, out)
}

/// The row's inventory, written.
pub(super) fn write(w: &mut Walk<'_>, s: &mut Stream, row: &SubstRef) {
    let (_, items) = items(w, row);
    s.count(items.len());
    for (k, _) in &items {
        s.bytes(k);
    }
}

/// Whether the inventories stand for the namespaces of attempt `id`: the
/// routes of the failing row are complete and name every declaration of
/// its inventory, every associated class has all its bases among the
/// associated classes, and every row's names are known.
pub(super) fn stands(w: &mut Walk<'_>, id: SubstKeyId) -> bool {
    if w.probe != 0 || crate::local::numbering_mode(w) {
        return false;
    }
    let ast = w.ast;
    let refs = &ast.written_refs;
    let failing = refs.subst_fail(id).and_then(|f| f.entry);
    for row in refs.subst_rows(id) {
        let Some(set) = row.adl else { continue };
        let (names, items) = items(w, row);
        if names.is_empty() {
            return false;
        }
        if Some(row.entry) == failing {
            let seen: Vec<_> = row
                .routes
                .map_or(&[][..], |r| refs.routes_of(r))
                .iter()
                .map(|r| w.entity(ast.strip_shadow(r.found)))
                .collect();
            if !refs.subst_routes_complete(row)
                || !items.iter().all(|&(_, d)| seen.contains(&w.entity(ast.strip_shadow(d))))
            {
                return false;
            }
        }
        let classes: Vec<_> = refs.adl_set_of(set).classes().iter().map(|&c| w.entity(c)).collect();
        for &c in &classes {
            let Some(def) = ast.definition(c) else { continue };
            let known = ast
                .decls
                .bases(def, &ast.lists)
                .all(|b| ast.types.as_record(b.ty).is_some_and(|r| classes.contains(&w.entity(r))));
            if !known {
                return false;
            }
        }
    }
    true
}
