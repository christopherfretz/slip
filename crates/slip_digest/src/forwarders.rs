//! Verify-only projection of declared namespace function forwarders.
//! A shadow's target comes from Kiln's typed shadow record.

use std::collections::{BTreeMap, BTreeSet};

use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::types::Nns;
use slip_kiln::kiln::ast::{Ast, DeclId, NnsId};
use slip_model::Digest;
use slip_model::agreement::RuleUse;
use slip_model::declared::{
    Forwarder, ForwarderChain, ForwarderEvidence, ForwarderPoint, ForwarderReason, ForwarderUnits,
};
use slip_model::digests::{Digests, GroupClass};
use slip_model::hash::content_digest;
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
    let identities = ast
        .decls
        .ids()
        .filter(|&d| ast.decls.get(d).kind() == DeclKind::Using)
        .filter_map(|u| Some((u, identity(w, u)?)))
        .filter(|(_, id)| declared.binary_search(&id.forwarder).is_ok())
        .collect::<BTreeMap<_, _>>();
    let mut matched = BTreeMap::new();
    let cx = Check { ast, written: &using_units, identities: &identities };
    for (&u, identity) in &identities {
        let row = using_units.get(&w.entity(u)).copied();
        let check = cx.certify(w, u, identity).inspect(|_| {
            matched.insert(u, evidence.len());
            omitted.insert(w.entity(u));
            omitted.extend(ast.using_shadows(u).map(|shadow| w.entity(shadow)));
        });
        evidence.push(ForwarderEvidence {
            forwarder: identity.forwarder.clone(),
            file: w.unit_file(u).to_vec(),
            offset: w.sm.offset_of(ast.decls.get(u).loc()).map(|(_, offset)| u64::from(offset)),
            unit: row.map(|unit| unit.key),
            check,
        });
    }
    routes::collect(w, written, &matched, &mut evidence);
    (evidence, omitted)
}

struct Identity {
    forwarder: Forwarder,
    scope: Vec<Name>,
    qualifier: Vec<Name>,
    nns: NnsId,
}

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
    Some(Identity { forwarder: id, scope, qualifier, nns })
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

type Refusal = (ForwarderReason, &'static str);
use ForwarderReason::{Hidden, NamesNothing, NotFunction, OutsideMirror};

struct Check<'a> {
    ast: &'a Ast,
    written: &'a BTreeMap<DeclId, &'a Written>,
    identities: &'a BTreeMap<DeclId, Identity>,
}

struct Statement {
    point: ForwarderPoint,
    added: Digest,
    unmapped: Digest,
    qualifier_is_destination: bool,
}

