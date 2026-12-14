//! Exact post-image route receipts for declared forwarders.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::written_refs::Route;
use slip_kiln::kiln::source::Span;
use slip_kiln::using_routes::{
    self, AdlUsingRoutes, UsingDeclarationBinding, UsingDeclarationRoutes,
};
use slip_model::Digest;
use slip_model::declared::{ForwarderEvidence, ForwarderRoute, ForwarderSite};
use slip_model::hash::content_digest;

use crate::keys::KeyRes;
use crate::units::Written;
use crate::walk::Walk;

pub(super) fn collect(
    w: &mut Walk<'_>,
    written: &[Written],
    using: &BTreeMap<DeclId, usize>,
    evidence: &mut [ForwarderEvidence],
) {
    if using.is_empty() {
        return;
    }
    let ast = w.ast;
    let sm = w.sm;
    let refs = &ast.written_refs;
    let owners = written
        .iter()
        .filter_map(|unit| {
            (unit.operands.is_none() && unit.cause().is_none() && unit.part.is_none())
                .then(|| unit.entity.map(|entity| (entity, unit.key)))
                .flatten()
        })
        .collect::<BTreeMap<_, _>>();
    let mut collector = Collector { w, using, evidence, owners };
    for (id, row) in refs.iter() {
        let definition = refs.found_at_definition(id);
        let candidates = definition.as_ref().into_iter().flat_map(|set| set.decls.iter());
        let found = row.found.into_iter().chain(candidates.map(|d| d.found));
        let origins = collector
            .origins(found, refs.routes(id).iter().filter(|route| refs.route_selected(id, route)));
        if !origins.is_empty() {
            collector.record(
                row.range,
                ForwarderSite { written: id.index() as u64, specialization: None },
                row.enclosing,
                origins,
                using_routes::written(ast, sm, id, None),
            );
        }
    }
    for (id, row) in refs.specs() {
        let origins = collector.origins(
            row.found.into_iter(),
            refs.spec_routes(row).iter().filter(|route| refs.spec_route_selected(row, route)),
        );
        if !origins.is_empty() {
            collector.record(
                refs.get(row.entry).range,
                ForwarderSite {
                    written: row.entry.index() as u64,
                    specialization: Some(id.index() as u64),
                },
                refs.get(row.entry).enclosing,
                origins,
                using_routes::specialized(ast, sm, id, None),
            );
        }
    }
}

struct Collector<'a, 'w> {
    w: &'a mut Walk<'w>,
    using: &'a BTreeMap<DeclId, usize>,
    evidence: &'a mut [ForwarderEvidence],
    owners: BTreeMap<DeclId, Digest>,
}

impl Collector<'_, '_> {
    fn origins<'r>(
        &self,
        found: impl Iterator<Item = DeclId>,
        routes: impl Iterator<Item = &'r Route>,
    ) -> BTreeSet<(usize, Option<DeclId>)> {
        let mut set = BTreeSet::new();
        for mut shadow in found.chain(routes.map(|route| route.found)) {
            for _ in 0..64 {
                let Some(using) = self.w.ast.shadow_using(shadow) else { break };
                if let Some(&index) = self.using.get(&using) {
                    let target = self.w.ast.using_target(shadow).map(|d| self.w.entity(d));
                    set.insert((index, target));
                }
                let Some(named) = self.w.ast.shadow_named(shadow) else { break };
                shadow = named;
            }
        }
        set
    }

    fn record(
        &mut self,
        span: Span,
        site: ForwarderSite,
        enclosing: Option<DeclId>,
        origins: BTreeSet<(usize, Option<DeclId>)>,
        answer: UsingDeclarationRoutes,
    ) {
        let mut bindings = Vec::new();
        let known = match answer {
            UsingDeclarationRoutes::Selected { binding, adl } => {
                bindings.push(binding);
                add_adl(adl, &mut bindings)
            }
            UsingDeclarationRoutes::Several { bindings: ordinary, adl } => {
                bindings.extend(ordinary);
                add_adl(adl, &mut bindings)
            }
            UsingDeclarationRoutes::Definition { candidates, .. } => {
                let count = candidates.len();
                bindings.extend(candidates.into_iter().filter_map(Result::ok));
                bindings.len() == count
            }
            UsingDeclarationRoutes::Unknown(_) => false,
        };
        let Some((file, lo, hi)) = self.w.sm.editable_file_range(span) else {
            self.record_sites(site, origins, &BTreeSet::new());
            return;
        };
        let mut certified = BTreeSet::new();
        let path = (self.w.subject_path)(file);
        let holder = enclosing.and_then(|d| self.owners.get(&self.w.entity(d)).copied());
        for binding in bindings {
            // Kiln's route identifies the actual entity in this parse. The
            // digest walk applies the relocation with the same existing
            // and owned views that it used when writing the selection.
            let KeyRes::Key { id: entity, cause: None, .. } = self.w.key(binding.entity) else {
                continue;
            };
            let target = self.w.entity(binding.entity);
            let indices = binding.chain.iter().filter_map(|step| self.using.get(&step.decl));
            for &index in indices {
                if let Ok(units) = &mut self.evidence[index].check {
                    units.routes.push(ForwarderRoute {
                        file: content_digest(&path),
                        lo: u64::from(lo),
                        hi: u64::from(hi),
                        specialization: site.specialization,
                        holder,
                        entity,
                        chain: binding.chain.iter().map(|step| content_digest(&step.key)).collect(),
                    });
                    certified.insert((index, Some(target)));
                }
            }
        }
        if !known {
            certified.clear();
        }
        self.record_sites(site, origins, &certified);
    }

    fn record_sites(
        &mut self,
        site: ForwarderSite,
        origins: BTreeSet<(usize, Option<DeclId>)>,
        certified: &BTreeSet<(usize, Option<DeclId>)>,
    ) {
        let mut listed = BTreeMap::new();
        for origin @ (index, _) in origins {
            *listed.entry(index).or_insert(true) &= certified.contains(&origin);
        }
        for (index, listed) in listed {
            if let Ok(units) = &mut self.evidence[index].check {
                if listed {
                    units.listed.push(site);
                } else {
                    units.unlisted.push(site);
                }
            }
        }
    }
}

fn add_adl(adl: AdlUsingRoutes, bindings: &mut Vec<UsingDeclarationBinding>) -> bool {
    match adl {
        AdlUsingRoutes::Known(found) => bindings.extend(found),
        AdlUsingRoutes::NotUsed => {}
        AdlUsingRoutes::Unknown(_) => return false,
    }
    true
}
