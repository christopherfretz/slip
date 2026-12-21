//! WP-515. Kiln's per-directive answer in the comparison's key space.
//! The moved-only WP-255 answer decides whether to ask. For the comparison
//! ask about every declaration, including overloads that did not move.
use crate::{Input, Options, Output, Relax, keys::KeyRes, units::Written, walk::Walk};
use slip_kiln::kiln::{
    ast::{
        DeclId,
        decl::DeclKind,
        written_refs::{
            QualStep, REF_INEXACT, REF_UNRESOLVED, RefRole, RouteState, WrittenRef, WrittenRefId,
            WrittenRefs,
        },
    },
    directive_witnesses::{
        DirectiveLookup, DirectiveWitness, MovedDeclarations, UsingDeclarationRoutes,
        UsingDirectiveWitnessIndex, UsingDirectiveWitnesses, using_declaration_routes,
    },
    source::Span,
};
use slip_model::{Digest, keys::KeyKind};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A physical written range in this image, in subject coordinates.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    pub file: Vec<u8>,
    pub lo: u64,
    pub hi: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub directive: Source,
    pub uses: Result<Vec<Use>, Option<Source>>,
}

/// One written lookup. `outcome` includes the containing unit and its
/// separately digested parts. No selected entity means definition lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub site: Source,
    pub role: u8,
    pub selected: Option<Digest>,
    pub supplied: BTreeSet<Digest>,
    pub found: BTreeSet<Digest>,
    pub outcome: Vec<(Digest, Digest)>,
    pub routes: BTreeSet<(Digest, Source)>,
}

/// Verify step 1. Only the verifier needs the detailed WP-515 occurrence
/// records. Counting rule use alone must leave ordinary directives unchanged.
pub fn post_image(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Option<Relax<'_>>,
) -> Output {
    crate::walk::run_post(input, options, kept, relax, |_, _, out| out)
}

/// Step 4, on the same parse and with the same strict and relaxed walk.
/// Only keys requested by a witnessed post-image directive are queried.
pub fn pre_image(
    input: &Input<'_>,
    options: &Options<'_>,
    relax: Option<Relax<'_>>,
    wanted: &BTreeSet<Digest>,
) -> Output {
    crate::walk::run_relaxed(input, options, &[], relax, |w, written, mut out| {
        collect(w, written, &mut out, wanted);
        out
    })
}

pub(crate) fn collect(
    w: &mut Walk<'_>,
    written: &[Written],
    out: &mut Output,
    wanted: &BTreeSet<Digest>,
) {
    if wanted.is_empty() {
        return;
    }
    let Ok(decl_count) = u32::try_from(w.ast.decls.len()) else { return };
    let all: Vec<_> = (1..=decl_count).map(DeclId::new).collect();
    let mut index = UsingDirectiveWitnessIndex::new(w.ast, w.sm, MovedDeclarations::Decls(&all));
    let mut offsets = BTreeMap::<Digest, usize>::new();
    let mut reader = Reader::new(w, written);
    for u in written.iter().filter(|u| u.kind == KeyKind::UsingDirective && wanted.contains(&u.key))
    {
        let Some(Some(list)) = out.directives.get_mut(&u.key) else { continue };
        let at = offsets.entry(u.key).or_default();
        let Some(slot) = list.get_mut(*at) else { continue };
        *at += 1;
        let Some(d) = u.entity else { continue };
        let Some(directive) = reader.declaration(d) else { continue };
        let uses = match index.query(d) {
            UsingDirectiveWitnesses::Exact(ws) => reader.uses(d, ws),
            UsingDirectiveWitnesses::Unknown(gaps) => {
                Err(gaps.iter().find_map(|g| lookup_site(reader.w, g.lookup?)))
            }
        };
        slot.evidence = Some(Evidence { directive, uses });
    }
}

struct Reader<'a, 'b> {
    w: &'a mut Walk<'b>,
    units: HashMap<DeclId, Vec<&'a Written>>,
    introductions: HashMap<DeclId, Vec<WrittenRefId>>,
}

