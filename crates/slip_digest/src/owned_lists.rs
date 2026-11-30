//! The owned lists of a walk under the empty rule table (`spec/model.md` §8.10,
//! `docs/wp/WP-172.md`).
//!
//! Inert: nothing here is hashed, counted or keyed into a unit; the lists are
//! formed last in `walk::run_kept`, after every other field of `Output` is
//! complete, with `Walk::bytes` and `OwnedState::query` put back.
//!
//! Under an empty rule table with `Options::owned_lists` enabled, every entity
//! `e` whose key the walk memoised (`KeyRes::Key`) that:
//!
//! - is keyed directly under a namespace as a candidate
//!   (`Walk::candidate_namespace`, shared with WP-144's `existing_res`: excludes
//!   entities whose declarations are all made by instantiation, such as
//!   instantiated hidden friends),
//! - is not itself a namespace, and
//! - is owned (`Walk::owned(e)` under `Options::read_only`)
//!
//! is a **candidate**:
//!
//! - **program-wide** (`Walk::is_program_wide`, shared with WP-144 and
//!   `own_lists.rs`): one entry in the list of the file of its first
//!   declaration in a file (`Walk::located` of `Walk::representative`, through
//!   `Walk::decl_file`);
//! - **local**: one entry in the list of each file a declaration of `e` lies in
//!   (`Walk::decl_file`, shared with WP-144's `existing` and `records.rs`), at
//!   its first declaration in that file; if any declaration lies in no file, no
//!   entry is emitted at all.
//!
//! Each file's list has a `Space` for every namespace with an owned opening in
//! that file (`Walk::in_owned_file`), every namespace an entry of that file is
//! keyed under, and every ancestor namespace around those (closed under
//! parents). A space with no entry is still written; a file with no space is
//! not written. Two candidates with the same key in one file and bucket keep
//! the least `(line, column, name)`.

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_model::Digest;
use slip_model::digests::SCHEME;
use slip_model::formats::clip_message;
use slip_model::keys::{Key, KeyKind, Name, Parent};
use slip_model::owned_lists::{Entry, OwnedList, Space};

use crate::Cause;
use crate::keys::KeyRes;
use crate::walk::Walk;

/// How far a chain of enclosing namespaces is climbed (an AST is far shallower).
const CHAIN_LIMIT: usize = 4096;

/// Intermediate entry before formatting its display name once `Names` can
/// borrow `Walk` immutably.
struct RawEntry {
    key: Digest,
    line: u64,
    column: u64,
    entity: DeclId,
    kind: KeyKind,
}

/// Intermediate space accumulator for one file.
struct SpaceAcc {
    space: Key,
    opened: bool,
    wide: Vec<RawEntry>,
    local: Vec<RawEntry>,
}

/// Forms the per-file owned lists of `w`, counts unkeyed owned candidates,
/// and collects any fail-closed causes raised during list formation
/// (post-`Output` ownership/inclusion taints pushed to `w.taints`, aborts,
/// ownership cycles, or unkeyed candidates/openings).
///
/// Only runs under the empty rule table (`Options::owned_lists` on). Restores
/// `w.bytes`, `w.owned_state.query`, `w.owned_state.cycles`, `w.taints`, and
/// `w.aborts` before returning so the walk's state is unchanged.
pub(crate) fn lists(w: &mut Walk<'_>) -> (Vec<OwnedList>, u64, Vec<Cause>) {
    if !w.rules.is_empty() {
        return (Vec::new(), 0, Vec::new());
    }
    lists_with(w, |_| {})
}

