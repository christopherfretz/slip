//! The placement world π (`spec/migrate.md` §11.2; design 195-K §2.2; WP-248).
//!
//! π gives every lexical namespace-scope declaration of the unit its side after
//! the plan: `M` when its root opening is renamed by `plan_blocks` (and it is in
//! no wrap run a wrap claim is emitted for: none is, until WP-194), `S` when it
//! is under the root otherwise, `Out` when it is not under the root. Any other
//! declaration takes the side of the namespace-scope declaration that holds it
//! lexically (a member of a class, a local, a hidden friend: its carrier).
//!
//! **RQ-1.** π is read from the plan's claims (a `replace` at the root opening's
//! name token), never from the stay set. The stay set gives σ; H (placement
//! honesty) is σ = π for every member of every owned root opening the plan
//! renames or keeps, and a unit that breaks it is a broken basis
//! ([`World::h_violations`]; the map fails, [`super::census_unit`]).

use std::collections::{HashMap, HashSet};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::source::FileId;
use slip_kiln::sites::{Located, Sites};
use slip_model::edits::{Stance, tiers};
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::Ownership;

use super::super::blocks::{MigrateClaimBuilder, opening_anchor, opening_file_span, opening_start};
use super::super::{FileCache, NsCache, is_synthetic_or_invalid, namespace_scope_unit, unit_key};

/// Bound on every walk up a context chain.
const MAX_CTX: usize = 1024;

/// The side of a declaration after the plan (π), or of a unit in the stay set (σ).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// Under the root, in an opening the plan renames: it moves to `--to`.
    M,
    /// Under the root, in an opening the plan does not rename: it stays.
    S,
    /// Not under the root.
    Out,
}

impl Side {
    /// The lower-case name used in counters and reports.
    pub fn name(self) -> &'static str {
        match self {
            Side::M => "m",
            Side::S => "s",
            Side::Out => "out",
        }
    }
}

/// What the plan claims at a root opening's name token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Planned {
    /// A `replace`: the opening is renamed (π = `M`).
    Renamed,
    /// A `keep` and no `replace`: the opening keeps its name (π = `S`).
    Kept,
    /// Neither (a refusal, an uneditable name, a read-only file): π = `S`, and H
    /// is not checked at it (a refused block is not applied this round).
    Other,
}

/// An opening the plan refuses at its anchor (WP-253, §11.3), a root or a nested
/// one: its file's canonical path and the opening's offset there.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RefusedRoot {
    /// The canonical path of the file the opening starts in.
    pub path: Vec<u8>,
    /// The offset of the opening's first byte (`opening_start`).
    pub offset: u64,
}

/// One break of H: a unit placed by the plan on one side and by the stay set on
/// the other (`spec/migrate.md` §11.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HViolation {
    /// The unit's display name (the name a `stay` names it by is not needed: this is
    /// a broken basis, not a refusal).
    pub unit: String,
    /// The member declaration of the root opening that carries it.
    pub decl: DeclId,
    /// The unit's entity (the declaration its key is computed from).
    pub entity: DeclId,
    /// π of the declaration.
    pub pi: Side,
    /// σ of its unit.
    pub sigma: Side,
}

/// The placement world of one unit under one plan.
pub struct World<'u> {
    ast: &'u Ast,
    /// Every root opening (a `Namespace` declaration whose path is `rule.from`) of
    /// the unit, with what the plan claims at its name token.
    roots: HashMap<DeclId, Planned>,
    /// The openings under the root (root openings and nested ones) at whose anchor
    /// the plan writes a `refuse` (WP-253): their blocks are not applied this
    /// round, so π read in them is not the round's answer. π itself is unchanged.
    refused: HashSet<DeclId>,
    /// Memo of [`World::side`].
    memo: HashMap<DeclId, Side>,
}

impl std::fmt::Debug for World<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("World").field("roots", &self.roots.len()).finish_non_exhaustive()
    }
}

