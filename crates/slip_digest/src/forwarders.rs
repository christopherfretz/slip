//! Verify-only projection of declared namespace function forwarders.
//! A shadow's target comes from Kiln's typed shadow record.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::types::Nns;
use slip_kiln::kiln::ast::{Ast, DeclId, NnsId};
use slip_model::Digest;
use slip_model::agreement::RuleUse;
use slip_model::declared::{Forwarder, ForwarderEvidence, ForwarderUnits};
use slip_model::digests::{Digests, GroupClass};
use slip_model::keys::{Key, KeyKind, Name, Parent};

use crate::keys::KeyRes;
use crate::owned::ProbeKey;
use crate::units::Written;
use crate::walk::Walk;
use crate::{Input, Options, Output, Relax};

mod routes;

/// Readings of actual using-declarations and a proposed post-image view.
/// Verify must validate every evidence row against the strict pre-image
/// before comparing the proposed view. The original Output stays strict.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Projection {
    pub evidence: Vec<ForwarderEvidence>,
    pub proposed: Option<Projected>,
}

/// The comparison and ownership views of the same typed declarations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Projected {
    pub digests: Digests,
    census: crate::rule_use::Finished,
}

impl Projected {
    /// Publish the census of relocated entities after Verify accepts the view.
    pub fn apply_rule_use(&self, rule_use: &mut RuleUse) {
        rule_use.uses.clone_from(&self.census.uses);
        rule_use.kept.clone_from(&self.census.kept);
        rule_use.named.clone_from(&self.census.named);
        rule_use.named_more = self.census.named_more;
    }
}

pub fn digest(
    input: &Input<'_>,
    options: &Options<'_>,
    kept: &[Digest],
    relax: Option<Relax<'_>>,
    declared: &[Forwarder],
) -> (Output, Option<Box<Projection>>) {
    crate::walk::run_relaxed(input, options, kept, relax, |walk, written, strict, counting| {
        let (evidence, omitted) = collect(walk, written, declared);
        let projection = (!evidence.is_empty()).then(|| {
            let proposed = evidence.iter().all(|row| row.check.is_ok()).then(|| {
                let kept = written.iter().filter(|row| {
                    !matches!(row.kind, KeyKind::UsingDeclaration | KeyKind::UsingShadow)
                        || row.entity.is_none_or(|d| !omitted.contains(&d))
                });
                let digests = crate::groups::build_selected(kept, &crate::Detail::All).0;
                let census = crate::rule_use::finish(
                    counting,
                    &|entity| crate::names::display_name(walk.ast, entity),
                    |entity| omitted.contains(&entity),
                );
                Projected { digests, census }
            });
            Box::new(Projection { evidence, proposed })
        });
        (strict, projection)
    })
}

fn collect(
    w: &mut Walk<'_>,
    written: &[Written],
    declared: &[Forwarder],
) -> (Vec<ForwarderEvidence>, BTreeSet<DeclId>) {
    let mut omitted = BTreeSet::new();
    let mut evidence = Vec::new();
    if declared.is_empty() {
        return (evidence, omitted);
    }
    let using_units = written
        .iter()
        .filter(|row| matches!(row.kind, KeyKind::UsingDeclaration | KeyKind::UsingShadow))
        .filter_map(|row| row.entity.map(|d| (d, row)))
        .collect::<BTreeMap<_, _>>();
    let ast = w.ast;
    let mut matched = BTreeMap::new();
    for u in ast.decls.ids().filter(|&d| ast.decls.get(d).kind() == DeclKind::Using) {
        let Some((forwarder, scope, qualifier, nns)) = identity(w, u) else {
            continue;
        };
        if declared.binary_search(&forwarder).is_err() {
            continue;
        }
        let row = using_units.get(&w.entity(u)).copied();
        let check = certify(w, u, (&scope, &qualifier, nns), &using_units).inspect(|_| {
            matched.insert(u, evidence.len());
            omitted.insert(w.entity(u));
            omitted.extend(ast.using_shadows(u).map(|shadow| w.entity(shadow)));
        });
        evidence.push(ForwarderEvidence {
            forwarder,
            file: w.unit_file(u).to_vec(),
            offset: w.sm.offset_of(ast.decls.get(u).loc()).map(|(_, offset)| u64::from(offset)),
            unit: row.map(|unit| unit.key),
            check,
        });
    }
    routes::collect(w, written, &matched, &mut evidence);
    (evidence, omitted)
}

