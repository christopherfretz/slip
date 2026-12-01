//! The ownership oracle of the WP-222 suites (`wp222_hidden_friend_templates.rs`,
//! `wp222_ownership_oracle.rs`), shared by both.
//!
//! Three checks over every `OwnershipFact` an extraction wrote:
//! - **phantom:** every entry's key is the unmapped pre-image key of a real entity of
//!   the translation unit;
//! - **wrong:** with matching `KeyKind` and ownership (`owned == !entry.dependency`);
//! - **misbound** (review 222b N1, "a test oracle that shares code with what it
//!   checks"): every entry written for a `made` or `fixed` (`FixedAs::M`) entry of the
//!   digest is bound to an entity that has that entry's name and a declaration in that
//!   entry's file. The keys above come from `Keys::entity` and `Keys::key`, the calls
//!   `ownership::collect` makes, so a permutation of entities over entries (the
//!   reviewer's mutant R1) keeps the key set and passes them. The names and files here
//!   are read from each declaration of the AST (`display_name`, the source manager),
//!   never from `collect`'s binding of entry to entity.

use std::collections::{HashMap, HashSet};

use slip_digest::query::Keys;
use slip_digest::{Class, DeclId, FixedAs, ReadOnly, ReadOnlyFiles};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{FACT_KIND_OWNERSHIP, OwnershipEntry, OwnershipFact};
use slip_model::transform::is_file_path;
use slip_refactor::relocate::ObserverFacts;

/// What the oracle found; every list is empty on a correct extraction.
#[derive(Debug, Default)]
pub struct Oracle {
    pub phantom: Vec<OwnershipEntry>,
    pub wrong: Vec<(OwnershipEntry, KeyKind, bool)>,
    pub misbound: Vec<Misbound>,
}

/// A `made` or `fixed` entry whose key belongs to no entity of its name and file.
#[derive(Debug)]
#[allow(dead_code, reason = "read through `Debug` in the oracle's assertion message")]
pub struct Misbound {
    pub file: String,
    pub entry: OwnershipEntry,
    /// For each entity with the entry's key: its names and its declaring files.
    pub entities_with_key: Vec<(Vec<String>, Vec<String>)>,
}

#[derive(Default)]
struct Real {
    names: HashSet<String>,
    files: HashSet<Vec<u8>>,
}

fn ns_under_from(ast: &slip_kiln::kiln::ast::Ast, mut d: DeclId, from: &[Vec<u8>]) -> bool {
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for _ in 0..64 {
        let node = ast.decls.get(d);
        match node.kind() {
            DeclKind::TranslationUnit => break,
            DeclKind::Namespace => {
                let mut s = String::new();
                ast.write_decl_name(d, false, &mut s);
                if s.is_empty() {
                    parts.push(b"<anon>".to_vec());
                } else {
                    parts.push(s.into_bytes());
                }
            }
            _ => return false,
        }
        let Some(p) = node.ctx() else { break };
        d = p;
    }
    parts.reverse();
    parts.starts_with(from)
}

fn decl_in_owned_from_opening(
    ast: &slip_kiln::kiln::ast::Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    ro: &ReadOnlyFiles,
    dcl: DeclId,
    from: &[Vec<u8>],
) -> bool {
    let mut cur = ast.decls.lexical_ctx(dcl);
    for _ in 0..64 {
        let Some(p) = cur else { break };
        if ast.decls.get(p).kind() == DeclKind::Namespace && ns_under_from(ast, p, from) {
            let loc = ast.decls.get(p).loc();
            let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
            if sm.line_col(exp).is_some_and(|lc| ro.class(lc.file) == Class::Owned) {
                return true;
            }
        }
        cur = ast.decls.lexical_ctx(p);
    }
    false
}