fn source(w: &Walk<'_>, span: Span) -> Option<Source> {
    let (file, lo) = w.sm.offset_of(span.lo)?;
    let (other, hi) = w.sm.offset_of(span.hi)?;
    let file_path = (w.subject_path)(file);
    (file == other && lo < hi && !file_path.is_empty()).then_some(Source {
        file: file_path,
        lo: lo.into(),
        hi: hi.into(),
    })
}

/// Include the pattern or implicit selection's location in a refusal
/// even where the lookup has no comparable written use.
pub(crate) fn lookup_site(w: &Walk<'_>, lookup: DirectiveLookup) -> Option<Source> {
    let refs = &w.ast.written_refs;
    let id = match lookup {
        DirectiveLookup::Written(id) | DirectiveLookup::Definition { entry: id, .. } => id,
        DirectiveLookup::Spec(id) => refs.spec(id).entry,
        DirectiveLookup::Subst { key, row } => refs.subst_rows(key).get(row as usize)?.entry,
        DirectiveLookup::TokenLess(id) => {
            let (file, at) = w.sm.offset_of(refs.token_less(id).loc)?;
            let file = (w.subject_path)(file);
            return (!file.is_empty()).then_some(Source { file, lo: at.into(), hi: at.into() });
        }
    };
    source(w, refs.get(id).range)
}

impl<'a, 'b> Reader<'a, 'b> {
    fn new(w: &'a mut Walk<'b>, written: &'a [Written]) -> Self {
        let mut units: HashMap<DeclId, Vec<&Written>> = HashMap::new();
        for u in written {
            if let Some(d) = u.entity {
                units.entry(d).or_default().push(u);
            }
        }
        let mut introductions: HashMap<DeclId, Vec<WrittenRefId>> = HashMap::new();
        for (id, r) in w.ast.written_refs.iter() {
            if let Some(d) = r.enclosing
                && matches!(w.ast.decls.get(d).kind(), DeclKind::Using | DeclKind::UsingDirective)
            {
                introductions.entry(d).or_default().push(id);
            }
        }
        Self { w, units, introductions }
    }

    fn declaration(&self, d: DeclId) -> Option<Source> {
        let ast = self.w.ast;
        let refs = &ast.written_refs;
        let mut terminal = false;
        for &id in self.introductions.get(&d)? {
            if !self.exact_introduction(refs, id) {
                return None;
            }
            terminal |= matches!(refs.get(id).role, RefRole::UsingDecl | RefRole::UsingDirective);
        }
        if !terminal {
            return None;
        }
        source(self.w, ast.decl_extents.get(d)?.full)
    }

    fn exact_introduction(&self, refs: &WrittenRefs, id: WrittenRefId) -> bool {
        let ast = self.w.ast;
        // Kiln §18.16 includes every ordinary using-directive in the
        // qualifier steps, even on paths made up solely of directives.
        refs.get(id).flags & (REF_INEXACT | REF_UNRESOLVED) == 0
            && refs.route_state(id) == RouteState::Complete
            && refs.routes(id).iter().all(|route| {
                refs.qual_steps(route).is_empty()
                    && ast.decls.get(ast.strip_shadow(route.found)).kind()
                        != DeclKind::NamespaceAlias
            })
    }

    fn key(&mut self, d: DeclId) -> Option<Digest> {
        let entity = self.w.entity(self.w.ast.strip_shadow(d));
        let KeyRes::Key { id, cause: None, .. } = self.w.key(entity) else { return None };
        Some(id)
    }

    /// A directive path omits inline namespaces and anonymous records.
    /// Check the full namespace steps on the selected or definition route.
    fn direct_route(refs: &WrittenRefs, d: DeclId, x: &DirectiveWitness) -> Option<WrittenRefId> {
        let (id, set) = match x.lookup {
            DirectiveLookup::Written(id) if x.selected => (id, refs.route_set_id(id)?),
            DirectiveLookup::Written(id) => return Some(id),
            DirectiveLookup::Definition { entry, candidate } => (
                entry,
                refs.pattern_ord_route_set_id(entry, candidate)
                    .or_else(|| refs.route_set_id(entry))?,
            ),
            _ => return None,
        };
        if refs.route_state_of(Some(set)) != RouteState::Complete {
            return None;
        }
        let mut seen = false;
        for route in refs.routes_of(set).iter().filter(|r| r.found == x.found) {
            let steps = refs.qual_steps(route);
            if steps.contains(&QualStep::Udir(d)) {
                if steps != [QualStep::Udir(d)] {
                    return None;
                }
                seen = true;
            }
        }
        seen.then_some(id)
    }