impl<'u> World<'u> {
    /// Builds π for `unit` from the claims `builder` holds (`plan_blocks`' output
    /// for this unit, `spec/migrate.md` §11.2).
    ///
    /// # Errors
    ///
    /// When `builder` holds an insertion claim: a wrap run is placed `S` inside a
    /// renamed opening, which this world does not read yet (WP-194 and package K6
    /// wire it); failing closed is the only honest answer until then. Likewise
    /// when the plan holds a `replace` anywhere but at the tier-0 name token of a
    /// root opening (a macro body or argument, a macro invocation).
    pub fn build(
        unit: &Unit<'u>,
        rule: &MigrateRule,
        ownership: &Ownership,
        builder: &MigrateClaimBuilder,
    ) -> Result<World<'u>, String> {
        if builder.has_insertions() {
            return Err(
                "requalify world: the plan holds an insertion claim (a wrap); π of a wrap run \
                 is not read before package K6"
                    .to_owned(),
            );
        }
        let ast = unit.ast();
        let old_ident = rule.from.last().ok_or("migrate rule `from` is empty")?.as_slice();
        let sites = Sites::new(unit, ownership);
        let mut ns_cache = NsCache::new(rule);
        let mut roots = HashMap::new();
        let mut placed = HashSet::new();
        let refuse_sites: HashSet<(FileId, u64, u64)> = builder.refuse_sites().collect();
        let mut refused = HashSet::new();
        for d in ast.decls.ids() {
            if ast.decls.get(d).kind() != DeclKind::Namespace {
                continue;
            }
            let path = ns_cache.path_with_anon(ast, d);
            if !path.starts_with(&rule.from) {
                continue;
            }
            // The plan's own anchor for a refusal at this opening (`opening_anchor`,
            // the one `plan_blocks` writes a block refusal at, a root's or a nested
            // opening's alike).
            if !refuse_sites.is_empty()
                && let Some(ext) = ast.decl_extents.get(d)
                && let Some((open_file, open_offset)) = opening_start(unit.sm(), ext.full)
            {
                let close = opening_file_span(unit.sm(), ext.full).map(|(_, _, hi)| hi);
                let (file, lo, hi, _, _) =
                    opening_anchor(unit, ext.full.lo, open_file, open_offset, close);
                if refuse_sites.contains(&(file, lo, hi)) {
                    refused.insert(d);
                }
            }
            // A nested opening: refused or not, π is its root's.
            if path.len() != rule.from.len() {
                continue;
            }
            let mut renamed_at = None;
            let planned = match ast.decl_extents.get(d) {
                Some(ext) => match sites.name_token(ext.name, old_ident) {
                    Located::At { file, lo, hi, tier: tiers::T0, macro_site: None } => {
                        let stances = builder.stances_at(file, lo, hi);
                        if stances.contains(&Stance::Replace) {
                            renamed_at = Some((file, lo, hi));
                            Planned::Renamed
                        } else if stances.contains(&Stance::Keep) {
                            Planned::Kept
                        } else {
                            Planned::Other
                        }
                    }
                    // Not a tier-0 file token: on `main` the plan never renames such an
                    // opening (it is refused, `macro_body` or `crossing`, §9), so π is
                    // `S`; a `replace` written for it is caught below.
                    Located::At { .. } | Located::Refused { .. } => Planned::Other,
                },
                None => Planned::Other,
            };
            if planned == Planned::Renamed {
                placed.insert(renamed_at.take().expect("a renamed root has its name token"));
            }
            roots.insert(d, planned);
        }
        // Every `replace` must rename a root opening at its tier-0 name token, the
        // only rename π reads; any other (a macro body or argument, a macro
        // invocation, an opening without an extent, any future anchor) is a rename π
        // cannot place yet: fail closed (WP-248 FR1 F8, FR2 R1).
        if let Some((file, lo, hi)) = builder.replace_sites().find(|s| !placed.contains(s)) {
            return Err(format!(
                "requalify world: the plan holds a `replace` at {}+{lo}..{hi} that renames no \
                 root opening at a tier-0 name token; π of what it renames is not read",
                unit.sm().file_name(file)
            ));
        }
        Ok(World { ast, roots, refused, memo: HashMap::new() })
    }

    /// The openings the plan refuses (WP-253): the root openings
    /// (`m4.rq.round.refused_roots`) and the nested ones
    /// (`m4.rq.round.refused_nested`), each sorted, each once.
    pub(in crate::relocate) fn refused_openings(
        &self,
        unit: &Unit<'_>,
        file_cache: &mut FileCache<'_>,
    ) -> (Vec<RefusedRoot>, Vec<RefusedRoot>) {
        let mut roots = Vec::new();
        let mut nested = Vec::new();
        for &d in &self.refused {
            let Some(ext) = self.ast.decl_extents.get(d) else { continue };
            let Some((file, offset)) = opening_start(unit.sm(), ext.full) else { continue };
            let Some(path) = file_cache.path(file) else { continue };
            let r = RefusedRoot { path: path.to_vec(), offset };
            if self.roots.contains_key(&d) { roots.push(r) } else { nested.push(r) }
        }
        for v in [&mut roots, &mut nested] {
            v.sort_unstable();
            v.dedup();
        }
        (roots, nested)
    }

    /// Whether `d` lies under an opening the plan refuses (WP-253, §11.3
    /// `contested_refused`, coordinator's ruling 3): any opening on the lexical
    /// chain from the one that holds `d` up to its root, the root included. The
    /// chain runs through linkage and `export` blocks between openings, as
    /// [`World::root_of`] does (WP-253 F2).
    pub(in crate::relocate) fn in_refused(&self, d: DeclId) -> bool {
        if self.refused.is_empty() {
            return false;
        }
        let ast = self.ast;
        let mut cur = self.opening_of(d);
        for _ in 0..MAX_CTX {
            let Some(x) = cur else { return false };
            if self.refused.contains(&x) {
                return true;
            }
            if self.roots.contains_key(&x) || ast.decls.get(x).kind() == DeclKind::TranslationUnit {
                return false;
            }
            cur = ast.decls.lexical_ctx(x);
        }
        false
    }

    /// π of the root opening `d` (`None` if `d` is no root opening).
    fn root_side(&self, d: DeclId) -> Option<Side> {
        self.roots.get(&d).map(|&p| if p == Planned::Renamed { Side::M } else { Side::S })
    }

    /// π of declaration `d`: the side of the namespace-scope declaration that holds
    /// it lexically. A namespace opening's side is its own; any other declaration's
    /// is that of the opening its lexical context chain (through classes,
    /// functions, enumerations, linkage and `export` blocks) first reaches; then the
    /// root opening on that opening's chain decides. A chain that reaches the
    /// translation unit first, or no root opening, is `Out`.
    pub fn side(&mut self, d: DeclId) -> Side {
        if let Some(&s) = self.memo.get(&d) {
            return s;
        }
        let s = self.compute_side(d);
        self.memo.insert(d, s);
        s
    }

    fn compute_side(&self, d: DeclId) -> Side {
        self.root_of(d).and_then(|r| self.root_side(r)).unwrap_or(Side::Out)
    }

    /// The root opening whose plan places `d`: the one on the lexical chain of the
    /// opening that holds `d` (`d` itself for an opening), or `None` (`Out`).
    fn root_of(&self, d: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        // The root opening on the lexical chain of the opening that holds `d`.
        let mut cur = self.opening_of(d);
        for _ in 0..MAX_CTX {
            let x = cur?;
            if self.roots.contains_key(&x) {
                return Some(x);
            }
            if ast.decls.get(x).kind() == DeclKind::TranslationUnit {
                return None;
            }
            cur = ast.decls.lexical_ctx(x);
        }
        None
    }

    /// The opening that holds `d` lexically (`d` itself for an opening), past
    /// linkage and `export` blocks, classes, functions and enumerations; `None` when
    /// the chain reaches the translation unit first.
    fn opening_of(&self, d: DeclId) -> Option<DeclId> {
        let ast = self.ast;
        if ast.decls.get(d).kind() == DeclKind::Namespace {
            return Some(d);
        }
        let mut cur = d;
        for _ in 0..MAX_CTX {
            let lex = ast.decls.lexical_ctx(cur)?;
            match ast.decls.get(lex).kind() {
                DeclKind::Namespace => return Some(lex),
                DeclKind::TranslationUnit => return None,
                // A linkage or `export` block, a class (a member, a friend's
                // carrier), a function (a local), an enumeration: go on up.
                _ => cur = lex,
            }
        }
        None
    }

    /// The breaks of H (`spec/migrate.md` §11.2): for every root opening in an
    /// owned file that the plan renames or keeps, every member of its subtree
    /// (nested openings, linkage and `export` blocks included; the units of
    /// `collect_block_movers`) whose unit's σ differs from the member's π. σ is
    /// read from the basis (`is_stay`), recorded as consulted.
    ///
    /// # Errors
    ///
    /// A basis part that fails to load.
    pub(in crate::relocate) fn h_violations<L: BasisPartLoader>(
        &mut self,
        unit: &Unit<'_>,
        keys: &mut Keys<'_>,
        basis: &mut BasisLookup<'_, L>,
        file_cache: &mut FileCache<'_>,
    ) -> Result<Vec<HViolation>, String> {
        let ast = self.ast;
        let sm = unit.sm();
        let mut roots: Vec<DeclId> =
            self.roots.iter().filter(|&(_, &p)| p != Planned::Other).map(|(&d, _)| d).collect();
        roots.sort_unstable();
        let mut out = Vec::new();
        for root in roots {
            let Some(ext) = ast.decl_extents.get(root) else { continue };
            let Some((open_file, _)) = opening_start(sm, ext.full) else { continue };
            if !file_cache.is_owned(open_file) {
                continue;
            }
            let mut stack = vec![root];
            while let Some(container) = stack.pop() {
                for member in ast.decls.members(container) {
                    if is_synthetic_or_invalid(ast, member) {
                        continue;
                    }
                    match ast.decls.get(member).kind() {
                        DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export => {
                            stack.push(member);
                            continue;
                        }
                        DeclKind::UsingDirective
                        | DeclKind::UsingShadow
                        | DeclKind::StaticAssert
                        | DeclKind::AccessSpec
                        | DeclKind::Empty => continue,
                        _ => {}
                    }
                    let unit_ent = namespace_scope_unit(ast, keys, member);
                    let Some(k) = unit_key(ast, sm, keys, file_cache, unit_ent) else {
                        continue;
                    };
                    let sigma = if basis.is_stay(&k)? { Side::S } else { Side::M };
                    let pi = self.side(member);
                    if pi != sigma {
                        out.push(HViolation {
                            unit: slip_digest::display_name(ast, unit_ent),
                            decl: member,
                            entity: unit_ent,
                            pi,
                            sigma,
                        });
                    }
                }
            }
        }
        Ok(out)
    }
}