/// Runs the oracle over `facts`, extracted from `unit` with `digest_out`.
#[allow(
    clippy::too_many_lines,
    reason = "oracle inspects keys, rebuilt openings, and binding in one pass"
)]
pub fn check(
    unit: &slip_kiln::Unit<'_>,
    input: &slip_digest::Input<'_>,
    ro: &ReadOnlyFiles,
    digest_out: &slip_digest::Output,
    facts: &ObserverFacts,
) -> Oracle {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut keys = Keys::with_read_only(input, ReadOnly::files(ro));
    let mut real: HashMap<Digest, (KeyKind, bool)> = HashMap::new();
    // Per key, per entity: the names and files of all of the entity's declarations.
    let mut by_key: HashMap<Digest, HashMap<DeclId, Real>> = HashMap::new();
    let mut rebuilt_files: HashSet<Vec<u8>> = HashSet::new();
    let mut in_owned_opening: HashMap<Digest, bool> = HashMap::new();
    for dcl in ast.decls.ids() {
        let e = keys.entity(dcl);
        let Ok(k) = keys.key(e) else { continue };
        let owned = keys.owned(e);
        real.insert(k.id(), (k.kind, owned));
        let r = by_key.entry(k.id()).or_default().entry(e).or_default();
        r.names.insert(slip_digest::display_name(ast, dcl));
        r.names.insert(slip_digest::display_name(ast, e));
        let loc = ast.decls.get(dcl).loc();
        for l in [loc, sm.spelling_loc(loc), sm.expansion_loc(loc)] {
            if let Some(lc) = sm.line_col(l) {
                let path = (input.subject_path)(lc.file);
                if matches!(ro.class(lc.file), Class::Rebuilt(_)) {
                    rebuilt_files.insert(path.clone());
                }
                r.files.insert(path);
            }
        }
        if decl_in_owned_from_opening(ast, sm, ro, dcl, &facts.rule.from) {
            in_owned_opening.insert(k.id(), true);
        }
    }

    // The `(file, name)` of every `made` and `fixed` (`FixedAs::M`) entry of the digest,
    // as `collect` files them.
    let made_listed: HashSet<(&[u8], &str)> = digest_out
        .made
        .iter()
        .map(|m| (m.file.as_slice(), m.name.as_str()))
        .filter(|(f, n)| is_file_path(f) && !n.is_empty())
        .collect();
    let listed: HashSet<(&[u8], &str)> = made_listed
        .iter()
        .copied()
        .chain(
            digest_out
                .fixed
                .iter()
                .filter(|f| f.as_ == FixedAs::M)
                .map(|f| (f.file.as_slice(), f.name.as_str()))
                .filter(|(f, n)| is_file_path(f) && !n.is_empty()),
        )
        .collect();

    let mut o = Oracle::default();
    for (blob, _) in facts.blobs.values() {
        let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) else { continue };
        let fact = OwnershipFact::from_bytes(pl).unwrap();
        let is_rebuilt = rebuilt_files.contains(&blob.file);
        for e in fact.entities.iter().chain(fact.local.iter()) {
            match real.get(&e.key) {
                None => o.phantom.push(e.clone()),
                Some(&(k, owned)) => {
                    // WP-192 (`09` §10): a `made` entry in a `FileClass::Rebuilt` file is
                    // marked `dependency: true` unless at least one declaration of the
                    // entity sits inside an owned `--from` namespace opening.
                    let expected_owned = if owned
                        && is_rebuilt
                        && made_listed.contains(&(blob.file.as_slice(), e.name.as_str()))
                    {
                        in_owned_opening.get(&e.key).copied().unwrap_or(false)
                    } else {
                        owned
                    };
                    if k != e.kind || expected_owned == e.dependency {
                        o.wrong.push((e.clone(), k, expected_owned));
                    }
                }
            }
            if !listed.contains(&(blob.file.as_slice(), e.name.as_str())) {
                continue;
            }
            let ents = by_key.get(&e.key);
            let bound = ents.is_some_and(|ents| {
                ents.values().any(|r| r.names.contains(&e.name) && r.files.contains(&blob.file))
            });
            if !bound {
                let entities_with_key = ents
                    .map(|ents| {
                        ents.values()
                            .map(|r| {
                                let mut n: Vec<String> = r.names.iter().cloned().collect();
                                let mut f: Vec<String> = r
                                    .files
                                    .iter()
                                    .map(|f| String::from_utf8_lossy(f).into_owned())
                                    .collect();
                                n.sort();
                                f.sort();
                                (n, f)
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                o.misbound.push(Misbound {
                    file: String::from_utf8_lossy(&blob.file).into_owned(),
                    entry: e.clone(),
                    entities_with_key,
                });
            }
        }
    }
    o
}

/// Asserts that the oracle found nothing.
pub fn assert_clean(label: &str, o: &Oracle) {
    assert!(
        o.phantom.is_empty(),
        "{label}: ownership oracle found phantom entries: {:#?}",
        o.phantom
    );
    assert!(
        o.wrong.is_empty(),
        "{label}: ownership oracle found mis-bound entries: {:#?}",
        o.wrong
    );
    assert!(
        o.misbound.is_empty(),
        "{label}: ownership oracle (N1) found entries bound to an entity of another name or file: {:#?}",
        o.misbound
    );
}