    fn uses(&mut self, d: DeclId, ws: Vec<DirectiveWitness>) -> Result<Vec<Use>, Option<Source>> {
        let mut groups = BTreeMap::<WrittenRefId, Vec<DirectiveWitness>>::new();
        for x in ws {
            if x.path != [d] {
                return Err(lookup_site(self.w, x.lookup));
            }
            let id = Self::direct_route(&self.w.ast.written_refs, d, &x)
                .ok_or_else(|| lookup_site(self.w, x.lookup))?;
            groups.entry(id).or_default().push(x);
        }
        let mut result = Vec::new();
        for (id, group) in groups {
            let site = lookup_site(self.w, group[0].lookup).ok_or(None)?;
            let row = self.w.ast.written_refs.get(id);
            let routes = using_declaration_routes(self.w.ast, self.w.sm, id, None);
            result.push(self.read(site.clone(), row, &group, routes).ok_or(Some(site))?);
        }
        Ok(result)
    }

    fn read(
        &mut self,
        site: Source,
        row: &WrittenRef,
        group: &[DirectiveWitness],
        evidence: UsingDeclarationRoutes,
    ) -> Option<Use> {
        let ast = self.w.ast;
        let definition = matches!(group[0].lookup, DirectiveLookup::Definition { .. });
        let mut found = BTreeSet::new();
        let mut supplied = BTreeSet::new();
        for x in group {
            let key = self.key(x.found)?;
            found.insert(key);
            if x.selected {
                supplied.insert(key);
            }
        }
        let selected = if definition { None } else { Some(self.key(row.entity?)?) };
        let mut routes = BTreeSet::new();
        let bindings = match evidence {
            UsingDeclarationRoutes::Selected { binding, .. } if !definition => vec![binding],
            UsingDeclarationRoutes::Several { bindings, .. } if !definition => bindings,
            UsingDeclarationRoutes::Definition { candidates, .. } if definition => {
                candidates.into_iter().collect::<Result<Vec<_>, _>>().ok()?
            }
            _ => return None,
        };
        for x in group.iter().filter(|x| definition || x.selected) {
            if !bindings.iter().any(|b| b.found == x.found) {
                return None;
            }
        }
        for binding in bindings {
            for step in binding.chain {
                if ast.decls.get(step.decl).kind() != DeclKind::Using {
                    return None;
                }
                let units = self.units.get(&self.w.entity(step.decl))?;
                let u = units.iter().find(|u| {
                    u.kind == KeyKind::UsingDeclaration && u.cause().is_none() && !u.collided
                })?;
                routes.insert((u.key, self.declaration(step.decl)?));
            }
        }
        // A local declaration can belong to a function's stream. Follow
        // Kiln's containment only as far as the first recorded owner.
        let mut owner = row.enclosing?;
        let mut outcome = Vec::new();
        for _ in 0..ast.decls.len() {
            if matches!(
                ast.decls.get(owner).kind(),
                DeclKind::TranslationUnit | DeclKind::Namespace
            ) {
                return None;
            }
            if let Some(units) = self.units.get(&self.w.entity(owner)) {
                for u in units {
                    if u.cause().is_some() || u.collided {
                        return None;
                    }
                    outcome.push((u.key, u.digest));
                }
                break;
            }
            owner = ast.semantic_parent(owner)?;
        }
        if outcome.is_empty() {
            return None;
        }
        outcome.sort_unstable();
        Some(Use { site, role: row.role as u8, selected, supplied, found, outcome, routes })
    }
}

#[cfg(test)]
mod tests;