/// Inner driver of [`lists`], accepting a post-collection hook used by unit
/// tests to inject post-`Output` taints/causes as ownership/inclusion checks
/// (such as WP-180's missing-inclusions or skipped-group taints) do.
fn lists_with(
    w: &mut Walk<'_>,
    after_collect: impl FnOnce(&mut Walk<'_>),
) -> (Vec<OwnedList>, u64, Vec<Cause>) {
    // Inert: put back everything this pass may touch on `Walk`.
    let bytes = w.bytes;
    let query = w.owned_state.query;
    let taints_before = w.taints.len();
    let aborts_before = w.aborts;
    let cycle_aborts_before = w.cycle_aborts;
    let node_aborts_before = w.node_aborts;
    let cycles_before = w.owned_state.cycles;
    w.owned_state.query = true;

    let mut ns_keys: HashMap<DeclId, Option<Key>> = HashMap::new();
    let mut by_file: BTreeMap<Vec<u8>, HashMap<Digest, SpaceAcc>> = BTreeMap::new();
    let mut causes: Vec<Cause> = Vec::new();

    let opening_unkeyed = collect_openings(w, &mut by_file, &mut ns_keys, &mut causes);
    let cand_unkeyed = collect_candidates(w, &mut by_file, &mut ns_keys, &mut causes);
    after_collect(w);
    let unkeyed = opening_unkeyed + cand_unkeyed;

    // Drain any taint pushed during owned-list formation (e.g. WP-180 missing
    // inclusions or skipped-group taints) so no cause is silently dropped
    // after `Output` was built, and restore `w.taints` for inertness.
    // The ownership side (WP-180 fix round 4, M2): inclusion taints pushed
    // during the main walk, before `taints_before`, an `Unmatched` state,
    // and the pending skipped-group causes, which the empty table never
    // applies, each make the lists incomplete.
    causes.extend(w.list_causes());
    for (_, cause) in w.taints.drain(taints_before..) {
        causes.push(cause);
    }
    if w.aborts > aborts_before {
        causes.push(Cause::Unaccounted("owned_lists/abort"));
    }
    if w.owned_state.cycles > cycles_before {
        causes.push(Cause::Unaccounted("owned_lists/ownership-cycle"));
    }

    // WP-106 fix round 4 (the coordinator's ruling on MF): where the walk
    // refuses every unit of the translation unit for K1
    // (`walk::refuse_k1_tu`), the owned lists are refused too, for the
    // same reason: a key formed from a type Kiln K1 misread may not be the
    // key clang's reading gives.
    if w.holds_unqual_typeof() {
        causes.push(crate::walk::K1_TU);
    }
    // WP-106 fix round 5 (MF-1): the same for K9, where the walk refuses
    // every unit of a TU whose type arena holds an address space
    // (`walk::refuse_k9_tu`).
    if w.holds_addr_space() {
        causes.push(crate::walk::K9_TU);
    }
    // WP-191 fix round 5: the same for Kiln K6 and K-e1, where the walk
    // refuses every unit of the TU (`walk::refuse_k6_tu`).
    if w.holds_k6() {
        causes.push(crate::walk::K6_TU);
    }

    w.aborts = aborts_before;
    w.cycle_aborts = cycle_aborts_before;
    w.node_aborts = node_aborts_before;
    w.owned_state.cycles = cycles_before;
    w.owned_state.query = query;
    w.bytes = bytes;

    causes.sort();
    causes.dedup();

    (finish_lists(w, by_file), unkeyed, causes)
}

/// Scans `w.ast.decls` for owned namespace openings (`Walk::in_owned_file`)
/// and marks each opened space in its expansion file's list.
fn collect_openings(
    w: &mut Walk<'_>,
    by_file: &mut BTreeMap<Vec<u8>, HashMap<Digest, SpaceAcc>>,
    ns_keys: &mut HashMap<DeclId, Option<Key>>,
    causes: &mut Vec<Cause>,
) -> u64 {
    let mut unkeyed = 0u64;
    for d in w.ast.decls.ids() {
        if w.ast.decls.get(d).kind() != DeclKind::Namespace {
            continue;
        }
        if !w.in_owned_file(d) {
            continue;
        }
        let Some(file) = w.decl_file(d) else { continue };
        let ns = w.entity(d);
        let file_map = by_file.entry(file).or_default();
        if let Some(id) = ensure_space(w, file_map, ns, ns_keys) {
            if let Some(acc) = file_map.get_mut(&id) {
                acc.opened = true;
            }
        } else {
            unkeyed += 1;
            causes.push(Cause::Unaccounted("owned_lists/space-chain"));
        }
    }
    unkeyed
}

/// Scans `w.keys` in deterministic entity order, recording every owned
/// namespace-parented non-namespace candidate and counting unkeyed ones.
fn collect_candidates(
    w: &mut Walk<'_>,
    by_file: &mut BTreeMap<Vec<u8>, HashMap<Digest, SpaceAcc>>,
    ns_keys: &mut HashMap<DeclId, Option<Key>>,
    causes: &mut Vec<Cause>,
) -> u64 {
    let mut entities: Vec<(DeclId, KeyRes)> = w.keys.iter().map(|(&e, &(r, _))| (e, r)).collect();
    entities.sort_by_key(|&(e, _)| e.index());

    let mut unkeyed: u64 = 0;
    for (e, res) in entities {
        if w.ast.decls.get(e).kind() == DeclKind::Namespace {
            continue;
        }
        let (id, kind) = match res {
            KeyRes::Key { id, kind, .. } => {
                if kind == KeyKind::Namespace {
                    continue;
                }
                (id, kind)
            }
            // No input reaches this branch today (WP-172 N2; only the
            // synthetic `tests::counts_unkeyed_owned_member` does). The
            // lists are formed under the empty table, and `Walk::keys`
            // holds a `KeyRes::None` only for an error that is no abort
            // (a cycle or the depth limit raises `aborts`, and such a key
            // is not memoised, so the entity is not in `keys` at all). For
            // an entity `candidate_namespace` takes (a role `Entity` or
            // `Content`, keyed under a namespace, no specialisation) the
            // errors left are: a refused table (none under the empty
            // table); its namespace parent's key (a namespace is keyed by
            // its parent and an identifier or no name, which fails only by
            // an abort); and `key/name` or a `Name::validate` refusal,
            // which C++ gives no namespace member: every namespace-scope
            // declaration of a kind other than a namespace, class,
            // enumeration, field or variable has a name; an unnamed
            // namespace-scope variable is the object of an anonymous
            // union, named by its union; an unnamed class or enumeration
            // is named by its typedef, declarator or member, or by its
            // ordinal in its namespace; `UnnamedBy` nests once there, and
            // no operator's tag is 0. The two counts below (a space chain
            // that cannot be formed) are as unreached: a candidate's key
            // was formed through its namespaces' keys, which `space_chain`
            // reads again, memoised. The branches stay as the spec's count
            // of "an entity whose key cannot be formed", should the key
            // rules gain an error.
            KeyRes::None(cause) => {
                if w.candidate_namespace(e).is_some() && w.owned(e) {
                    unkeyed += 1;
                    causes.push(cause.unwrap_or(Cause::Unaccounted("owned_lists/unkeyed")));
                }
                continue;
            }
        };
        let Some(ns) = w.candidate_namespace(e) else { continue };
        if !w.owned(e) {
            continue;
        }
        if w.is_program_wide(e, kind) {
            let Some(at) = w.located(w.representative(e)) else { continue };
            let Some(file) = w.decl_file(at) else { continue };
            let (line, column) = line_col(w, at);
            let file_map = by_file.entry(file).or_default();
            let Some(ns_id) = ensure_space(w, file_map, ns, ns_keys) else {
                unkeyed += 1;
                causes.push(Cause::Unaccounted("owned_lists/space-chain"));
                continue;
            };
            if let Some(acc) = file_map.get_mut(&ns_id) {
                acc.wide.push(RawEntry { key: id, line, column, entity: e, kind });
            }
        } else {
            let mut chain = w.chain(e);
            chain.reverse();
            let mut first_in_file: BTreeMap<Vec<u8>, DeclId> = BTreeMap::new();
            let mut all_located = true;
            for d in chain {
                let Some(file) = w.decl_file(d) else {
                    all_located = false;
                    break;
                };
                first_in_file.entry(file).or_insert(d);
            }
            if !all_located || first_in_file.is_empty() {
                continue;
            }
            if !can_build_space_chain(w, ns, ns_keys) {
                unkeyed += 1;
                causes.push(Cause::Unaccounted("owned_lists/space-chain"));
                continue;
            }
            for (file, d) in first_in_file {
                let (line, column) = line_col(w, d);
                let file_map = by_file.entry(file).or_default();
                let Some(ns_id) = ensure_space(w, file_map, ns, ns_keys) else {
                    unkeyed += 1;
                    causes.push(Cause::Unaccounted("owned_lists/space-chain"));
                    continue;
                };
                if let Some(acc) = file_map.get_mut(&ns_id) {
                    acc.local.push(RawEntry { key: id, line, column, entity: e, kind });
                }
            }
        }
    }
    unkeyed
}

/// Formats display names (building `Names` once for the walk), deduplicates
/// entries keeping the least `(line, column, name)`, and sorts lists/spaces.
fn finish_lists(
    w: &Walk<'_>,
    by_file: BTreeMap<Vec<u8>, HashMap<Digest, SpaceAcc>>,
) -> Vec<OwnedList> {
    let names = crate::names::Names::new(w);
    let mut name_cache: HashMap<(DeclId, KeyKind), String> = HashMap::new();
    let mut finish_entries = |raws: Vec<RawEntry>| -> Vec<Entry> {
        let mut map: HashMap<Digest, Entry> = HashMap::with_capacity(raws.len());
        for r in raws {
            let name = name_cache
                .entry((r.entity, r.kind))
                .or_insert_with(|| {
                    clip_message(&names.unit(w.representative(r.entity), r.entity, r.kind))
                        .to_owned()
                })
                .clone();
            insert_entry(&mut map, Entry { key: r.key, line: r.line, column: r.column, name });
        }
        let mut out: Vec<Entry> = map.into_values().collect();
        out.sort_by_key(|e| e.key);
        out
    };

    let mut out = Vec::with_capacity(by_file.len());
    for (file, space_map) in by_file {
        if space_map.is_empty() {
            continue;
        }
        let mut spaces_by_id: Vec<(Digest, SpaceAcc)> = space_map.into_iter().collect();
        spaces_by_id.sort_by_key(|(id, _)| *id);
        let spaces = spaces_by_id
            .into_iter()
            .map(|(_, acc)| Space {
                space: acc.space,
                opened: acc.opened,
                wide: finish_entries(acc.wide),
                local: finish_entries(acc.local),
            })
            .collect();
        out.push(OwnedList { scheme: SCHEME, file, spaces });
    }
    out
}

/// Inserts `entry` into `map`, keeping the least `(line, column, name)` when
/// two candidates share `entry.key`.
fn insert_entry(map: &mut HashMap<Digest, Entry>, entry: Entry) {
    match map.entry(entry.key) {
        std::collections::hash_map::Entry::Vacant(v) => {
            v.insert(entry);
        }
        std::collections::hash_map::Entry::Occupied(mut o) => {
            let cur = o.get();
            if (entry.line, entry.column, entry.name.as_str())
                < (cur.line, cur.column, cur.name.as_str())
            {
                *o.get_mut() = entry;
            }
        }
    }
}

/// The `(line, column)` of `d`'s expansion location, or `(0, 0)` when unavailable.
fn line_col(w: &Walk<'_>, d: DeclId) -> (u64, u64) {
    match w.sm.line_col(w.ast.decls.get(d).loc()) {
        Some(p) if p.line > 0 && p.col > 0 => (u64::from(p.line), u64::from(p.col)),
        Some(_) | None => (0, 0),
    }
}

/// Runs `f` with the walk's unit and type state put aside, as `own_lists::apart`
/// does. Returns `None` past `DEPTH_LIMIT`.
fn apart<R>(w: &mut Walk<'_>, f: impl FnOnce(&mut Walk<'_>) -> R) -> Option<R> {
    if !w.enter() {
        return None;
    }
    let saved = w.take_unit();
    let types = w.take_types();
    w.in_key += 1;
    let r = f(w);
    w.in_key -= 1;
    w.restore_types(types);
    w.unit = saved;
    w.leave();
    Some(r)
}

