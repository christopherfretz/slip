//! Which declarations hold a string literal the image changes
//! (`spec/verify.md` §4.4): a literal made by `#` of a macro argument with an
//! edited token, by the front end's stringization record.
//!
//! Read after every strict output is made, and by no digest. A literal met in
//! a unit's own stream belongs to that unit, whatever the unit's row says. The
//! rest are met in no such stream (an array bound, a template argument, an
//! operand that is not evaluated): each belongs to the declaration it is
//! written in, by the front end's records. If no record says, the
//! declarations with an indeterminate row are the ones that may hold it.

use std::collections::{BTreeMap, HashMap, HashSet};

use slip_kiln::kiln::ast::dump::for_each_decl_expr;
use slip_kiln::kiln::ast::expr::ExprKind;
use slip_kiln::kiln::ast::{Ast, DeclId, ExprId};
use slip_kiln::kiln::lex::{Interner, LexOptions};
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::written::expr_type_exprs;
use slip_model::Digest;
use slip_model::keys::KeyKind;
use slip_model::overlay::{Overlay, OverlaySpan};

use crate::Cause;
use crate::relax_str::stringized_argument;
use crate::units::Written;
use crate::walk::Walk;

/// The changed string literals of one declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedUnit {
    pub key: Digest,
    /// The unit's group file (subject path).
    pub file: Vec<u8>,
    pub name: String,
    pub count: u64,
    /// Whether a unit counted here has an indeterminate row.
    pub indeterminate: bool,
}

/// What a post-image walk with [`crate::relax::Relax::with_overlay`] says of
/// the literals the overlay changes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChangedStrings {
    /// Every declaration that holds one, determinate or not, ascending by
    /// `(key, file)`.
    pub units: Vec<ChangedUnit>,
    /// With a changed literal no record places: the declarations that may
    /// hold it, ascending by `(key, file)`.
    pub unplaced: Vec<Unplaced>,
}

/// A declaration's key and file, and the causes of its indeterminate units.
pub type Unplaced = ((Digest, Vec<u8>), Vec<Cause>);

/// The overlay's edits by file, each file's entry looked up once.
pub(crate) struct Edited<'a> {
    overlay: &'a Overlay,
    interner: Interner,
    entries: HashMap<FileId, Option<usize>>,
}

impl<'a> Edited<'a> {
    pub(crate) fn new(overlay: &'a Overlay) -> Edited<'a> {
        Edited { overlay, interner: Interner::new(), entries: HashMap::new() }
    }

    fn spans(&mut self, file: FileId, path: &dyn Fn(FileId) -> Vec<u8>) -> &'a [OverlaySpan] {
        let overlay = self.overlay;
        let at = *self.entries.entry(file).or_insert_with(|| {
            overlay.files.binary_search_by(|f| f.path.as_slice().cmp(&path(file))).ok()
        });
        at.map_or(&[], |i| &overlay.files[i].spans)
    }
}

/// Whether an edit writes a byte of `[lo, hi)` in the post-image, or removes
/// text at one of its ends or inside it.
fn touched(spans: &[OverlaySpan], lo: u64, hi: u64) -> bool {
    let from = spans.partition_point(|s| s.post_hi < lo);
    spans[from..].iter().take_while(|s| s.post_lo <= hi).any(|s| {
        if s.post_lo == s.post_hi { s.pre_lo < s.pre_hi } else { s.post_lo < hi && lo < s.post_hi }
    })
}

impl Walk<'_> {
    /// The location of `expr`, a string literal, when the image changes it.
    pub(crate) fn changed_string(&mut self, expr: ExprId) -> Option<Loc> {
        let (ast, sm, path) = (self.ast, self.sm, self.subject_path);
        let state = self.relax.as_mut()?;
        let pp = state.config.tables.pp_record?;
        let edited = state.edited.as_mut()?;
        ast.string_token_locs(expr)
            .any(|piece| {
                stringized_argument(sm, pp, piece).into_iter().flatten().any(|(token, _)| {
                    crate::relax_str::spelling_token(
                        sm,
                        &edited.interner,
                        token,
                        LexOptions::default(),
                    )
                    .is_some_and(|(file, (lo, hi), _)| {
                        touched(edited.spans(file, path), u64::from(lo), u64::from(hi))
                    })
                })
            })
            .then(|| ast.exprs.get(expr).loc())
    }
}

