//! The walk's two lists of ownership (`spec/landed/verify/WP-146.md`
//! §3.1 and "Stages 0 and 1 as built"; WP-146 stage 1). Inert: nothing
//! here is hashed, counted or keyed into a unit; the lists are formed
//! after every other field of the walk's `Output` is complete, with rule
//! use no longer counted (`Walk::rule_use` taken) and `Walk::bytes` put
//! back.
//!
//! Under a table that is not empty, with rule use asked for
//! (`Options::rule_use`), every entity the walk keyed (its own key
//! memoised in `Walk::keys`) that
//!
//! - is not a namespace, not of a `units::repeatable` kind, not a part
//!   (`resolved`, `default_argument`),
//! - is not local to its translation unit (`query::is_tu_local`): not of
//!   internal linkage, and not without linkage in or under an unnamed
//!   namespace; every other one is contributed, aliases included (ruling 4),
//! - is not a deduction guide of a dependency template
//!
//! is in **made** if its key was formed as an owned entity's (under the
//! rules: `OwnedState::keyed`, not `Walk::owned` asked again) and a rule
//! made it: its own key matched a rule, or its parent is a namespace and a
//! level of its chain of namespaces in the owned view matched one
//! (`rule_use::made_by`). A made entry carries two keys: `key`, its own
//! key (mapped: the pre-image's), and `post`, the key it would have were it
//! a dependency's (its key formed with its namespace parents keyed in the
//! dependency view, `Walk::compute_view_key` with `false`, no table: the
//! post-image's spelling), `None` where that key cannot be formed.
//!
//! It is in **fixed** if its key was formed as a dependency entity's (one
//! by the per-inclusion rule alone included) and
//!
//! - **T** (a split: one entity of the pre-image, two of the post-image):
//!   a rule produces its own key (`RuleTable::produces`, on the key before
//!   the table that the memo recorded), or its parent is a namespace and a
//!   level of its chain of namespaces, keyed as the entity's own key keys
//!   it (the dependency view, unmapped), has a key a rule produces;
//! - **M** (a merge: two entities of the pre-image, one of the
//!   post-image): the key it would have were it owned (its key formed with
//!   a namespace parent keyed in the owned view, `Walk::compute_view_key`
//!   with `true`, then the table on it) differs from its own key: a rule
//!   would move it.
//!
//! Either entry's key is the entity's own key (unmapped). Both may hold of
//! one entity: two entries. The join of stage 3 is `made.key == fixed.key`
//! for T (the pre-image key) and `made.post == fixed.key` for M (the
//! post-image key); a made entry with no `post` cannot be joined for M and
//! is itself to be reported (fail closed). A class member, a
//! specialisation, a member of an instantiation and an implicit member
//! have a parent that is no namespace (the chain is not climbed through a
//! class): they are in a list only where a rule names them.
//!
//! **Where.** A made entry is at its first declaration's place
//! (`Walk::representative`, through `Walk::located`); a fixed entry at the
//! earliest declaration (Kiln's chain, earliest first) that is not in an
//! owned file (`Walk::in_owned_file`: by expansion location, name token and
//! include chain), else at the first declaration's (a dependency entity by
//! template, guide or implicit member). The place is the subject path,
//! line and column of the outermost expansion, as `trace.rs` gives it.
//! The name is `names::entity_name`.

use std::collections::{HashMap, HashSet};

use slip_kiln::kiln::ast::DeclId;
use slip_model::Digest;
use slip_model::keys::{Key, KeyKind};

use crate::keys::KeyRes;
use crate::rule_use::Counting;
use crate::walk::Walk;

/// How far a chain of namespaces is climbed (an AST is far shallower).
const CHAIN_LIMIT: usize = 4096;

/// An owned entity whose key a rule made (`Output::made`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Made {
    /// Its mapped key's id (the pre-image key): the T join's.
    pub key: Digest,
    /// The rule, its index in `RuleTable::rules`.
    pub rule: u64,
    /// The id of its key were it a dependency's (namespace parents in the
    /// dependency view, no table: the post-image key), the M join's;
    /// `None` where that key cannot be formed (past the depth limit).
    pub post: Option<Digest>,
    /// The subject path, line and column of its first declaration.
    pub file: Vec<u8>,
    pub line: u64,
    pub column: u64,
    /// The entity as a person writes it.
    pub name: String,
    /// The canonical entity declaration in this unit's AST (in-memory only; not on the wire).
    pub entity: DeclId,
}

