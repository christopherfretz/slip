//! Dependent names compared mapped (`spec/digest.md` §8.2; WP-154, the
//! offering form).
//!
//! A rename that edits a dependent name declares the edited token
//! (`Declared.tokens`: a post-image file, a byte range, the name before and
//! the name after). The walk of the post-image writes the name of a
//! dependent name node as its old spelling when all of these hold:
//!
//! 1. the node is a pattern node (`PatternNode::Expr`, Kiln `spec/ast.md`
//!    §18.9.4) of a dependent name expression (`UnresolvedLookupExpr`,
//!    `DependentScopeDeclRefExpr`, `CXXDependentScopeMemberExpr`);
//! 2. its entry's name (Kiln §18.2 `range`: the name only), taken to where
//!    it is spelled, starts at a token's place, and the node's name is the
//!    identifier `now` of that token;
//! 3. **every row** of the entry in this parse (Kiln's per-specialisation
//!    table, §18.9) has an entity, and that entity's origin
//!    (`slip_kiln::written::origin_in`) gets its key, under the run's rules
//!    and ownership, through a rule that applies to it and that renames
//!    `was` to `now` (its `name` is `now`, its `to_name` is `was`): each
//!    instantiated use denotes a renamed subject. An entry with no row
//!    is compared mapped too (no instantiation of this observer depends on
//!    the name), counted (`digest.tokens.without_rows`), and left to the
//!    run: it is verified only where another observer vouches the same
//!    copy of the pattern, else it is residue `not_instantiated`
//!    (`slip_verify::tokens`);
//!
//! and only where the name is written straight into a unit's own stream
//! (not inside a key, a type or a profile, where one spelling stands for
//! several uses). Anything else is written as before, so a token the rule
//! does not reach leaves its holder different: a `changed` finding.
//!
//! **Homes.** For the run's cover check each entry respelled is given its
//! homes (`token_homes`, shard section 39): the determinate units whose
//! stream wrote the name, as `(key, digest, ordinal)`, the ordinal being
//! the entry's rank among the token's entries with that unit as a home in
//! the order of their name locations. The walk notes each node it writes
//! respelled in the unit being written, and the unit's stream, when it is
//! hashed, gives the digest; the digest names the unit. An entry is
//! `complete` only when every write of its name was traced to exactly one
//! determinate unit; one that is not is never covered and covers nothing.
//!
//! Everything else of the holder is compared as before: a name beside the
//! token that binds another entity, the found set of an unqualified call
//! (mapped by the rules), each instantiation (which writes the resolved
//! reference by its mapped key). With no token nothing here runs and no
//! byte moves.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::written_refs::{PatternNode, WrittenRefId};
use slip_kiln::kiln::ast::{DeclId, ExprId};
use slip_kiln::kiln::source::FileId;
use slip_model::Digest;
use slip_model::declared::Token;
use slip_model::keys::Name;
use slip_model::token_homes::{EntryHomes, TokenHomes};
use slip_model::token_use::Home;

use crate::units::Written;
use crate::walk::Walk;

/// The nodes the walk respells, with their counts.
#[derive(Debug, Default)]
pub(crate) struct Respell {
    /// Each node respelled, with the name it is written as (`Token.was`).
    nodes: HashMap<ExprId, Vec<u8>>,
    /// Pattern nodes at a declared token with its new name.
    pub(crate) at_token: u64,
    /// Of those, the nodes respelled.
    pub(crate) respelled: u64,
    /// Of those, the nodes not respelled because a row of the entry has no
    /// entity or binds something no rule renames from `was` to `now`.
    pub(crate) rows_failed: u64,
    /// Of the nodes respelled, those whose entry has no row in this parse
    /// (this observer instantiates nothing that depends on the name):
    /// a count only (`digest.tokens.without_rows`); whether such an entry
    /// verifies is the run's cover check (`slip_verify::tokens`).
    pub(crate) without_rows: u64,
    /// Whether the walk was given tokens (the counters are written then).
    pub(crate) declared: bool,
    /// Each node respelled: its entry, the token's index, and the entry's
    /// rows with an entity.
    entry_of: HashMap<ExprId, (WrittenRefId, u64, u64)>,
    /// How many times the walk wrote each node respelled, outside the
    /// numbering mode (whose bytes are no digest's).
    hits: HashMap<ExprId, u64>,
    /// Each write traced to the unit stream that held it, by the digest of
    /// that stream.
    homed: Vec<(Digest, ExprId)>,
}

impl Respell {
    /// The old spelling node `e` is written with, if it is respelled.
    pub(crate) fn of(&self, e: ExprId) -> Option<&[u8]> {
        if self.nodes.is_empty() { None } else { self.nodes.get(&e).map(Vec::as_slice) }
    }
}