/// The declaration a unit reports for: itself, or the one it is a part of.
/// `None` for what no declaration of the program holds a literal in.
fn declaration(u: &Written) -> Option<Digest> {
    u.entity?;
    (u.kind != KeyKind::Namespace).then(|| u.owner().unwrap_or(u.key))
}

/// The declarations that hold an expression outside every unit's own stream,
/// by the front end's records of the expressions written on a declaration
/// and in the types and names of an expression.
struct Holders<'a> {
    ast: &'a Ast,
    /// Of each expression, those it is written in.
    parents: HashMap<ExprId, Vec<ExprId>>,
    /// The entities with a unit of their own.
    entities: HashSet<DeclId>,
}

impl<'a> Holders<'a> {
    fn new(ast: &'a Ast, written: &[Written]) -> Holders<'a> {
        let mut parents: HashMap<ExprId, Vec<ExprId>> = HashMap::new();
        let mut children = Vec::new();
        for raw in 1..=ast.exprs.len() {
            let Some(parent) = u32::try_from(raw).ok().map(ExprId::new) else { continue };
            children.clear();
            ast.exprs.children_into(parent, &ast.lists, &mut children);
            expr_type_exprs(ast, parent, &mut children);
            for &child in &children {
                parents.entry(child).or_default().push(parent);
            }
        }
        let entities = written
            .iter()
            .filter(|u| u.kind != KeyKind::Namespace)
            .filter_map(|u| u.entity)
            .collect();
        Holders { ast, parents, entities }
    }

    /// The innermost entities one of `literals` is written in. Empty when no
    /// record says.
    fn of(&self, literals: &[ExprId]) -> HashSet<DeclId> {
        let ast = self.ast;
        let mut above: HashSet<ExprId> = HashSet::new();
        let mut todo = literals.to_vec();
        while let Some(e) = todo.pop() {
            if above.insert(e) {
                todo.extend(self.parents.get(&e).into_iter().flatten());
            }
        }
        let mut held = HashSet::new();
        let mut on = Vec::new();
        for d in ast.decls.ids() {
            on.clear();
            ast.decl_written_exprs(d, &mut on);
            if on.iter().any(|e| above.contains(e)) {
                held.extend(self.entity(d));
            }
        }
        for &d in &self.entities {
            let mut inside = false;
            for_each_decl_expr(ast, d, |e| inside |= above.contains(&e));
            if inside {
                held.insert(d);
            }
        }
        let outer: HashSet<DeclId> = held
            .iter()
            .filter_map(|&d| ast.semantic_parent(d))
            .filter_map(|d| self.entity(d))
            .collect();
        held.retain(|d| !outer.contains(d));
        held
    }

    /// The entity `d` declares or is a part of.
    fn entity(&self, d: DeclId) -> Option<DeclId> {
        let mut at = Some(d);
        while let Some(d) = at {
            let first = self.ast.first(d);
            if self.entities.contains(&first) {
                return Some(first);
            }
            at = self.ast.semantic_parent(d);
        }
        None
    }
}

/// The declaration's unit and whether its row is indeterminate, for each
/// entity of `held`.
fn units_of<'a>(written: &'a [Written], held: &HashSet<DeclId>) -> Vec<(&'a Written, bool)> {
    let of = |u: &&Written| u.entity.is_some_and(|e| held.contains(&e));
    let undecided = |unit: &Written| {
        written.iter().filter(of).any(|u| u.cause().is_some() && declaration(u) == Some(unit.key))
    };
    written.iter().filter(of).filter(|u| u.owner().is_none()).map(|u| (u, undecided(u))).collect()
}

