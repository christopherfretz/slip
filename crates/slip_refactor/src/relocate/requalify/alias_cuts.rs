//! Import cuts belong to a reading of a name. Keep the actual inclusion and
//! expansion locations until after the ordering and lookup queries.

use std::cell::OnceCell;
use std::collections::HashMap;

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::exact_map::is_before_in_tu;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::lookup::{LookupKind, NsLookupResult};
use slip_kiln::kiln::ast::ns_lookup::NamespaceLookupAt;
use slip_kiln::kiln::ast::written_refs::{RouteKind, WrittenRefId};
use slip_kiln::kiln::pp::{DefSource, IncContext, IncKind, IncOutcome};
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::openings::Placement;
use slip_model::edits::tiers;
use slip_model::migrate::MigrateRule;
use slip_model::transform::Ownership;

use super::{MAX_NS_DEPTH, World, retained};
use crate::relocate::blocks::LocalCut;

/// Per map and reader. The projection depends on the block plan, which stays
/// fixed while the requalifier walks its rows and reconsiders directive pairs.
pub(super) struct AliasReader<'u, 'p> {
    pub unit: &'u Unit<'u>,
    pub path: &'p dyn Fn(FileId) -> Vec<u8>,
    rule: &'p MigrateRule,
    ownership: &'p Ownership,
    view: OnceCell<Option<NamespaceLookupAt<'u, 'static>>>,
    closes: HashMap<DeclId, Vec<(Loc, LocalCut)>>,
    placements: HashMap<Loc, Option<Placement>>,
    local: HashMap<(Loc, DeclId), bool>,
}

impl<'u, 'p> AliasReader<'u, 'p> {
    pub fn new(
        unit: &'u Unit<'u>,
        rule: &'p MigrateRule,
        ownership: &'p Ownership,
        path: &'p dyn Fn(FileId) -> Vec<u8>,
    ) -> Self {
        Self {
            unit,
            path,
            rule,
            ownership,
            view: OnceCell::new(),
            closes: HashMap::new(),
            placements: HashMap::new(),
            local: HashMap::new(),
        }
    }

    /// Use only actual redeclarations of the requested unit in this reader.
    /// The fold still has to establish that the opening is moving and live.
    pub fn visible_closes(&mut self, world: &World<'_>, owner: DeclId, at: Loc) -> Vec<LocalCut> {
        let unit = self.unit;
        let ast = unit.ast();
        let sm = unit.sm();
        let Some(pp) = unit.pp_record().filter(|pp| pp.is_complete()) else { return Vec::new() };
        let at = sm.expansion_loc(at);
        if !matches!(pp.inclusion_of(sm, at), IncContext::Main | IncContext::Inclusion(_)) {
            return Vec::new();
        }
        let closes = self.closes.entry(ast.first(owner)).or_insert_with(|| {
            ast.redecls_of(owner)
                .filter_map(|d| {
                    let brace = ast.namespace_def(world.root_of(d)?)?.rbrace?;
                    let cut = token(unit, self.ownership, brace)?;
                    Some((brace, cut))
                })
                .collect()
        });
        let mut visible: Vec<_> = closes
            .iter()
            .filter(|(brace, _)| is_before_in_tu(sm, *brace, at))
            .map(|(_, cut)| cut.clone())
            .collect();
        visible.sort_unstable();
        visible.dedup();
        visible
    }

