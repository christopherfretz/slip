//! Survey fact kind 29 (Design 11 §1.3). The file's text names these
//! migration units, as recorded by Kiln before planning. A dependency's unit that no
//! owned file writes is none of them (WP-625).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclKind, TemplLinkKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::written_refs::{
    REF_INEXACT, RefLookup, RefRole, WrittenRef, range_fault,
};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::migrate::OwnedRefsFact;

use super::holder::{self, Holder, HolderCache, unit_holding};
use super::members::text_pin;
use super::witness_order::{NamespaceWitness, Site, Witness, first_before, position_order};
use super::{FileCache, NsCache, is_synthetic_or_invalid, unit_key};

#[derive(Default)]
struct FileRefs {
    incomplete: bool,
    units: BTreeSet<Digest>,
}

/// `written` has the units an owned file of this observer writes (kind 3).
pub(super) fn collect(
    unit: &Unit<'_>,
    keys: &mut Keys<'_>,
    ns: &mut NsCache<'_>,
    files: &mut FileCache<'_>,
    written: &HashSet<Digest>,
) -> BTreeMap<Vec<u8>, OwnedRefsFact> {
    let ast = unit.ast();
    let sm = unit.sm();
    let refs = &ast.written_refs;
    let mut reader = Reader {
        ast,
        sm,
        keys,
        ns,
        files,
        params: HolderCache::default(),
        named: HashMap::new(),
        dependencies: HashSet::new(),
        witnesses: HashMap::new(),
    };
    let mut by_id: HashMap<FileId, FileRefs> = HashMap::new();
    let mut units = Vec::new();
    for (id, row) in refs.iter() {
        let starts = owned_locations(sm, reader.files, row.range.lo);
        let ends = if sm.same_entry_distance(row.range.lo, row.range.hi).is_none() {
            owned_locations(sm, reader.files, row.range.hi)
        } else {
            [None, None]
        };
        if starts == [None, None] && ends == [None, None] {
            continue;
        }
        let incomplete = incomplete_range(sm, row);
        units.clear();
        let incomplete = reader.record_named(row, &mut units) || incomplete;
        if let Some(set) = refs.found_at_definition(id) {
            for candidate in set.decls {
                units.extend(reader.named_unit(candidate.decl));
                if candidate.found != candidate.decl {
                    units.extend(reader.named_unit(candidate.found));
                }
            }
        }
        units.retain(|key| written.contains(key) || !reader.dependencies.contains(key));
        if incomplete || !units.is_empty() {
            for file in starts.into_iter().chain(ends).flatten() {
                let facts = by_id.entry(file).or_default();
                facts.incomplete |= incomplete;
                facts.units.extend(units.iter().copied());
            }
        }
    }
    for miss in refs.spec_misses() {
        for file in owned_locations(sm, reader.files, miss.at).into_iter().flatten() {
            by_id.entry(file).or_default().incomplete = true;
        }
    }

    // The same subject path can be represented by more than one FileId.
    let mut by_path: BTreeMap<Vec<u8>, FileRefs> = BTreeMap::new();
    for (file, refs) in by_id {
        if let Some(path) = reader.files.path(file) {
            let facts = by_path.entry(path.to_vec()).or_default();
            facts.incomplete |= refs.incomplete;
            facts.units.extend(refs.units);
        }
    }
    by_path
        .into_iter()
        .map(|(path, refs)| {
            (
                path,
                OwnedRefsFact {
                    incomplete: refs.incomplete,
                    units: refs.units.into_iter().collect(),
                },
            )
        })
        .collect()
}

fn incomplete_range(sm: &SourceManager, row: &WrittenRef) -> bool {
    row.flags & REF_INEXACT != 0 || range_fault(sm, row.range).is_some()
}

/// An exact range stays in one Kiln location entry. Every token in
/// that entry has the same expansion file and the same spelling file
/// (`SourceManager::same_entry_distance`), so the first loc gives both.
/// For a faulty crossing the caller also records the known end's files.
fn owned_locations(sm: &SourceManager, files: &mut FileCache<'_>, at: Loc) -> [Option<FileId>; 2] {
    let owned = |files: &mut FileCache<'_>, loc| {
        sm.offset_of(loc).map(|(file, _)| file).filter(|&file| files.is_owned(file))
    };
    let spelling = owned(files, sm.spelling_loc(at));
    let expansion = at.is_macro().then(|| owned(files, sm.expansion_loc(at))).flatten();
    [spelling, expansion.filter(|&file| Some(file) != spelling)]
}

struct Reader<'u, 'c, 'k, 'n, 'f> {
    ast: &'u Ast,
    sm: &'u SourceManager,
    keys: &'c mut Keys<'k>,
    ns: &'c mut NsCache<'n>,
    files: &'c mut FileCache<'f>,
    params: HolderCache,
    named: HashMap<DeclId, Option<Digest>>,
    /// The keys in `named` of units that are not owned (`spec/verify.md` §2.1). Unless
    /// an owned file writes one too, no rename reaches it and a file that names it asks
    /// for no stay. S1 holds those with an ownership row; a using-declaration, an alias
    /// or a C-linkage function has none, and the fold took it for an owned unit with no
    /// member row (WP-625). It can still be a namespace's witness.
    dependencies: HashSet<Digest>,
    witnesses: HashMap<DeclId, Vec<Witness>>,
}