/// What the changed literals in no unit's own stream add, given for each the
/// entities that hold it: one literal to every holder's unit, or, for a
/// literal no record places, every declaration with an indeterminate unit.
pub(crate) fn place<'a>(
    written: &'a [Written],
    literals: &[HashSet<DeclId>],
) -> (Vec<(&'a Written, bool)>, Vec<Unplaced>) {
    let mut placed = Vec::new();
    let mut anywhere = false;
    for held in literals {
        let units = units_of(written, held);
        anywhere |= units.is_empty();
        placed.extend(units);
    }
    let mut may: BTreeMap<(Digest, Vec<u8>), Vec<Cause>> = BTreeMap::new();
    for u in written.iter().filter(|u| anywhere && u.cause().is_some()) {
        let Some(key) = declaration(u) else { continue };
        let causes = may.entry((key, u.file.to_vec())).or_default();
        for &c in u.causes() {
            if !causes.contains(&c) {
                causes.push(c);
            }
        }
    }
    (placed, may.into_iter().collect())
}

pub(crate) fn collect(w: &mut Walk<'_>, written: &[Written]) -> ChangedStrings {
    if w.relax.as_ref().is_none_or(|r| r.edited.is_none()) {
        return ChangedStrings::default();
    }
    // One literal can have several nodes (a template's and its instances'),
    // so what is met is the literal as written.
    let met: HashSet<Loc> =
        written.iter().flat_map(|u| u.changed_strings().iter().copied()).collect();
    let ast = w.ast;
    let mut elsewhere: BTreeMap<Loc, Vec<ExprId>> = BTreeMap::new();
    for e in (1..=ast.exprs.len()).filter_map(|raw| u32::try_from(raw).ok().map(ExprId::new)) {
        if ast.exprs.get(e).kind() == ExprKind::StringLiteral
            && let Some(loc) = w.changed_string(e)
            && !met.contains(&loc)
        {
            elsewhere.entry(loc).or_default().push(e);
        }
    }
    let mut literals = Vec::new();
    if !elsewhere.is_empty() {
        let holders = Holders::new(ast, written);
        literals.extend(elsewhere.values().map(|nodes| holders.of(nodes)));
    }
    let (placed, unplaced) = place(written, &literals);

    let own = written
        .iter()
        .filter(|u| !u.changed_strings().is_empty())
        .map(|u| (u, u.changed_strings().len() as u64, u.cause().is_some()));
    let found: Vec<_> = own.chain(placed.into_iter().map(|(u, i)| (u, 1, i))).collect();
    let shown = crate::names::names(w, &found.iter().map(|x| x.0.clone()).collect::<Vec<_>>());
    let mut units: BTreeMap<(Digest, Vec<u8>), ChangedUnit> = BTreeMap::new();
    for (u, count, indeterminate) in found {
        let file = u.file.to_vec();
        units
            .entry((u.key, file.clone()))
            .and_modify(|x| {
                x.count += count;
                x.indeterminate |= indeterminate;
            })
            .or_insert_with(|| ChangedUnit {
                key: u.key,
                file,
                name: shown
                    .binary_search_by(|(k, _)| k.cmp(&u.key))
                    .map_or_else(|_| String::new(), |at| shown[at].1.clone()),
                count,
                indeterminate,
            });
    }
    ChangedStrings { units: units.into_values().collect(), unplaced }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A span that writes text counts where it shares a byte with the token;
    /// one that only removes text counts at the token's ends too.
    #[test]
    fn an_edit_touches_the_token_it_changes() {
        let span = |pre: (u64, u64), post: (u64, u64)| OverlaySpan {
            pre_lo: pre.0,
            pre_hi: pre.1,
            post_lo: post.0,
            post_hi: post.1,
        };
        let spans = [span((2, 4), (2, 6)), span((10, 18), (12, 12)), span((30, 30), (24, 30))];
        for (lo, hi, want) in [
            (0, 2, false),
            (0, 3, true),
            (3, 4, true),
            (5, 9, true),
            (6, 9, false),
            (8, 12, true),
            (10, 14, true),
            (12, 13, true),
            (13, 24, false),
            (13, 25, true),
            (24, 30, true),
            (29, 40, true),
            (30, 40, false),
        ] {
            assert_eq!(touched(&spans, lo, hi), want, "{lo}..{hi}");
        }
        assert!(!touched(&[], 0, 9));
    }
}