    /// For a qualified name, ask whether an import could be placed
    /// before the direct include or the TU member containing an argument use.
    /// Its target must be visible *there* in the projected namespace.
    pub fn local_cut(
        &mut self,
        world: &World<'_>,
        chain: &[WrittenRefId],
        d: DeclId,
        file: FileId,
        tier: u64,
    ) -> Option<LocalCut> {
        let unit = self.unit;
        let ast = unit.ast();
        let sm = unit.sm();
        let main = unit.private_main_file()?;
        let pp = unit.pp_record().filter(|pp| pp.is_complete())?;
        let ([id, qualifier], [_], [new]) =
            (chain, self.rule.from.as_slice(), self.rule.to.as_slice())
        else {
            return None;
        };
        let wr = &ast.written_refs;
        let root = ast.primary_context(world.root_of(d)?);
        let qualifier = wr.get(*qualifier);
        let old = qualifier.found.or(qualifier.entity)?;
        if ast.decls.get(old).kind() != DeclKind::Namespace
            || ast.primary_context(old) != root
            || !wr.routes_complete(*id)
            || !wr.routes(*id).iter().any(|r| {
                wr.route_selected(*id, r)
                    && r.found == d
                    && matches!(r.kind, RouteKind::Qualified { ns, .. } if ns == root)
            })
        {
            return None;
        }
        let name = wr.get(*id);
        let use_loc = sm.expansion_loc(name.range.lo);
        let leader = qualifier.range.lo;
        let (at, enclosing) = match pp.inclusion_of(sm, use_loc) {
            IncContext::Inclusion(ix) if name.range.lo.is_file() && leader.is_file() => {
                let inc = pp.inc(ix);
                if inc.file != Some(file)
                    || inc.kind != IncKind::Include
                    || inc.source != DefSource::File
                    || !matches!(inc.outcome, IncOutcome::Entered { .. })
                    || pp.inclusion_of(sm, leader) != IncContext::Inclusion(ix)
                {
                    return None;
                }
                (inc.hash, None)
            }
            IncContext::Main if file == main && tier == tiers::T1 && name.range.lo.is_macro() => {
                let decl = outer_member(unit, name.enclosing?)?;
                let start = sm.expansion_loc(ast.decl_extents.get(decl)?.full.lo);
                (start, Some(decl))
            }
            _ => return None,
        };
        if pp.inclusion_of(sm, at) != IncContext::Main || !is_before_in_tu(sm, at, use_loc) {
            return None;
        }
        let (f, lo) = sm.offset_of(at)?;
        if f != main {
            return None;
        }
        let placement = self
            .placements
            .entry(at)
            .or_insert_with(|| unit.placement_admissible(main, lo).ok())
            .as_ref()?;
        if placement.opening != ast.tu || enclosing.is_some_and(|d| placement.next != Some(d)) {
            return None;
        }
        let new = ast.symbols().intern(std::str::from_utf8(new).ok()?);
        let view = self.view.get_or_init(|| retained::namespace_projection(unit, world, new));
        let view = view.as_ref()?;
        let visible = self.local.entry((at, d)).or_insert_with(|| {
            let Ok(Some(owner)) = view.projected_owner(d) else { return false };
            let Ok(Some(answer)) =
                view.lookup(at, ast.tu, &[new], true, ast.decls.get(d).name(), LookupKind::All)
            else {
                return false;
            };
            let NsLookupResult::Found(entries) = answer.found else { return false };
            let [entry] = entries.as_slice() else { return false };
            answer.namespace == Some(owner)
                && answer.new_namespaces.is_empty()
                && answer.forwarded.is_empty()
                && entry.decl == entry.found
                && ast.first(entry.decl) == ast.first(d)
        });
        if !*visible {
            return None;
        }
        token(unit, self.ownership, at)
    }
}

fn outer_member(unit: &Unit<'_>, mut d: DeclId) -> Option<DeclId> {
    let ast = unit.ast();
    for _ in 0..MAX_NS_DEPTH {
        let parent = ast.decls.lexical_ctx(d)?;
        if parent == ast.tu {
            return Some(d);
        }
        d = parent;
    }
    None
}

fn token(unit: &Unit<'_>, ownership: &Ownership, at: Loc) -> Option<LocalCut> {
    if !at.is_file() {
        return None;
    }
    let (file, lo) = unit.sm().offset_of(at)?;
    let (last, hi) = unit.sm().offset_of(unit.token_end(at)?)?;
    let path = unit.real_path(file)?;
    (file == last && lo < hi && ownership.is_owned(path)).then(|| LocalCut {
        path: path.to_vec(),
        lo: u64::from(lo),
        hi: u64::from(hi),
    })
}