impl Reader<'_, '_, '_, '_, '_> {
    /// Returns whether a namespace witness has no recorded order relative to the use.
    fn record_named(&mut self, row: &WrittenRef, units: &mut Vec<Digest>) -> bool {
        // All lookup kinds consume Kiln's entity and found records.
        let entity = match row.how {
            RefLookup::None
            | RefLookup::Unqualified
            | RefLookup::Qualified
            | RefLookup::Member
            | RefLookup::Adl
            | RefLookup::Both
            | RefLookup::Builtin
            | RefLookup::Injected => row.entity,
        };
        units.extend(entity.and_then(|d| self.named_unit(d)));
        units.extend(row.found.filter(|&d| Some(d) != entity).and_then(|d| self.named_unit(d)));
        match row.role {
            RefRole::UsingDirective | RefRole::NamespaceAlias => {
                let Some(decl) = entity else {
                    return false;
                };
                match self.namespace_witness(decl, row) {
                    NamespaceWitness::Missing => {}
                    NamespaceWitness::Key(key) => units.push(key),
                    NamespaceWitness::Unordered => return true,
                }
            }
            RefRole::UsingDecl => self.record_using(row, units),
            RefRole::Expr
            | RefRole::Member
            | RefRole::Type
            | RefRole::Template
            | RefRole::Nns
            | RefRole::Base
            | RefRole::MemInit
            | RefRole::Elaborated
            | RefRole::SpecTarget
            | RefRole::Concept
            | RefRole::Designator
            | RefRole::Redecl
            | RefRole::Operator
            | RefRole::UdSuffix
            | RefRole::Label => {}
        }
        false
    }

    fn record_using(&mut self, row: &WrittenRef, units: &mut Vec<Digest>) {
        // Kiln's parser makes the using-declarator the enclosing declaration
        // of this row. The row's entity is its first target; the declaration's
        // shadows record the rest of the named set, including overloads.
        if let Some(using) = holder::using_decl_of_row(self.ast, row) {
            for named in self.ast.using_named(using) {
                units.extend(self.named_unit(named.target));
                if let Some(shadow) = self.ast.shadow_named(named.shadow) {
                    units.extend(self.named_unit(shadow));
                }
            }
        }
    }

    fn named_unit(&mut self, decl: DeclId) -> Option<Digest> {
        if let Some(&key) = self.named.get(&decl) {
            return key;
        }
        let ast = self.ast;
        let owner = ast.shadow_using(decl).unwrap_or(decl);
        let key = if ast.decls.get(owner).kind() != DeclKind::Namespace
            && self.ns.under_from(ast, owner)
            && let Holder::Unit(unit) = unit_holding(ast, self.keys, &mut self.params, owner)
            && self.ns.under_from(ast, unit)
        {
            // A name that a `using enum` introduces is its declaration's text (WP-625),
            // held where a members fact has the declaration.
            let introduced = unit != decl && ast.decls.get(unit).kind() == DeclKind::UsingEnum;
            let key = if introduced {
                text_pin(ast, self.keys, unit).map(|(id, _)| id)
            } else {
                unit_key(ast, self.sm, self.keys, self.files, unit)
            };
            if introduced || !self.keys.owned(unit) {
                self.dependencies.extend(key);
            }
            key
        } else {
            None
        };
        self.named.insert(decl, key);
        key
    }

    fn namespace_witness(&mut self, decl: DeclId, row: &WrittenRef) -> NamespaceWitness {
        let ast = self.ast;
        let namespace = ast.resolve_alias(decl);
        let candidates = if ast.decls.get(namespace).kind() == DeclKind::Namespace
            && self.ns.under_from(ast, namespace)
        {
            if !self.witnesses.contains_key(&namespace) {
                let candidates = self.namespace_units(namespace);
                self.witnesses.insert(namespace, candidates);
            }
            self.witnesses[&namespace].as_slice()
        } else {
            &[]
        };
        first_before(&position_order(self.sm), candidates, Site::at(row.range.lo))
    }

    fn namespace_units(&mut self, namespace: DeclId) -> Vec<Witness> {
        let ast = self.ast;
        let mut openings: Vec<_> = ast.redecls_of(namespace).collect();
        let mut witnesses = Vec::new();
        // Follow lexical members. A unit in a nested opening also keeps
        // the outer namespace open, while an out-of-line declaration does not.
        while let Some(opening) = openings.pop() {
            for d in ast.members(opening) {
                if is_synthetic_or_invalid(ast, d) {
                    continue;
                }
                let node = ast.decls.get(d);
                if matches!(
                    node.kind(),
                    DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export
                ) {
                    openings.push(d);
                    continue;
                }
                if matches!(ast.templ_link(d).get(), Some((TemplLinkKind::Pattern, _))) {
                    continue;
                }
                if let Some(key) = self.named_unit(d) {
                    witnesses.push(Witness::new(node.loc(), key));
                }
            }
        }
        witnesses
    }
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::written_refs::{RangeFault, RefQualifier};
    use slip_kiln::kiln::source::Span;

    use super::*;

    #[test]
    fn wp333_faulty_written_range_without_an_inexact_flag_is_incomplete() {
        let sm = SourceManager::new();
        let file = sm.add_virtual("name.h", "int name;\n".into()).unwrap();
        let at = sm.loc(file, 4);
        let mut row = WrittenRef {
            role: RefRole::Expr,
            range: Span::new(at, at),
            entity: None,
            found: None,
            enclosing: None,
            qualifier: RefQualifier::NONE,
            flags: 0,
            extra_flags: 0,
            how: RefLookup::Unqualified,
        };
        assert_eq!(range_fault(&sm, row.range), Some(RangeFault::Empty));
        assert!(incomplete_range(&sm, &row));

        row.range = Span::new(at, at.with_offset(4));
        assert_eq!(range_fault(&sm, row.range), None);
        assert!(!incomplete_range(&sm, &row));
        row.flags = REF_INEXACT;
        assert!(incomplete_range(&sm, &row));
    }
}