/// The name word of a dependent name expression of one of the three kinds.
fn name_word(kind: ExprKind, a: u32, b: u32) -> Option<u32> {
    match kind {
        ExprKind::UnresolvedLookupExpr => Some(a),
        ExprKind::DependentScopeDeclRefExpr | ExprKind::CXXDependentScopeMemberExpr => Some(b),
        _ => None,
    }
}

/// Per entry: its token, its rows, and its units by key and digest.
type Entries = BTreeMap<WrittenRefId, (u64, u64, BTreeSet<(Digest, Digest)>)>;

impl Walk<'_> {
    /// Decides, once before any unit is written, which pattern nodes the
    /// walk respells for `tokens` (the module's rules 1 to 3).
    pub(crate) fn init_respell(&mut self, tokens: &[Token]) {
        if tokens.is_empty() {
            return;
        }
        self.respell.declared = true;
        let by_place: HashMap<(&[u8], u64), (u64, &Token)> = tokens
            .iter()
            .enumerate()
            .map(|(i, t)| ((t.file.as_slice(), t.lo), (i as u64, t)))
            .collect();
        let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
        let mut candidates: Vec<(ExprId, WrittenRefId, u64, &Token)> = Vec::new();
        let ast = self.ast;
        for (node, entry) in ast.written_refs.pattern_nodes() {
            let PatternNode::Expr(e) = node else { continue };
            let n = ast.exprs.get(e);
            let Some(word) = name_word(n.kind(), n.a(), n.b()) else { continue };
            let lo = ast.written_refs.get(entry).range.lo;
            let spelled = if self.sm.is_macro_loc(lo) { self.sm.spelling_loc(lo) } else { lo };
            let Some((file, off)) = self.sm.offset_of(spelled) else { continue };
            let path = paths.entry(file).or_insert_with(|| (self.subject_path)(file));
            if path.is_empty() {
                continue;
            }
            let Some(&(index, token)) = by_place.get(&(path.as_slice(), u64::from(off))) else {
                continue;
            };
            let named = matches!(
                crate::expr_dep::decl_name(self, word),
                Some((Name::Identifier(text), None)) if text == token.now
            );
            if named {
                candidates.push((e, entry, index, token));
            }
        }
        // In node order, so that the keys asked for below are asked for in
        // one order whatever order the table's map iterates in.
        candidates.sort_by_key(|&(e, entry, _, _)| (e, entry));
        // One answer per entry: several nodes can share one (Kiln §18.9.4).
        // (passes, rows with an entity).
        let mut decided: HashMap<WrittenRefId, (bool, u64)> = HashMap::new();
        let mut rows: Option<HashMap<WrittenRefId, Vec<Option<DeclId>>>> = None;
        for (e, entry, index, token) in candidates {
            self.respell.at_token += 1;
            let (passes, n) = if let Some(&p) = decided.get(&entry) {
                p
            } else {
                let by_entry = rows.get_or_insert_with(|| {
                    let mut m: HashMap<WrittenRefId, Vec<Option<DeclId>>> = HashMap::new();
                    for (_, r) in ast.written_refs.specs() {
                        m.entry(r.entry).or_default().push(r.entity);
                    }
                    m
                });
                let entities = by_entry.get(&entry).cloned().unwrap_or_default();
                let p = entities
                    .iter()
                    .all(|d| d.is_some_and(|d| self.renamed_by_rule(d, &token.was, &token.now)));
                let n = entities.len() as u64;
                decided.insert(entry, (p, n));
                (p, n)
            };
            if passes {
                self.respell.respelled += 1;
                if n == 0 {
                    self.respell.without_rows += 1;
                }
                self.respell.nodes.insert(e, token.was.clone());
                self.respell.entry_of.insert(e, (entry, index, n));
            } else {
                self.respell.rows_failed += 1;
            }
        }
    }

    /// Rule 3 for one row's entity: its origin's key is given by a rule
    /// that applies to the origin and renames `was` to `now`.
    fn renamed_by_rule(&mut self, d: DeclId, was: &[u8], now: &[u8]) -> bool {
        let origin = slip_kiln::written::origin_in(self.ast, d);
        let Some((e, key)) = self.own_key(origin) else { return false };
        if !self.rule_applies(e, None) {
            return false;
        }
        let Some(i) = self.rules.matching(&key) else { return false };
        let rule = &self.rules.rules()[i];
        matches!(&rule.name, Name::Identifier(n) if n.as_slice() == now)
            && matches!(&rule.to_name, Name::Identifier(w) if w.as_slice() == was)
    }

    /// The old spelling of dependent name node `e`, when the walk respells
    /// it here: in a unit's own stream, in full. The write is noted in the
    /// unit being written, for its homes, unless the numbering mode is on.
    pub(crate) fn respelled_name(&mut self, e: ExprId) -> Option<Vec<u8>> {
        if !self.unit_level() || self.unit.expr.profile.is_some() {
            return None;
        }
        let was = self.respell.of(e).map(<[u8]>::to_vec)?;
        if !crate::local::numbering_mode(self) {
            *self.respell.hits.entry(e).or_default() += 1;
            self.unit.respelled.push(e);
        }
        Some(was)
    }

    /// The unit being written was hashed to `digest`: the respelled writes
    /// of its stream have that unit as their home.
    pub(crate) fn respell_unit(&mut self, digest: Digest) {
        if self.unit.respelled.is_empty() {
            return;
        }
        let nodes = std::mem::take(&mut self.unit.respelled);
        self.respell.homed.extend(nodes.into_iter().map(|e| (digest, e)));
    }

    /// Each token's respelled entries with their homes, from the units the
    /// walk wrote (the module's "Homes"); empty when nothing was respelled.
    pub(crate) fn token_homes(&self, written: &[Written]) -> Vec<TokenHomes> {
        let r = &self.respell;
        if r.entry_of.is_empty() {
            return Vec::new();
        }
        // The units by digest: a home is a digest that names exactly one
        // unit, and that unit is determinate.
        let mut by_digest: HashMap<Digest, Vec<&Written>> = HashMap::new();
        for u in written {
            by_digest.entry(u.digest).or_default().push(u);
        }
        let mut traced: HashMap<ExprId, u64> = HashMap::new();
        // Per entry: (token, rows, units by key and digest).
        let mut entries: Entries = BTreeMap::new();
        let mut incomplete: BTreeSet<WrittenRefId> = BTreeSet::new();
        for (&e, &(entry, token, rows)) in &r.entry_of {
            entries.entry(entry).or_insert_with(|| (token, rows, BTreeSet::new()));
            if r.hits.get(&e).copied().unwrap_or(0) == 0 {
                // Never written into a unit's stream: no home, nothing to
                // cover it with.
                incomplete.insert(entry);
            }
        }
        for &(digest, e) in &r.homed {
            let Some(&(entry, _, _)) = r.entry_of.get(&e) else { continue };
            match by_digest.get(&digest).map(Vec::as_slice) {
                Some([u]) if u.cause().is_none() && !u.collided => {
                    *traced.entry(e).or_default() += 1;
                    if let Some(x) = entries.get_mut(&entry) {
                        x.2.insert((u.key, u.digest));
                    }
                }
                _ => {
                    incomplete.insert(entry);
                }
            }
        }
        for (e, &n) in &r.hits {
            if traced.get(e).copied().unwrap_or(0) != n
                && let Some(&(entry, _, _)) = r.entry_of.get(e)
            {
                incomplete.insert(entry);
            }
        }
        // The ordinals: per token and unit, the entries in the order of
        // their name locations.
        let ast = self.ast;
        let mut ranked: BTreeMap<(u64, Digest, Digest), Vec<WrittenRefId>> = BTreeMap::new();
        for (&entry, (token, _, units)) in &entries {
            for &(key, digest) in units {
                ranked.entry((*token, key, digest)).or_default().push(entry);
            }
        }
        let mut ordinal: HashMap<(WrittenRefId, Digest, Digest), u64> = HashMap::new();
        for ((_, key, digest), mut list) in ranked {
            list.sort_by_key(|&x| (ast.written_refs.get(x).range.lo, x));
            for (i, x) in list.into_iter().enumerate() {
                ordinal.insert((x, key, digest), i as u64);
            }
        }
        let mut by_token: BTreeMap<u64, Vec<(WrittenRefId, EntryHomes)>> = BTreeMap::new();
        for (entry, (token, rows, units)) in entries {
            let complete = !incomplete.contains(&entry) && !units.is_empty();
            let mut homes: Vec<Home> = units
                .into_iter()
                .map(|(key, digest)| Home {
                    key,
                    digest,
                    ordinal: ordinal.get(&(entry, key, digest)).copied().unwrap_or(0),
                })
                .collect();
            homes.sort_by_key(|h| (h.key, h.digest, h.ordinal));
            by_token.entry(token).or_default().push((entry, EntryHomes { rows, complete, homes }));
        }
        by_token
            .into_iter()
            .map(|(token, mut list)| {
                list.sort_by_key(|&(x, _)| (ast.written_refs.get(x).range.lo, x));
                TokenHomes { token, entries: list.into_iter().map(|(_, h)| h).collect() }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wp294_only_dependent_name_writers_supply_a_word() {
        // A pattern node at the same location may carry a declaration
        // index in a(), not a name. It must never enter the counters.
        assert_eq!(name_word(ExprKind::DeclRefExpr, 1, 2), None);
        assert_eq!(name_word(ExprKind::MemberExpr, 1, 2), None);
        assert_eq!(name_word(ExprKind::UnresolvedLookupExpr, 1, 2), Some(1));
        assert_eq!(name_word(ExprKind::DependentScopeDeclRefExpr, 1, 2), Some(2));
        assert_eq!(name_word(ExprKind::CXXDependentScopeMemberExpr, 1, 2), Some(2));
    }
}