/// Which test put a dependency entity in `Output::fixed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FixedAs {
    /// Its own key is one a rule could make.
    T,
    /// Its key were it owned differs from its own key.
    M,
    /// Its as-if-owned (or namespace-chain) key could not be formed (WP-150 item 9).
    Unkeyable,
}

/// A dependency entity whose key a rule could have made, or would have
/// moved (`Output::fixed`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Fixed {
    /// Its own key's id (unmapped).
    pub key: Digest,
    pub as_: FixedAs,
    /// The subject path, line and column of its first declaration that
    /// is not in an owned file.
    pub file: Vec<u8>,
    pub line: u64,
    pub column: u64,
    /// The entity as a person writes it.
    pub name: String,
    /// Empty, else the subject path of the first read-only file on the
    /// include chain of `file` when that declaration lies in a file that is
    /// not read-only by its own path (WP-150 stage 2, additive).
    pub through: Vec<u8>,
    /// Of an `M` entry whose entity is owned, so that only `Options::existing` (WP-144) has it
    /// here: the id of its key were it not in that list, and the rule that makes it. The
    /// pre-image says whether the entity was there or came here (WP-1152). In memory only.
    pub moved: Option<(Digest, u64)>,
    /// The canonical entity declaration in this unit's AST (in-memory only; not on the wire).
    pub entity: DeclId,
}

/// The two lists of the walk `w`, its rule use `counting` (taken from it):
/// empty unless rule use was counted (`counting` is `Some` only under a
/// table that is not empty). Each sorted.
pub(crate) fn lists(w: &mut Walk<'_>, counting: Option<&Counting>) -> (Vec<Made>, Vec<Fixed>) {
    let Some(c) = counting else { return (Vec::new(), Vec::new()) };
    debug_assert!(w.rule_use.is_none(), "the lists are formed with rule use no longer counted");
    // What the keys formed here would change of the walk's state, put
    // back after: nothing of `Output` reads it, but the caller of
    // `run_with` may read the walk.
    let bytes = w.bytes;
    let mut entities: Vec<(DeclId, Digest, KeyKind)> = w
        .keys
        .iter()
        .filter_map(|(&e, &(r, _))| match r {
            KeyRes::Key { id, kind, .. } => Some((e, id, kind)),
            KeyRes::None(_) => None,
        })
        .collect();
    entities.sort_by_key(|&(e, _, _)| e.index());
    let mut made = Vec::new();
    let mut fixed = Vec::new();
    let mut produced_chain: HashMap<DeclId, ChainResult> = HashMap::new();
    for (e, id, kind) in entities {
        if !candidate(w, e, kind) {
            continue;
        }
        // The ownership and the key before the table that the memo
        // recorded (`Walk::key_in`); every memoised key has them (the
        // switch is set before the walk keys anything). One without them
        // is read as a dependency entity's, keyed again: never made.
        let recorded = w.owned_state.keyed.get(&e).cloned();
        debug_assert!(recorded.is_some(), "a memoised key with no record");
        if let Some((true, _)) = recorded {
            if let Some(rule) = crate::rule_use::made_by(c, e) {
                let at = w.located(w.representative(e));
                let (file, line, column) = place(w, at);
                let name = name(w, e, kind);
                let post = post_key(w, e);
                made.push(Made {
                    key: id,
                    rule: rule as u64,
                    post,
                    file,
                    line,
                    column,
                    name,
                    entity: e,
                });
            }
            continue;
        }
        let own = match recorded {
            Some((_, k)) => Some(k),
            None => own_key(w, e),
        };
        let chain = w
            .owned_state
            .ns_parents
            .get(&e)
            .copied()
            .map_or(ChainResult::NotProduced, |ns| chain_produced(w, ns, &mut produced_chain));
        let as_t = own.as_ref().is_some_and(|k| w.rules.produces(k).is_some())
            || chain == ChainResult::Produced;
        let owned_view = as_if_owned(w, e);
        let as_m = owned_view.is_some_and(|k| k != id);
        let moved = owned_view
            .filter(|_| as_m && w.owned(e))
            .and_then(|k| Some((k, rule_as_if_owned(w, e)? as u64)));
        let unkeyable = own.is_none() || owned_view.is_none() || chain == ChainResult::Unkeyable;
        if !as_t && !as_m && !unkeyable {
            continue;
        }
        let at = first_read_only(w, e);
        let (file, line, column) = place(w, at);
        let through = if file.is_empty() { Vec::new() } else { through_file(w, at) };
        let name = name(w, e, kind);
        let mut push_fixed = |as_| {
            fixed.push(Fixed {
                key: id,
                as_,
                file: file.clone(),
                line,
                column,
                name: name.clone(),
                through: through.clone(),
                moved: moved.filter(|_| as_ == FixedAs::M),
                entity: e,
            });
        };
        if as_t {
            push_fixed(FixedAs::T);
        }
        if as_m {
            push_fixed(FixedAs::M);
        }
        if unkeyable {
            push_fixed(FixedAs::Unkeyable);
        }
    }
    w.bytes = bytes;
    made.sort();
    fixed.sort();
    (made, fixed)
}