/// Computes and memoises the unmapped `Key` of namespace entity `ns`.
fn resolve_ns_key(
    w: &mut Walk<'_>,
    ns: DeclId,
    cache: &mut HashMap<DeclId, Option<Key>>,
) -> Option<Key> {
    let ns = w.entity(ns);
    if let Some(k) = cache.get(&ns) {
        return k.clone();
    }
    if w.ast.decls.get(ns).kind() != DeclKind::Namespace {
        cache.insert(ns, None);
        return None;
    }
    let rep = w.representative(ns);
    let key = apart(w, |w| w.compute_key(rep).ok().map(|(k, _)| k)).flatten().filter(|k| {
        k.kind == KeyKind::Namespace
            && k.disc.is_none()
            && matches!(k.name, Name::Identifier(_) | Name::Anonymous)
    });
    cache.insert(ns, key.clone());
    key
}

/// Builds the namespace key chain from `ns` upward to `Parent::Root`.
fn space_chain(
    w: &mut Walk<'_>,
    ns: DeclId,
    cache: &mut HashMap<DeclId, Option<Key>>,
) -> Option<Vec<Key>> {
    let mut chain = Vec::new();
    let mut seen = HashSet::new();
    let mut cur = w.entity(ns);
    for _ in 0..CHAIN_LIMIT {
        if !seen.insert(cur) {
            return None;
        }
        let key = resolve_ns_key(w, cur, cache)?;
        match (key.parent, w.key_namespace(cur)) {
            (Parent::Root, None) => {
                chain.push(key);
                return Some(chain);
            }
            (Parent::Unit(p_id), Some(parent)) => {
                let p_key = resolve_ns_key(w, parent, cache)?;
                if p_key.id() != p_id || p_id == key.id() {
                    return None;
                }
                chain.push(key);
                cur = parent;
            }
            _ => return None,
        }
    }
    None
}

