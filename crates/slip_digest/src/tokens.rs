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
//!    passes (no instantiation of this observer depends on the name); such
//!    a node is counted (`digest.tokens.without_rows`), and the run's
//!    report lists the observers that have one.
//!
//! and only where the name is written straight into a unit's own stream
//! (not inside a key, a type or a profile, where one spelling stands for
//! several uses). Anything else is written as before, so a token the rule
//! does not reach leaves its holder different: a `changed` finding.
//!
//! Everything else of the holder is compared as before: a name beside the
//! token that binds another entity, the found set of an unqualified call
//! (mapped by the rules), each instantiation (which writes the resolved
//! reference by its mapped key). With no token nothing here runs and no
//! byte moves.

use std::collections::HashMap;

use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::written_refs::{PatternNode, WrittenRefId};
use slip_kiln::kiln::ast::{DeclId, ExprId};
use slip_kiln::kiln::source::FileId;
use slip_model::declared::Token;
use slip_model::keys::Name;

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
    /// (this observer instantiates nothing that depends on the name, so
    /// the evidence is another observer's rows): counted so the report can
    /// list the observers (`digest.tokens.without_rows`).
    pub(crate) without_rows: u64,
    /// Whether the walk was given tokens (the counters are written then).
    pub(crate) declared: bool,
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

impl Walk<'_> {
    /// Decides, once before any unit is written, which pattern nodes the
    /// walk respells for `tokens` (the module's rules 1 to 3).
    pub(crate) fn init_respell(&mut self, tokens: &[Token]) {
        if tokens.is_empty() {
            return;
        }
        self.respell.declared = true;
        let by_place: HashMap<(&[u8], u64), &Token> =
            tokens.iter().map(|t| ((t.file.as_slice(), t.lo), t)).collect();
        let mut paths: HashMap<FileId, Vec<u8>> = HashMap::new();
        let mut candidates: Vec<(ExprId, WrittenRefId, &Token)> = Vec::new();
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
            let Some(&token) = by_place.get(&(path.as_slice(), u64::from(off))) else {
                continue;
            };
            let named = matches!(
                crate::expr_dep::decl_name(self, word),
                Some((Name::Identifier(text), None)) if text == token.now
            );
            if named {
                candidates.push((e, entry, token));
            }
        }
        // In node order, so that the keys asked for below are asked for in
        // one order whatever order the table's map iterates in.
        candidates.sort_by_key(|&(e, entry, _)| (e, entry));
        // One answer per entry: several nodes can share one (Kiln §18.9.4).
        // (passes, has no row).
        let mut decided: HashMap<WrittenRefId, (bool, bool)> = HashMap::new();
        let mut rows: Option<HashMap<WrittenRefId, Vec<Option<DeclId>>>> = None;
        for (e, entry, token) in candidates {
            self.respell.at_token += 1;
            let (passes, rowless) = if let Some(&p) = decided.get(&entry) {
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
                decided.insert(entry, (p, entities.is_empty()));
                (p, entities.is_empty())
            };
            if passes {
                self.respell.respelled += 1;
                if rowless {
                    self.respell.without_rows += 1;
                }
                self.respell.nodes.insert(e, token.was.clone());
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
    /// it here: in a unit's own stream, in full.
    pub(crate) fn respelled_name(&self, e: ExprId) -> Option<Vec<u8>> {
        if !self.unit_level() || self.unit.expr.profile.is_some() {
            return None;
        }
        self.respell.of(e).map(<[u8]>::to_vec)
    }
}