/// Whether entity `e`, of key kind `kind`, may be in a list (the module's
/// first three bullets): program-wide (`Walk::is_program_wide`, shared
/// with WP-144's `existing`) and not a deduction guide of a dependency
/// template.
fn candidate(w: &mut Walk<'_>, e: DeclId, kind: KeyKind) -> bool {
    if !w.is_program_wide(e, kind) {
        return false;
    }
    if kind == KeyKind::DeductionGuide
        && let Some(t) = w.guide_template(e)
        && !w.owned(t)
    {
        return false;
    }
    true
}

/// Runs `f`, a key computation outside `Walk::key`, as `Walk::key_bytes`
/// does: the unit's and the type digests' state put aside, inside a key.
/// `None` past the depth limit.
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

/// Dependency entity `e`'s own key, unmapped (rule 1), as `Walk::key`
/// formed it: only where the memo recorded none.
fn own_key(w: &mut Walk<'_>, e: DeclId) -> Option<Key> {
    let rep = w.representative(e);
    apart(w, |w| w.compute_key(rep).ok().map(|(k, _)| k)).flatten()
}

/// The id of dependency entity `e`'s key were it owned: formed with its
/// namespace parent keyed in the owned view, then mapped.
fn as_if_owned(w: &mut Walk<'_>, e: DeclId) -> Option<Digest> {
    let rep = w.representative(e);
    let key = apart(w, |w| w.compute_view_key(rep, true).ok().map(|(k, _)| k)).flatten()?;
    Some(w.map_rule(key).id())
}

/// The rule that makes the key of [`as_if_owned`]: the one that matches the key itself, else the
/// one of the least namespace around `e` that a rule matches, as `rule_use::made_by` has it.
fn rule_as_if_owned(w: &mut Walk<'_>, e: DeclId) -> Option<usize> {
    let mut at = e;
    for _ in 0..CHAIN_LIMIT {
        let rep = w.representative(at);
        let key = apart(w, |w| w.compute_view_key(rep, true).ok().map(|(k, _)| k)).flatten()?;
        if let Some(rule) = w.rules.matching(&key) {
            return Some(rule);
        }
        at = *w.owned_state.ns_parents.get(&at)?;
    }
    None
}

/// The id of owned entity `e`'s key were it a dependency's: formed with
/// its namespace parents keyed in the dependency view, no table (`Made::post`).
fn post_key(w: &mut Walk<'_>, e: DeclId) -> Option<Digest> {
    let rep = w.representative(e);
    let key = apart(w, |w| w.compute_view_key(rep, false).ok().map(|(k, _)| k)).flatten()?;
    Some(key.id())
}

/// Outcome of climbing a dependency entity's namespace chain for the T test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChainResult {
    NotProduced,
    Produced,
    /// A namespace key along the chain could not be formed (past depth/chain limit).
    Unkeyable,
}