type Identity = (Forwarder, Vec<Name>, Vec<Name>, NnsId);

fn identity(w: &mut Walk<'_>, u: DeclId) -> Option<Identity> {
    let ast = w.ast;
    let scope = namespace_path(ast, ast.decls.lexical_ctx(u)?)?;
    let nns = ast.using_qualifier(u)?;
    let qualifier = match ast.types.nns_view(nns) {
        Nns::Namespace { ns, .. } | Nns::NamespaceAlias { ns, .. } => namespace_path(ast, ns)?,
        _ => return None,
    };
    let (name, None) = crate::expr_dep::decl_name(w, ast.decls.get(u).name().to_raw())? else {
        return None;
    };
    let id =
        Forwarder { scope: namespace_key(&scope)?, qualifier: namespace_key(&qualifier)?, name };
    Some((id, scope, qualifier, nns))
}

fn namespace_path(ast: &Ast, mut ns: DeclId) -> Option<Vec<Name>> {
    let mut path = Vec::new();
    for _ in 0..64 {
        if ns == ast.tu {
            path.reverse();
            return (!path.is_empty()).then_some(path);
        }
        let node = ast.decls.get(ns);
        if node.kind() != DeclKind::Namespace {
            return None;
        }
        let slip_kiln::kiln::ast::names::DeclNameView::Identifier(name) =
            ast.names.view(node.name())
        else {
            return None;
        };
        path.push(Name::Identifier(ast.symbols().as_str(name).as_bytes().to_vec()));
        ns = ast.semantic_parent(ns)?;
    }
    None
}

fn namespace_key(path: &[Name]) -> Option<Digest> {
    match namespace_parent_key(path) {
        Parent::Unit(key) => Some(key),
        _ => None,
    }
}

fn namespace_parent_key(path: &[Name]) -> Parent {
    let mut parent = Parent::Root;
    for name in path {
        parent = Parent::Unit(
            Key { parent, kind: KeyKind::Namespace, name: name.clone(), disc: None }.id(),
        );
    }
    parent
}

fn rooted_qualifier(ast: &Ast, mut nns: NnsId, path: &[Name]) -> bool {
    for len in (1..=path.len()).rev() {
        let Nns::Namespace { prefix: Some(prefix), ns } = ast.types.nns_view(nns) else {
            return false;
        };
        if namespace_path(ast, ns).as_deref() != Some(&path[..len]) {
            return false;
        }
        nns = prefix;
    }
    matches!(ast.types.nns_view(nns), Nns::Global)
}

/// The answer says whether the qualifier is physically in the migration
/// destination. Verify rules point from that root back to the source.
fn counterpart(w: &Walk<'_>, scope: &[Name], qualifier: &[Name]) -> Option<bool> {
    let suffix = |path: &[Name], parent, name: &Name| {
        path.iter()
            .enumerate()
            .find(|(i, part)| *part == name && namespace_parent_key(&path[..*i]) == parent)
            .map(|(i, _)| i + 1)
    };
    let matches_prefix = |rule: &slip_model::keys::Rule, from: &[Name], to: &[Name]| {
        let Some(i) = suffix(from, rule.parent, &rule.name) else { return false };
        let Some(j) = suffix(to, rule.to_parent, &rule.to_name) else { return false };
        from[i..] == to[j..]
    };
    let mut matches = w.rules.rules().iter().filter_map(|rule| {
        if rule.kind != KeyKind::Namespace || rule.disc.is_some() {
            return None;
        }
        if matches_prefix(rule, qualifier, scope) {
            Some(true)
        } else if matches_prefix(rule, scope, qualifier) {
            Some(false)
        } else {
            None
        }
    });
    let direction = matches.next()?;
    matches.next().is_none().then_some(direction)
}

