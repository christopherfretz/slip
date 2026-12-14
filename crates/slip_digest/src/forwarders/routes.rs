//! Exact post-image route receipts for declared forwarders.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::kiln::ast::DeclId;
use slip_kiln::kiln::ast::written_refs::Route;
use slip_kiln::kiln::source::Span;
use slip_kiln::using_routes::{
    self, AdlUsingRoutes, NamespaceRename, UsingDeclarationBinding, UsingDeclarationRoutes,
};
use slip_model::Digest;
use slip_model::declared::{ForwarderEvidence, ForwarderRoute};
use slip_model::hash::content_digest;
use slip_model::keys::{KeyKind, Name, Parent};

use crate::units::Written;
use crate::walk::Walk;

pub(super) fn collect(
    w: &Walk<'_>,
    written: &[Written],
    using: &BTreeMap<DeclId, usize>,
    evidence: &mut [ForwarderEvidence],
) {
    if using.is_empty() {
        return;
    }
    let Some((from, to)) = roots(w) else {
        for &index in using.values() {
            evidence[index].check = Err("using-declaration route has no unique inverse rule");
        }
        return;
    };
    let (from, to) = ([from], [to]);
    let rule = Some(NamespaceRename { from: &from, to: &to });
    let ast = w.ast;
    let refs = &ast.written_refs;
    let owners = written
        .iter()
        .filter_map(|unit| {
            (unit.operands.is_none() && unit.cause().is_none() && unit.part.is_none())
                .then(|| unit.entity.map(|entity| (entity, unit.key)))
                .flatten()
        })
        .collect::<BTreeMap<_, _>>();
    let owner = |id: Option<DeclId>| id.and_then(|d| owners.get(&w.entity(d)).copied());
    let mut collector = Collector { w, using, evidence };
    for (id, row) in refs.iter() {
        let definition = refs.found_at_definition(id);
        let candidates = definition.as_ref().into_iter().flat_map(|set| set.decls.iter());
        let found = row.found.into_iter().chain(candidates.map(|d| d.found));
        let origins = collector
            .origins(found, refs.routes(id).iter().filter(|route| refs.route_selected(id, route)));
        if !origins.is_empty() {
            collector.record(
                row.range,
                None,
                owner(row.enclosing),
                origins,
                using_routes::written(ast, w.sm, id, rule),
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
                Some(id.index() as u64),
                owner(refs.get(row.entry).enclosing),
                origins,
                using_routes::specialized(ast, w.sm, id, rule),
            );
        }
    }
}

fn roots<'a>(w: &Walk<'a>) -> Option<(&'a str, &'a str)> {
    let mut rules = w.rules.rules().iter().filter(|r| r.kind == KeyKind::Namespace);
    let rule = rules.next()?;
    if rules.next().is_some() || rule.parent != Parent::Root || rule.to_parent != Parent::Root {
        return None;
    }
    let (Name::Identifier(from), Name::Identifier(to)) = (&rule.name, &rule.to_name) else {
        return None;
    };
    Some((std::str::from_utf8(from).ok()?, std::str::from_utf8(to).ok()?))
}

struct Collector<'a, 'w> {
    w: &'a Walk<'w>,
    using: &'a BTreeMap<DeclId, usize>,
    evidence: &'a mut [ForwarderEvidence],
}

impl Collector<'_, '_> {
    fn origins<'r>(
        &self,
        found: impl Iterator<Item = DeclId>,
        routes: impl Iterator<Item = &'r Route>,
    ) -> BTreeSet<usize> {
        let mut set = BTreeSet::new();
        for mut shadow in found.chain(routes.map(|route| route.found)) {
            for _ in 0..64 {
                let Some(using) = self.w.ast.shadow_using(shadow) else { break };
                if let Some(&index) = self.using.get(&using) {
                    set.insert(index);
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
        specialization: Option<u64>,
        holder: Option<Digest>,
        origins: BTreeSet<usize>,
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
            UsingDeclarationRoutes::Definition { candidates, .. } => candidates
                .into_iter()
                .all(|candidate| candidate.map(|binding| bindings.push(binding)).is_ok()),
            UsingDeclarationRoutes::Unknown(_) => false,
        };
        let mapped = self.w.sm.editable_file_range(span);
        let (true, Some((file, lo, hi))) = (known, mapped) else {
            for index in origins {
                self.evidence[index].check = Err("using-declaration route is unavailable");
            }
            return;
        };
        let mut certified = BTreeSet::new();
        let path = (self.w.subject_path)(file);
        for binding in bindings {
            let indices = binding.chain.iter().filter_map(|step| self.using.get(&step.decl));
            for &index in indices {
                if let Ok(units) = &mut self.evidence[index].check {
                    units.routes.push(ForwarderRoute {
                        file: content_digest(&path),
                        lo: u64::from(lo),
                        hi: u64::from(hi),
                        specialization,
                        holder,
                        entity: content_digest(&binding.entity_key),
                        chain: binding.chain.iter().map(|step| content_digest(&step.key)).collect(),
                    });
                    certified.insert(index);
                }
            }
        }
        for &index in origins.difference(&certified) {
            self.evidence[index].check = Err("using-declaration route omitted a recorded shadow");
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