/// Whether namespace `ns`, keyed in the dependency view (unmapped), or a
/// namespace around it, has a key a rule produces; memoised in `memo`.
fn chain_produced(
    w: &mut Walk<'_>,
    ns: DeclId,
    memo: &mut HashMap<DeclId, ChainResult>,
) -> ChainResult {
    let mut path: Vec<DeclId> = Vec::new();
    let mut seen: HashSet<DeclId> = HashSet::new();
    let mut at = Some(ns);
    let mut result = ChainResult::NotProduced;
    while let Some(n) = at {
        if let Some(&r) = memo.get(&n) {
            result = r;
            break;
        }
        if !seen.insert(n) || path.len() > CHAIN_LIMIT {
            result = ChainResult::Unkeyable;
            break;
        }
        path.push(n);
        let rep = w.representative(n);
        let key = apart(w, |w| w.compute_view_key(rep, false).ok().map(|(k, _)| k)).flatten();
        match key {
            Some(k) if w.rules.produces(&k).is_some() => {
                result = ChainResult::Produced;
                break;
            }
            Some(_) => {}
            None => {
                result = ChainResult::Unkeyable;
                break;
            }
        }
        at = w.owned_state.ns_parents.get(&n).copied();
    }
    for n in path {
        memo.insert(n, result);
    }
    result
}

/// The declaration a fixed entry is at: the earliest of `e`'s chain not in
/// an owned file, else the first declaration's place.
fn first_read_only(w: &mut Walk<'_>, e: DeclId) -> Option<DeclId> {
    let mut chain = w.chain(e);
    chain.reverse();
    for d in chain {
        if w.has_location(d) && !w.in_owned_file(d) {
            return Some(d);
        }
    }
    w.located(w.representative(e))
}

/// The subject path, line and column of `d`'s place; empty, 0, 0 if it
/// has none. Prefers the name token's spelling location when it lies in a
/// source buffer (so a declaration whose name is spelled inside a macro body
/// reports the macro header, matching `owned.rs`'s name-token rule — S18),
/// falling back to the expansion location for pasted/scratch-space names.
fn place(w: &Walk<'_>, d: Option<DeclId>) -> (Vec<u8>, u64, u64) {
    let Some(d) = d else { return (Vec::new(), 0, 0) };
    let loc = w.ast.decls.get(d).loc();
    let spelling = w.sm.spelling_loc(loc);
    let lc =
        if w.buffer_of(spelling).is_some() { w.sm.line_col(spelling) } else { w.sm.line_col(loc) };
    match lc {
        Some(p) => ((w.subject_path)(p.file), u64::from(p.line), u64::from(p.col)),
        None => (Vec::new(), 0, 0),
    }
}

/// When `d`'s reported file is not read-only by its own path and `d` was
/// entered through a read-only include chain or tainted by a skipped
/// read-only inclusion (WP-180 S2), the subject path of the first
/// read-only file that cut the chain; empty otherwise.
fn through_file(w: &mut Walk<'_>, d: Option<DeclId>) -> Vec<u8> {
    let Some(d) = d else { return Vec::new() };
    let loc = w.ast.decls.get(d).loc();
    let spelling = w.sm.spelling_loc(loc);
    if let Some(sf) = w.buffer_of(spelling)
        && w.file_read_only(sf)
    {
        return Vec::new();
    }
    let exp = w.sm.expansion_loc(loc);
    let Some(file) = w.buffer_of(exp) else { return Vec::new() };
    if w.file_read_only(file) {
        return Vec::new();
    }
    let mut at = w.sm.include_loc(exp);
    let mut steps = 0usize;
    while at.is_valid() && steps <= CHAIN_LIMIT {
        if let Some(f) = w.buffer_of(at)
            && w.file_read_only(f)
        {
            return (w.subject_path)(f);
        }
        at = w.sm.include_loc(at);
        steps += 1;
    }
    if let Some(cutter) = w.skipped_cutter(file) {
        return (w.subject_path)(cutter);
    }
    Vec::new()
}

fn name(w: &Walk<'_>, e: DeclId, kind: KeyKind) -> String {
    crate::names::entity_name(w.ast, w.representative(e), kind)
}

#[cfg(test)]
mod tests {
    use slip_model::keys::{KeyKind, Name, Parent, Rule, RuleTable};