fn certify(
    w: &mut Walk<'_>,
    u: DeclId,
    (scope, qualifier, nns): (&[Name], &[Name], NnsId),
    written: &BTreeMap<DeclId, &Written>,
) -> Result<ForwarderUnits, &'static str> {
    let ast = w.ast;
    let destination = counterpart(w, scope, qualifier).ok_or("namespaces are not counterparts")?;
    if !rooted_qualifier(ast, nns, qualifier)
        || ast.semantic_parent(u).and_then(|p| namespace_path(ast, p)).as_deref() != Some(scope)
    {
        return Err("using-declaration lacks a direct rooted namespace qualifier and scope");
    }
    let location = ast.decls.get(u).loc();
    if w.sm.expansion_loc(location) != location || !w.owned(u) || w.sm.offset_of(location).is_none()
    {
        return Err("using-declaration is not written directly in owned code");
    }
    let key_of = |d, kind| match written.get(&d) {
        Some(row)
            if row.class == GroupClass::Declared && row.kind == kind && row.causes().is_empty() =>
        {
            Ok(row.key)
        }
        _ => Err("using-declaration or shadow has no determinate declaration unit"),
    };
    let mut units = ForwarderUnits {
        added: vec![key_of(w.entity(u), KeyKind::UsingDeclaration)?],
        unmapped: vec![unmapped_key(w, u)?],
        targets: Vec::new(),
        destination: Vec::new(),
        routes: Vec::new(),
    };
    if ast.using_shadows(u).len() == 0 {
        return Err("using-declaration introduces no shadow");
    }
    for shadow in ast.using_shadows(u) {
        if ast.decls.get(shadow).kind() != DeclKind::UsingShadow
            || ast.shadow_using(shadow) != Some(u)
            || ast.shadow_hider(shadow).is_some()
            || ast.shadow_named(shadow).is_some()
        {
            return Err("using-declaration does not introduce a direct visible function shadow");
        }
        let target = ast.using_target(shadow).ok_or("shadow has no recorded target")?;
        if !matches!(ast.decls.get(target).kind(), DeclKind::Function | DeclKind::FunctionTemplate)
            || ast.spec_info(target).is_some()
            || ast.decls.get(target).name() != ast.decls.get(u).name()
            || ast.semantic_parent(target).and_then(|p| namespace_path(ast, p)).as_deref()
                != Some(qualifier)
        {
            return Err("shadow target is not a direct namespace-scope function");
        }
        let KeyRes::Key { id, kind: KeyKind::Function | KeyKind::FunctionTemplate, cause: None } =
            w.key(target)
        else {
            return Err("function has no determinate comparison key");
        };
        if destination {
            if w.existing_res(target) != (false, None) {
                return Err("shadow targets a destination resident");
            }
            let ProbeKey::Key(raw) = w.probe_u(target) else {
                return Err("function has no determinate unmapped key");
            };
            units.destination.push(raw);
        }
        units.added.push(key_of(w.entity(shadow), KeyKind::UsingShadow)?);
        units.unmapped.push(unmapped_key(w, shadow)?);
        units.targets.push(id);
    }
    Ok(units)
}

fn unmapped_key(w: &mut Walk<'_>, d: DeclId) -> Result<Digest, &'static str> {
    match w.probe_u(d) {
        ProbeKey::Key(key) => Ok(key),
        ProbeKey::Aborted(_) => Err("using-declaration or shadow has no determinate unmapped key"),
    }
}