impl Check<'_> {
    fn statement(&self, w: &mut Walk<'_>, u: DeclId, id: &Identity) -> Result<Statement, Refusal> {
        let ast = self.ast;
        let qualifier_is_destination = counterpart(w, &id.scope, &id.qualifier)
            .ok_or((OutsideMirror, "namespaces are not counterparts"))?;
        if !rooted_qualifier(ast, id.nns, &id.qualifier)
            || ast.semantic_parent(u).and_then(|p| namespace_path(ast, p)).as_ref()
                != Some(&id.scope)
        {
            return Err((
                OutsideMirror,
                "using-declaration lacks a direct rooted namespace qualifier and scope",
            ));
        }
        let location = ast.decls.get(u).loc();
        let direct_owned = w.sm.expansion_loc(location) == location && w.owned(u);
        let Some((_, offset)) = w.sm.offset_of(location).filter(|_| direct_owned) else {
            return Err((OutsideMirror, "using-declaration is not written directly in owned code"));
        };
        let point = ForwarderPoint {
            forwarder: id.forwarder.id(),
            file: content_digest(&w.unit_file(u)),
            offset: u64::from(offset),
        };
        Ok(Statement {
            point,
            added: self.key_of(w.entity(u), KeyKind::UsingDeclaration)?,
            unmapped: unmapped_key(w, u)?,
            qualifier_is_destination,
        })
    }

    fn key_of(&self, d: DeclId, kind: KeyKind) -> Result<Digest, Refusal> {
        self.written_unit(d, kind).map(|row| row.key)
    }

    fn written_unit(&self, d: DeclId, kind: KeyKind) -> Result<&Written, Refusal> {
        match self.written.get(&d) {
            Some(row)
                if row.class == GroupClass::Declared
                    && row.kind == kind
                    && row.causes().is_empty() =>
            {
                Ok(row)
            }
            _ => Err((
                OutsideMirror,
                "using-declaration or shadow has no determinate declaration unit",
            )),
        }
    }

    fn certify(
        &self,
        w: &mut Walk<'_>,
        u: DeclId,
        id: &Identity,
    ) -> Result<ForwarderUnits, Refusal> {
        let statement = self.statement(w, u, id)?;
        let mut units = ForwarderUnits {
            statement_keys: [statement.added, statement.unmapped],
            shadow_keys: Vec::new(),
            targets: Vec::new(),
            destination: Vec::new(),
            required_new: Vec::new(),
            required_existing: Vec::new(),
            chains: Vec::new(),
            routes: Vec::new(),
            listed: Vec::new(),
            unlisted: Vec::new(),
        };
        if self.ast.using_shadows(u).len() == 0 {
            return Err((NamesNothing, "using-declaration introduces no shadow"));
        }
        for shadow in self.ast.using_shadows(u) {
            let chain = self.chain(w, u, shadow, id, &statement, &mut units)?;
            units.shadow_keys.push([
                self.key_of(w.entity(shadow), KeyKind::UsingShadow)?,
                unmapped_key(w, shadow)?,
            ]);
            units.targets.push(chain.entity);
            units.chains.push(chain);
        }
        Ok(units)
    }

    fn chain<'a>(
        &'a self,
        w: &mut Walk<'_>,
        u: DeclId,
        shadow: DeclId,
        mut id: &'a Identity,
        first: &Statement,
        units: &mut ForwarderUnits,
    ) -> Result<ForwarderChain, Refusal> {
        let ast = self.ast;
        let (target, links) = ast.using_terminal(shadow);
        if ast.shadow_named(links.last().copied().unwrap_or(shadow)).is_some() {
            return Err((OutsideMirror, "using-declaration has a cyclic shadow chain"));
        }
        let mut owner = u;
        let mut steps = vec![first.point];
        let mut qualifier_is_destination = first.qualifier_is_destination;
        let mut existing = false;
        self.check_shadow(w, shadow, owner, target)?;
        for named in links {
            owner = ast
                .shadow_using(named)
                .ok_or((OutsideMirror, "named shadow has no using-declaration"))?;
            self.check_shadow(w, named, owner, target)?;
            if let Some(next) = self.identities.get(&owner) {
                if existing || next.scope != id.qualifier || next.qualifier != id.scope {
                    return Err((OutsideMirror, "declared step crosses the mirrored namespaces"));
                }
                let statement = self.statement(w, owner, next)?;
                steps.push(statement.point);
                units.required_new.extend([
                    statement.added,
                    statement.unmapped,
                    self.key_of(w.entity(named), KeyKind::UsingShadow)?,
                    unmapped_key(w, named)?,
                ]);
                qualifier_is_destination = statement.qualifier_is_destination;
                id = next;
            } else {
                if !existing
                    && ast.semantic_parent(owner).and_then(|ns| namespace_path(ast, ns)).as_deref()
                        != Some(&id.qualifier)
                {
                    return Err((
                        OutsideMirror,
                        "existing using-declaration is outside the imported namespace",
                    ));
                }
                for (decl, kind) in
                    [(owner, KeyKind::UsingDeclaration), (named, KeyKind::UsingShadow)]
                {
                    let row = self.written_unit(w.entity(decl), kind)?;
                    units.required_existing.push((row.key, row.digest));
                }
                existing = true;
            }
        }
        let entity = self.terminal(
            w,
            u,
            target,
            (!existing).then_some(id.qualifier.as_slice()),
            !existing && qualifier_is_destination,
            units,
        )?;
        Ok(ForwarderChain { entity, steps })
    }

    fn check_shadow(
        &self,
        w: &Walk<'_>,
        shadow: DeclId,
        owner: DeclId,
        target: DeclId,
    ) -> Result<(), Refusal> {
        let ast = self.ast;
        if ast.decls.get(shadow).kind() != DeclKind::UsingShadow
            || ast.shadow_using(shadow) != Some(owner)
            || ast.using_target(shadow).map(|decl| w.entity(decl)) != Some(w.entity(target))
        {
            return Err((OutsideMirror, "using-declaration has an invalid shadow chain"));
        }
        if ast.shadow_hider(shadow).is_some() {
            return Err((Hidden, "using-declaration introduces a hidden shadow"));
        }
        Ok(())
    }

    fn terminal(
        &self,
        w: &mut Walk<'_>,
        u: DeclId,
        target: DeclId,
        qualifier: Option<&[Name]>,
        qualifier_is_destination: bool,
        units: &mut ForwarderUnits,
    ) -> Result<Digest, Refusal> {
        let ast = self.ast;
        if !matches!(ast.decls.get(target).kind(), DeclKind::Function | DeclKind::FunctionTemplate)
            || ast.spec_info(target).is_some()
        {
            return Err((NotFunction, "shadow target is not a direct namespace-scope function"));
        }
        if ast.decls.get(target).name() != ast.decls.get(u).name()
            || qualifier.is_some_and(|qualifier| {
                ast.semantic_parent(target).and_then(|p| namespace_path(ast, p)).as_deref()
                    != Some(qualifier)
            })
        {
            return Err((OutsideMirror, "shadow terminal is outside the mirrored namespace"));
        }
        let KeyRes::Key { id, kind: KeyKind::Function | KeyKind::FunctionTemplate, cause: None } =
            w.key(target)
        else {
            return Err((OutsideMirror, "function has no determinate comparison key"));
        };
        if qualifier_is_destination {
            if w.existing_res(target) != (false, None) {
                return Err((OutsideMirror, "shadow targets a destination resident"));
            }
            let ProbeKey::Key(raw) = w.probe_u(target) else {
                return Err((OutsideMirror, "function has no determinate unmapped key"));
            };
            units.destination.push(raw);
        }
        Ok(id)
    }
}

fn unmapped_key(w: &mut Walk<'_>, d: DeclId) -> Result<Digest, Refusal> {
    match w.probe_u(d) {
        ProbeKey::Key(key) => Ok(key),
        ProbeKey::Aborted(_) => {
            Err((OutsideMirror, "using-declaration or shadow has no determinate unmapped key"))
        }
    }
}