    use super::{FixedAs, lists};
    use crate::{Detail, Input, Options, ReadOnly};

    /// WP-146 F1 & WP-150 item 9 (adapted for WP-208 height-checked memos):
    /// when `post_key` / `as_if_owned` / `chain_produced` cannot form a key
    /// (here at `DEPTH_LIMIT`), `lists` never silently drops the entry — it
    /// emits `Made { post: None }` for an owned entity and `FixedAs::Unkeyable`
    /// for a dependency entity.
    #[test]
    fn made_without_post_and_fixed_unkeyable_on_depth_abort() {
        let files = [("main.cpp", "namespace fresh { struct X {}; }\n")];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let rules = RuleTable::new(vec![Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: Name::Identifier(b"fresh".to_vec()),
            disc: None,
            to_parent: Parent::Root,
            to_name: Name::Identifier(b"old".to_vec()),
        }])
        .unwrap();
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                let path = |f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default();
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };

                // Owned: `post_key` refuses at `DEPTH_LIMIT` -> `Made { post: None }`.
                let opts_owned = Options {
                    rules: &rules,
                    read_only: ReadOnly::NO_FILE,
                    existing: &[],
                    existing_local: &[],
                    existing_openings: &[],
                    detail: Detail::None,
                    names: false,
                    rule_use: true,
                    owned_lists: false,
                    symbols: None,
                    reach_net: false,
                    tokens: &[],
                };
                let made = crate::walk::run_with(&input, &opts_owned, |w, _, _| {
                    // Re-seed `Counting` from a clean walk with `rule_use` on, then
                    // force `w.depth = DEPTH_LIMIT` before calling `lists`.
                    let mut w2 = crate::walk::Walk::new(&input, &rules);
                    w2.read_only = ReadOnly::NO_FILE;
                    w2.rule_use = Some(crate::rule_use::Counting::new(&[]));
                    w2.owned_state.record_parents = true;
                    crate::units::collect(&mut w2);
                    crate::local::number_all(&mut w2);
                    w2.ensure_ns_table();
                    let _ = w.keys.len();
                    for &(e, _) in &w2.queue.clone() {
                        let _ = w2.key(e);
                    }
                    let counting = w2.rule_use.take();
                    w2.depth = crate::walk::DEPTH_LIMIT;
                    w2.max_depth = crate::walk::DEPTH_LIMIT;
                    let (made, _) = lists(&mut w2, counting.as_ref());
                    w2.depth = 0;
                    w2.max_depth = 0;
                    made
                });
                let got_made: Vec<(String, bool)> = made
                    .iter()
                    .map(|m| {
                        (m.name.rsplit("::").next().unwrap_or("").to_owned(), m.post.is_some())
                    })
                    .collect();
                assert_eq!(got_made, [("X".to_owned(), false)], "{made:?}");

                // Dependency: `as_if_owned` / `chain_produced` refuse at `DEPTH_LIMIT`
                // -> `FixedAs::Unkeyable`.
                let mut w_dep = crate::walk::Walk::new(&input, &rules);
                w_dep.read_only = ReadOnly::EVERY_FILE;
                w_dep.rule_use = Some(crate::rule_use::Counting::new(&[]));
                w_dep.owned_state.record_parents = true;
                crate::units::collect(&mut w_dep);
                crate::local::number_all(&mut w_dep);
                w_dep.ensure_ns_table();
                for &(e, _) in &w_dep.queue.clone() {
                    let _ = w_dep.key(e);
                }
                let counting = w_dep.rule_use.take();
                w_dep.depth = crate::walk::DEPTH_LIMIT;
                w_dep.max_depth = crate::walk::DEPTH_LIMIT;
                let (_, fixed) = lists(&mut w_dep, counting.as_ref());
                w_dep.depth = 0;
                w_dep.max_depth = 0;
                let got_fixed: Vec<(String, FixedAs)> = fixed
                    .iter()
                    .map(|f| (f.name.rsplit("::").next().unwrap_or("").to_owned(), f.as_))
                    .collect();
                assert_eq!(got_fixed, [("X".to_owned(), FixedAs::Unkeyable)], "{fixed:?}");
            },
        )
        .expect("snippet parses");
    }

    /// The `fixed` entries of `acme::j()`, which is in the owned `main.cpp`, and of `acme::k()`,
    /// which is in the read-only `dep.h`, where `Options::existing` has both, under a rule for
    /// each pair of `renames`: the name, the test that put it there, and the rule of
    /// [`super::Fixed::moved`].
    fn fixed_of_existing(renames: &[(&str, &str)]) -> Vec<(String, FixedAs, Option<u64>)> {
        let files = [
            ("dep.h", "namespace acme { void k(); }\n"),
            ("main.cpp", "#include \"dep.h\"\nnamespace acme { void j(); }\n"),
        ];
        let snippet = slip_kiln::snippet::Snippet {
            files: &files,
            main: "main.cpp",
            include: &[""],
            std: "c++20",
        };
        let name = |name: &str| Name::Identifier(name.as_bytes().to_vec());
        let rule = |&(from, to): &(&str, &str)| Rule {
            kind: KeyKind::Namespace,
            parent: Parent::Root,
            name: name(from),
            disc: None,
            to_parent: Parent::Root,
            to_name: name(to),
        };
        let rules = RuleTable::new(renames.iter().map(rule).collect()).unwrap();
        let ownership = slip_model::transform::Ownership {
            owned: vec![b"/s".to_vec()],
            readonly: vec![b"/s/dep.h".to_vec()],
        };
        slip_kiln::snippet::parse_with_tables(
            &snippet,
            &slip_kiln::snippet::Extra::default(),
            |p| {
                let path = |f| {
                    let named = p.path(f).map(|s: &str| format!("/s/{s}").into_bytes());
                    named.unwrap_or_default()
                };
                let input = Input {
                    ast: p.ast,
                    sm: p.sm,
                    subject_path: &path,
                    inclusions: Some(p.inclusions()),
                };
                let lists = |read_only, existing: &[slip_model::Digest]| {
                    let options = Options {
                        rules: &rules,
                        read_only,
                        existing,
                        existing_local: &[],
                        existing_openings: &[],
                        detail: Detail::None,
                        names: false,
                        rule_use: true,
                        owned_lists: false,
                        symbols: None,
                        reach_net: false,
                        tokens: &[],
                    };
                    crate::digest(&input, &options).fixed
                };
                // Where no file is owned each entity has its own key.
                let all = lists(ReadOnly::EVERY_FILE, &[]);
                let mut existing: Vec<_> = all.iter().map(|f| f.key).collect();
                existing.sort();
                existing.dedup();
                assert_eq!(existing.len(), 2, "{all:?}");
                let files = crate::ReadOnlyFiles::new(Some(&ownership), p.sm, &path);
                let fixed = lists(ReadOnly::files(&files), &existing);
                let mut out: Vec<_> = fixed
                    .into_iter()
                    .map(|f| (f.name, f.as_, f.moved.map(|(_, rule)| rule)))
                    .collect();
                out.sort();
                out
            },
        )
        .expect("snippet parses")
    }

    /// WP-1154, `spec/landed/migrate/WP-1152.md` §2: an entity of a file that is not owned does
    /// not say what its key would be were it not in the list, so no reader's comparison makes it
    /// `made`.
    #[test]
    fn wp1154_only_an_owned_entity_can_have_moved() {
        let want = [("acme::j()", Some(0)), ("acme::k()", None)];
        let want = want.map(|(name, moved)| (name.to_owned(), FixedAs::M, moved));
        assert_eq!(fixed_of_existing(&[("acme", "legacy")]), want);
    }

    /// The same of an entry that is there for another test: a rule gives `neu::j` the key of
    /// `acme::j()`, and the entry for that stays `fixed`.
    #[test]
    fn wp1154_only_an_entry_of_what_a_rule_would_move_can_have_moved() {
        let found = fixed_of_existing(&[("acme", "legacy"), ("neu", "acme")]);
        let of = |as_| {
            let entry = found.iter().find(|(name, is, _)| name == "acme::j()" && *is == as_);
            entry.unwrap_or_else(|| panic!("{found:?}")).2
        };
        // The table has the rule for the shorter name first.
        assert_eq!((of(FixedAs::T), of(FixedAs::M)), (None, Some(1)));
    }
}