fn can_build_space_chain(
    w: &mut Walk<'_>,
    ns: DeclId,
    cache: &mut HashMap<DeclId, Option<Key>>,
) -> bool {
    space_chain(w, ns, cache).is_some()
}

/// Ensures `ns` and every enclosing namespace up to `Parent::Root` exist in
/// `file_map`, returning the id of `ns`'s space key.
fn ensure_space(
    w: &mut Walk<'_>,
    file_map: &mut HashMap<Digest, SpaceAcc>,
    ns: DeclId,
    cache: &mut HashMap<DeclId, Option<Key>>,
) -> Option<Digest> {
    let chain = space_chain(w, ns, cache)?;
    let leaf_id = chain.first()?.id();
    for key in chain.into_iter().rev() {
        let id = key.id();
        file_map.entry(id).or_insert_with(|| SpaceAcc {
            space: key,
            opened: false,
            wide: Vec::new(),
            local: Vec::new(),
        });
    }
    Some(leaf_id)
}

#[cfg(test)]
mod tests {
    use slip_kiln::kiln::ast::decl::DeclKind;
    use slip_model::keys::RuleTable;

    use crate::keys::KeyRes;
    use crate::walk::Walk;
    use crate::{Input, ReadOnly};

    /// `owned_lists::lists` must restore `Walk::bytes` even when it computes
    /// namespace keys that were not yet memoised in `Walk::keys`.
    #[test]
    fn restores_walk_bytes() {
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", "namespace a { namespace b { int x = 1; } }\n")],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
        let got = slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
            let paths: Vec<Vec<u8>> = p
                .sm
                .file_ids()
                .map(|f| {
                    p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default()
                })
                .collect();
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let mut w = Walk::new(&input, &rules);
            w.read_only = ReadOnly::NO_FILE;
            assert_eq!(w.bytes, 0);
            // `w.keys` is empty, so `resolve_ns_key` on `b` triggers `w.key(a)`
            // which bumps `w.bytes`; `lists` must put `w.bytes` back to 0.
            let (lists, unkeyed, causes) = super::lists(&mut w);
            assert!(!lists.is_empty());
            assert_eq!(unkeyed, 0);
            assert!(causes.is_empty());
            assert_eq!(w.bytes, 0, "owned_lists::lists must restore Walk::bytes");
            assert!(!w.owned_state.query, "owned_lists::lists must restore OwnedState::query");
        });
        got.unwrap();
    }

    /// An owned namespace member whose key could not be formed (`KeyRes::None`)
    /// is counted in `owned_unkeyed` and recorded in `owned_causes` (WP-172 S3 / R7).
    #[test]
    fn counts_unkeyed_owned_member() {
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", "namespace ns { int x = 1; }\n")],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
        let got = slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
            let paths: Vec<Vec<u8>> = p
                .sm
                .file_ids()
                .map(|f| {
                    p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default()
                })
                .collect();
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let mut w = Walk::new(&input, &rules);
            w.read_only = ReadOnly::NO_FILE;
            let var = p
                .ast
                .decls
                .ids()
                .find(|&d| {
                    p.ast.decls.get(d).kind() == DeclKind::Var && w.key_namespace(d).is_some()
                })
                .expect("owned namespace var");
            let entity = w.entity(var);
            w.keys.insert(entity, (KeyRes::None(None), 1));
            let (lists, unkeyed, causes) = super::lists(&mut w);
            assert_eq!(
                unkeyed, 1,
                "owned namespace member with KeyRes::None must count as unkeyed"
            );
            assert_eq!(causes, vec![crate::Cause::Unaccounted("owned_lists/unkeyed")]);
            assert_eq!(lists.len(), 1);
            assert_eq!(lists[0].spaces.len(), 1);
            assert!(lists[0].spaces[0].wide.is_empty());
            assert!(lists[0].spaces[0].local.is_empty());
        });
        got.unwrap();
    }

    /// WP-180 / WP-172 Stage 2 fail-closed requirement: causes pushed onto
    /// `Walk::taints`, `Walk::unit.cause`, `Walk::aborts`, or
    /// `OwnedState::cycles` while `owned_lists::lists` runs (after `Output`
    /// has already been built — e.g. missing inclusions or skipped-group
    /// taints) MUST be returned in `owned_causes` and NEVER dropped, while
    /// restoring `Walk`'s state for inertness.
    #[test]
    fn captures_post_output_taints_and_aborts_into_owned_causes() {
        let snippet = slip_kiln::snippet::Snippet {
            files: &[("main.cpp", "namespace ns { int x = 1; }\n")],
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let extra = slip_kiln::snippet::Extra { args: &[], target: None, ..Default::default() };
        let got = slip_kiln::snippet::parse_with(&snippet, &extra, |p| {
            let paths: Vec<Vec<u8>> = p
                .sm
                .file_ids()
                .map(|f| {
                    p.path(f).map(|s: &str| format!("/case/{s}").into_bytes()).unwrap_or_default()
                })
                .collect();
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let input = Input {
                ast: p.ast,
                sm: p.sm,
                subject_path: &path,
                inclusions: Some(p.inclusions()),
            };
            let rules = RuleTable::empty();
            let mut w = Walk::new(&input, &rules);
            w.read_only = ReadOnly::NO_FILE;
            // Pre-existing taint before `lists` must stay untouched on `w.taints`
            // and must not leak into `owned_causes`.
            let pre_taint = crate::Cause::Unaccounted("pre/existing");
            w.taints.push((None, pre_taint));
            // WP-180's real causes (fix round 4, M2): an inclusion taint
            // and a skipped-group cause pushed during list formation.
            let incomplete = crate::Cause::Unaccounted("owned/incomplete-inclusions");
            let skipped = crate::Cause::Unsupported("ownership/skipped-group-in-tainted-file");
            let (_, unkeyed, causes) = super::lists_with(&mut w, |w| {
                w.taints.push((None, incomplete));
                w.taints.push((None, skipped));
                w.aborts += 1;
                w.owned_state.cycles += 1;
            });
            assert_eq!(unkeyed, 0);
            assert!(causes.contains(&incomplete));
            assert!(causes.contains(&skipped));
            assert!(causes.contains(&crate::Cause::Unaccounted("owned_lists/abort")));
            assert!(causes.contains(&crate::Cause::Unaccounted("owned_lists/ownership-cycle")));
            assert!(!causes.contains(&pre_taint), "pre-existing taint must not leak");
            // Walk state restored for structural inertness.
            assert_eq!(w.taints, vec![(None, pre_taint)]);
            assert_eq!(w.aborts, 0);
            assert_eq!(w.owned_state.cycles, 0);
        });
        got.unwrap();
    }

    /// The walks of `files` (main `main.cpp`) under the empty table with
    /// the owned lists on, `dep/` read-only: with the unit's inclusions as
    /// `inclusions` makes them from the parsed ones.
    fn owned_walk(
        files: &[(&str, &str)],
        inclusions: impl Fn(
            &slip_kiln::inclusions::Inclusions,
        ) -> Option<slip_kiln::inclusions::Inclusions>,
    ) -> crate::Output {
        let snippet =
            slip_kiln::snippet::Snippet { files, main: "main.cpp", include: &[""], std: "c++20" };
        slip_kiln::snippet::parse(&snippet, |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let made = inclusions(p.inclusions());
            let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
            let input =
                Input { ast: p.ast, sm: p.sm, subject_path: &path, inclusions: made.as_ref() };
            let o = slip_model::transform::Ownership {
                owned: vec![b"/t".to_vec()],
                readonly: vec![b"/t/dep".to_vec()],
                rebuilt: Vec::new(),
            };
            let subject = |f| {
                let s = path(f);
                if s.is_empty() { s } else { [b"/t/".as_slice(), &s].concat() }
            };
            let ro = crate::ReadOnlyFiles::new(Some(&o), input.sm, &subject);
            let rules = RuleTable::empty();
            crate::digest(
                &input,
                &crate::Options {
                    rules: &rules,
                    read_only: ReadOnly::files(&ro),
                    existing: &[],
                    existing_local: &[],
                    detail: crate::Detail::None,
                    names: false,
                    rule_use: false,
                    reach_net: false,
                    owned_lists: true,
                },
            )
        })
        .expect("the snippet parses")
    }

    const DEP: &str = "#ifdef Y_H\n#define DEP_SKIP 1\n#endif\n#ifndef DEP_SKIP\n\
                       namespace depns { int off(); }\n#endif\nnamespace depns { void take(int); }\n";
    const MAIN: &str = "#define Y_H 1\n#include \"dep/dep.h\"\nnamespace legacy { int f(); }\n";
    const PLAIN: &str = "#include \"dep/dep.h\"\nnamespace legacy { int f(); }\n";

    fn names(o: &crate::Output) -> Vec<String> {
        o.owned_causes.iter().map(ToString::to_string).collect()
    }

    /// WP-180 fix round 4, M2 (WP-172 stage 2 review): what makes the
    /// lists short on the ownership side is a cause, with WP-180's real
    /// names, whenever it arose: no preprocessing record, an incomplete
    /// one (both `Unmatched`, every file read-only), and a skipped-group
    /// cause pending under the empty table.
    #[test]
    fn wp180_fr4_inclusion_state_and_pending_causes_mark_the_lists_incomplete() {
        let files = [("dep/dep.h", DEP), ("main.cpp", PLAIN)];
        let clean = owned_walk(&files, |i| Some(i.clone()));
        assert!(!clean.owned_lists_incomplete(), "{:?}", clean.owned_causes);
        assert!(!clean.owned_lists.is_empty());

        let none = owned_walk(&files, |_| None);
        assert!(
            names(&none).contains(&"unaccounted owned/no-inclusions".to_owned()),
            "{:?}",
            names(&none)
        );

        let incomplete = owned_walk(&files, |i| {
            let mut i = i.clone();
            i.incomplete = true;
            Some(i)
        });
        assert!(
            names(&incomplete).contains(&"unaccounted owned/incomplete-inclusions".to_owned()),
            "{:?}",
            names(&incomplete)
        );

        let files = [("dep/dep.h", DEP), ("main.cpp", MAIN)];
        let pending = owned_walk(&files, |i| Some(i.clone()));
        assert!(
            names(&pending)
                .contains(&"unsupported ownership/skipped-group-reads-owned-macro".to_owned()),
            "{:?}",
            names(&pending)
        );
    }
}
