//! WP-453. Kiln supplies the linkage evidence. The migration's own unit
//! keys are used only to select the move and to return refusal subjects.

mod certificate;

use crate::{Input, ReadOnly, ReadOnlyFiles, query::Keys};
use slip_kiln::Unit;
use slip_kiln::kiln::ast::{
    DeclId,
    decl::{DeclFlags, DeclKind},
    templates::SpecKind,
};
use slip_kiln::kiln::definition_lookup::{DeclIdentityMove, NamespaceRename, decl_identity_key};
use slip_kiln::kiln::linkage::{
    Always, DependencyMatches, Elsewhere, Emission, LanguageLinkage, LinkageKind, OnUse,
    ProviderKind, TuLinkage,
};
use slip_model::Digest;
use slip_model::abi::Image;
use slip_model::declared::Declared;
use slip_model::hash::tagged_digest;
use slip_model::keys::{KeyKind, Name, Parent};
use slip_model::transform::FileClass;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Failure to extract or certify a command's ABI image. When `pins` is `Some`,
/// it names the exact mover unit IDs responsible (the failing entity or its
/// certified dependency bound); `None` means uncertified, so callers fall back
/// to `local_movers`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbiError {
    pub reason: String,
    pub pins: Option<BTreeSet<Digest>>,
}

impl AbiError {
    pub fn uncertified(reason: impl Into<String>) -> Self {
        Self { reason: reason.into(), pins: None }
    }

    /// Observer-scoped refusal (e.g. post-image parse failure): contains the
    /// failure to the broken observer without carpet-bombing `local_movers`.
    pub fn observer(reason: impl Into<String>) -> Self {
        Self { reason: reason.into(), pins: Some(BTreeSet::new()) }
    }
}

impl fmt::Display for AbiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.reason)
    }
}

impl From<&str> for AbiError {
    fn from(reason: &str) -> Self {
        Self::uncertified(reason)
    }
}

impl From<String> for AbiError {
    fn from(reason: String) -> Self {
        Self::uncertified(reason)
    }
}

/// Whether `d` is (or lies inside) an implicit class template instantiation
/// without being explicitly specialized or explicitly instantiated itself.
/// Kiln classifies defaulted/implicit special members of implicit class
/// template specializations as `OnUse(NotUserProvided)` and synthesized
/// inheriting constructors as `OnUse(Inline)` before `OnUse(ImplicitInstantiation)`;
/// like other implicit instantiations, they are emitted on-use in the compiling
/// translation unit.
fn in_implicit_class_instantiation(ast: &slip_kiln::kiln::ast::Ast, mut d: DeclId) -> bool {
    if ast.member_spec_info(d).is_some_and(|(_, m)| m.kind != SpecKind::ImplicitInstantiation) {
        return false;
    }
    for _ in 0..64 {
        if let Some((_, s)) = ast.spec_info(d) {
            return s.kind == SpecKind::ImplicitInstantiation;
        }
        let Some(parent) = ast.semantic_parent(d) else { return false };
        let kind = ast.decls.get(parent).kind();
        if !matches!(kind, DeclKind::CXXRecord | DeclKind::ClassTemplateSpecialization) {
            return false;
        }
        d = parent;
    }
    false
}

/// Whether `d` (or its enclosing class specialization) is governed by an
/// explicit instantiation definition (`template struct Vec<T>;`).
fn in_explicit_instantiation_def(ast: &slip_kiln::kiln::ast::Ast, mut d: DeclId) -> bool {
    for _ in 0..64 {
        if ast
            .member_spec_info(d)
            .is_some_and(|(_, m)| m.kind == SpecKind::ExplicitInstantiationDefinition)
            || ast
                .spec_info(d)
                .is_some_and(|(_, s)| s.kind == SpecKind::ExplicitInstantiationDefinition)
        {
            return true;
        }
        let Some(parent) = ast.semantic_parent(d) else { return false };
        let kind = ast.decls.get(parent).kind();
        if !matches!(kind, DeclKind::CXXRecord | DeclKind::ClassTemplateSpecialization) {
            return false;
        }
        d = parent;
    }
    false
}

/// Whether `d` is ODR-used in this translation unit (per Kiln's `DeclFlags::USED`).
fn is_odr_used(ast: &slip_kiln::kiln::ast::Ast, d: DeclId) -> bool {
    ast.decls.get(d).has(DeclFlags::USED) || ast.decls.get(ast.first(d)).has(DeclFlags::USED)
}

/// A non-ODR-used in-class `static` constant data member with an initializer
/// and no out-of-line definition emits and references no object symbol
/// (`[basic.def.odr]`, e.g. `std::tuple_size<T>::value`).
fn is_unreferenced_in_class_static_const(
    ast: &slip_kiln::kiln::ast::Ast,
    kind: LinkageKind,
    decl: DeclId,
    symbols: &[slip_kiln::kiln::linkage::LinkageSymbol],
) -> bool {
    if kind != LinkageKind::StaticMember || is_odr_used(ast, decl) {
        return false;
    }
    let first = ast.first(decl);
    ast.is_in_class_static(first)
        && ast.decls.var(first).is_some_and(|v| v.init.is_some())
        && symbols.iter().all(|s| s.emission == Emission::Elsewhere(Elsewhere::NoDefinition))
}

/// Kiln's record of an owned function or variable with no definition in this
/// command: no visible definition (`LinkageEntity::definition`), not defined
/// here, and first written in a rebuilt source. Whether the command refers to
/// it is Kiln's ODR-use flag, checked by the caller.
fn is_owned_declaration_only(
    row: &slip_kiln::kiln::linkage::LinkageEntity,
    rebuilt_sources: &BTreeMap<&str, bool>,
) -> bool {
    matches!(row.kind, LinkageKind::Function | LinkageKind::Variable | LinkageKind::StaticMember)
        && row.definition.is_none()
        && !row.defined_here
        && row.provider.is_none()
        && row
            .location
            .as_ref()
            .is_some_and(|l| rebuilt_sources.get(l.file.as_ref()) == Some(&true))
}

/// A symbol with no definition and no provider of any kind in this command.
fn unprovided(symbol: &slip_kiln::kiln::linkage::LinkageSymbol) -> bool {
    !symbol.defined_here
        && symbol.provider_kind.is_none()
        && symbol.emission == Emission::Elsewhere(Elsewhere::NoDefinition)
}

/// Mover unit IDs directly identifying `decl` (or its enclosing class/namespace
/// declaration) within `selection.local`. On the post image, maps through
/// `declared`'s reverse rules so the returned IDs stay in original fold space.
fn failing_entity_pins(
    input: &Input<'_>,
    declared: &Declared,
    pre: bool,
    mut decl: DeclId,
    selection: &Selection,
) -> BTreeSet<Digest> {
    let files = ReadOnlyFiles::new(declared.files(), input.sm, input.subject_path);
    let mut keys = if pre {
        Keys::new(input)
    } else {
        Keys::with_rules(
            input,
            declared.rules(),
            ReadOnly::files(&files),
            declared.existing(),
            declared.existing_local(),
            declared.existing_openings(),
        )
    };
    let mut pins = BTreeSet::new();
    for _ in 0..64 {
        let entity = keys.entity(decl);
        if let Ok(id) = keys.unit_id(entity)
            && selection.local.contains(&id)
        {
            pins.insert(id);
            break;
        }
        let Some(parent) = input.ast.semantic_parent(decl) else { break };
        if input.ast.decls.get(parent).kind() == DeclKind::Namespace
            || input.ast.decls.get(parent).kind() == DeclKind::TranslationUnit
        {
            break;
        }
        decl = parent;
    }
    pins
}

/// Any declared rule (namespace relocation, entity relocation, or rename) can
/// change an external-linkage symbol's mangled name.
pub fn migration(declared: &Declared) -> bool {
    !declared.rules().rules().is_empty()
}

fn is_single_namespace_rule(declared: &Declared) -> bool {
    matches!(declared.rules().rules(), [r] if r.kind == KeyKind::Namespace)
}

/// Recover a namespace path from the exact parent keys in its own image.
/// A nested destination can be absent before the relocation.
fn path(input: &Input<'_>, declared: &Declared, post: bool) -> Option<Vec<String>> {
    let [rule] = declared.rules().rules() else { return None };
    let (mut parent, leaf) =
        if post { (rule.parent, &rule.name) } else { (rule.to_parent, &rule.to_name) };
    let Name::Identifier(leaf) = leaf else { return None };
    let mut path = vec![String::from_utf8(leaf.clone()).ok()?];
    if parent != Parent::Root {
        let mut keys = Keys::new(input);
        let mut namespaces = BTreeMap::new();
        for d in
            input.ast.decls.ids().filter(|&d| input.ast.decls.get(d).kind() == DeclKind::Namespace)
        {
            if let Ok(key) = keys.key(keys.entity(d)) {
                namespaces.insert(key.id(), key);
            }
        }
        while let Parent::Unit(id) = parent {
            let key = namespaces.remove(&id)?;
            let Name::Identifier(name) = key.name else { return None };
            path.push(String::from_utf8(name).ok()?);
            parent = key.parent;
        }
        path.reverse();
    }
    (parent == Parent::Root).then_some(path)
}

fn candidates<'a>(input: &'a Input<'a>) -> impl Iterator<Item = DeclId> + 'a {
    let ast = input.ast;
    ast.decls.ids().filter(|&decl| {
        // A block-scope extern has its own namespace identity. Kiln
        // projects each instantiated copy independently of the pattern,
        // including copies that have no written declaration extent.
        (ast.is_block_scope_extern(decl)
            || (ast.decl_extents.get(decl).is_some()
                && ast
                    .semantic_parent(decl)
                    .is_some_and(|p| ast.decls.get(p).kind() == DeclKind::Namespace)))
            && !ast.in_anonymous_namespace(decl)
            && !matches!(
                ast.decls.get(decl).kind(),
                DeclKind::Namespace
                    | DeclKind::UsingDirective
                    | DeclKind::StaticAssert
                    | DeclKind::Empty
                    | DeclKind::LinkageSpec
                    | DeclKind::Export
            )
            && ast.spec_info(decl).is_none_or(|(_, s)| s.kind == SpecKind::ExplicitSpecialization)
    })
}

/// Intersect the folded movers with this command's original declarations.
/// Used when a failed post parse cannot identify the changed symbol.
pub fn local_movers(input: &Input<'_>, movers: &BTreeSet<Digest>) -> BTreeSet<Digest> {
    let mut keys = Keys::new(input);
    candidates(input)
        .filter_map(|d| keys.unit_id(keys.entity(d)).ok())
        .filter(|id| movers.contains(id))
        .collect()
}

/// Recover the relocation from the declared mapping for a standalone
/// verify. A signature-only change does not move its enclosing namespace.
fn mapped_units(input: &Input<'_>, declared: &Declared, files: &ReadOnlyFiles) -> Selection {
    let mut actual = Keys::new(input);
    let mut mapped = Keys::with_rules(
        input,
        declared.rules(),
        ReadOnly::files(files),
        declared.existing(),
        declared.existing_local(),
        declared.existing_openings(),
    );
    let mut selection = Selection::default();
    for decl in candidates(input) {
        let entity = actual.entity(decl);
        match (actual.key(entity), mapped.key(entity)) {
            (Ok(before), Ok(after))
                if before.parent == after.parent && before.name == after.name => {}
            (Ok(_), Ok(_)) => match mapped.unit_id(entity) {
                Ok(id) => selection.select(input, decl, id),
                Err(_) => selection.incomplete = true,
            },
            _ => {
                // An unkeyable declaration outside the relocation cannot be a
                // mover. Require exact agreement of the two parent identities.
                selection.incomplete |= !input.ast.semantic_parent(decl).is_some_and(
                    |p| matches!((actual.key_id(p), mapped.key_id(p)), (Ok(a), Ok(b)) if a == b),
                );
            }
        }
    }
    selection
}

/// Read an unmodified post-image record. The actual spellings are never
/// projected. Only the pre-image's comparison keys receive the move.
///
/// # Errors
/// Missing or ambiguous ABI evidence cannot prove a linkage transition.
pub fn post(
    unit: &Unit<'_>,
    input: &Input<'_>,
    declared: &Declared,
) -> Result<(Image, Option<Vec<String>>), AbiError> {
    let files = ReadOnlyFiles::new(declared.files(), input.sm, input.subject_path);
    let selection = mapped_units(input, declared, &files);
    let tu = unit.linkage_names(None).ok_or("missing post-image linkage query")?;
    let single_ns = is_single_namespace_rule(declared);
    let use_slip_keys = !single_ns;
    let mut image = record(input, declared, &tu, selection, false, use_slip_keys)?;
    if !declared.created().is_empty() {
        let mut mapped = Keys::with_rules(
            input,
            declared.rules(),
            ReadOnly::files(&files),
            declared.existing(),
            declared.existing_local(),
            declared.existing_openings(),
        );
        let mut created = BTreeSet::new();
        for row in &tu.entities {
            if row.kind != LinkageKind::ModuleUnit
                && let Some(key) = row.key.as_deref()
                && let Ok(unit) = mapped.unit_id(mapped.entity(row.decl))
                && declared.created().binary_search(&unit).is_ok()
            {
                let group_key = if use_slip_keys {
                    mapped.key_id(mapped.entity(row.decl)).unwrap_or_else(|_| identity(key))
                } else {
                    identity(key)
                };
                created.insert(group_key);
            }
        }
        for ((key, _, _), group) in &mut image.groups {
            group.created = created.contains(key);
        }
    }
    let target = if single_ns { path(input, declared, true) } else { None };
    Ok((image, target))
}

type Subjects = BTreeMap<Box<[u8]>, BTreeSet<Digest>>;

/// Both Kiln certificates and exact reverse matches refer to the unprojected
/// keys of the image being queried. The pin IDs remain in Slip's original
/// fold space on *both* sides.
#[derive(Default)]
struct Selection {
    local: BTreeSet<Digest>,
    subjects: Subjects,
    incomplete: bool,
}

impl Selection {
    fn select(&mut self, input: &Input<'_>, decl: DeclId, id: Digest) {
        self.local.insert(id);
        let ast = input.ast;
        let canonical = ast.entity_key(ast.described_template(decl).unwrap_or(decl));
        if let Some(key) = decl_identity_key(ast, input.sm, canonical, None) {
            self.subjects.entry(key).or_default().insert(id);
        } else {
            self.incomplete = true;
        }
    }
}

/// Project the original declarations while preserving original-image
/// dependencies. Each observer can see a different subset of the movers.
///
/// # Errors
/// An unprovable projection or unavailable symbol set is a refusal.
pub fn pre(
    unit: &Unit<'_>,
    input: &Input<'_>,
    declared: &Declared,
    movers: &BTreeSet<Digest>,
    target: Option<&[String]>,
) -> Result<Image, AbiError> {
    let mut keys = Keys::new(input);
    let mut selected = BTreeSet::new();
    let mut retained = BTreeSet::new();
    let mut selection = Selection::default();
    let ast = input.ast;
    for decl in candidates(input) {
        let entity = keys.entity(decl);
        let Ok(id) = keys.unit_id(entity) else { continue };
        let canonical = ast.entity_key(ast.described_template(decl).unwrap_or(decl));
        if movers.contains(&id) {
            selected.insert(canonical);
            selection.select(input, decl, id);
        } else if ast.partial_spec_info(canonical).is_some() || ast.spec_info(canonical).is_some() {
            retained.insert(canonical);
        }
    }
    let moved = selected.into_iter().collect::<Vec<_>>();
    // A retained specialization is only relevant to a selected template.
    let retained = retained
        .into_iter()
        .filter(|&d| {
            ast.spec_info(d)
                .map(|(_, s)| s.template)
                .or_else(|| ast.partial_spec_info(d).map(|(_, s)| s.template))
                .is_some_and(|template| moved.contains(&ast.entity_key(template)))
        })
        .collect::<Vec<_>>();
    // For non-single-namespace rules (entity relocations, renames, multi-rule
    // tables) join pre and post in pre-image Slip KeyId space. For a single
    // namespace rule with no moved decls in this TU, no projection is needed.
    let single_ns = is_single_namespace_rule(declared);
    let use_slip_keys = !single_ns;
    if !single_ns || moved.is_empty() {
        let tu = unit.linkage_names(None).ok_or("missing original ABI record")?;
        return record(input, declared, &tu, selection, true, use_slip_keys);
    }
    let (Some(from), Some(to)) = (path(input, declared, false), target) else {
        let tu = unit.linkage_names(None).ok_or("missing original ABI record")?;
        return record(input, declared, &tu, selection, true, false);
    };
    let from = from.iter().map(String::as_str).collect::<Vec<_>>();
    let to = to.iter().map(String::as_str).collect::<Vec<_>>();
    let rename = NamespaceRename { from: &from, to: &to };
    let movement = match DeclIdentityMove::new(ast, input.sm, rename, &moved, &retained) {
        Ok(movement) => movement,
        Err(why) => {
            if let Some(plain) = unit.linkage_names(None)
                && plain.entities.iter().all(|e| matches!(&e.symbols, Ok(s) if s.is_empty()))
            {
                return record(input, declared, &plain, selection, true, false);
            }
            return Err(AbiError::uncertified(format!("linkage projection failed {why:?}")));
        }
    };
    let tu = unit.linkage_names(Some(&movement)).ok_or("missing pre-image linkage query")?;
    record(input, declared, &tu, selection, true, false)
}

fn identity(key: &[u8]) -> Digest {
    tagged_digest("slip.linkage.v1", key)
}

fn member_identity(key: &[u8]) -> Digest {
    tagged_digest("slip.linkage.member.v1", key)
}

/// Convert the reverse query into per-row pin sets. Undetermined entries
/// still participate in the eager comparison below, including entries
/// without a usable declaration key for one of the moved subjects.
fn reverse(tu: &TuLinkage, subjects: &Subjects) -> BTreeMap<(usize, usize), BTreeSet<Digest>> {
    let keys = subjects.keys().map(AsRef::as_ref).collect::<Vec<_>>();
    let matches = match tu.symbols_depending_on(&keys) {
        DependencyMatches::Complete(rows) => rows,
        DependencyMatches::Partial { dependents, .. } => dependents,
    };
    let mut pins = BTreeMap::new();
    for (e, s) in matches {
        if let Ok(symbols) = &tu.entities[e].symbols
            && let Ok(deps) = &symbols[s].attribution
        {
            let ids = deps
                .iter()
                .filter_map(|dep| subjects.get(dep.key.as_ref()))
                .flatten()
                .copied()
                .collect();
            pins.insert((e, s), ids);
        }
    }
    pins
}

/// A nested member or auxiliary entry point can have a different provider from
/// the primary declaration. Only the symbol's own source and unit can discharge
/// its obligation.
fn record_provider(
    ast: &slip_kiln::kiln::ast::Ast,
    tu: &TuLinkage,
    rebuilt_sources: &BTreeMap<&str, bool>,
    decl: DeclId,
    symbol: &slip_kiln::kiln::linkage::LinkageSymbol,
    group: &mut slip_model::abi::Group,
) {
    let pattern = symbol.provider_kind == Some(ProviderKind::Pattern);
    let conditional = match symbol.emission {
        Emission::Always(_) => Some(false),
        Emission::OnUse(_) => Some(true),
        // An implicit static member may have a generic definition even when
        // this command never instantiates its storage.
        Emission::Elsewhere(Elsewhere::NoDefinition) if pattern => Some(true),
        Emission::Elsewhere(_) => None,
        Emission::Unknown(_) | Emission::NoSymbol(_) => {
            group.emission.uncertain = true;
            None
        }
    };
    let Some(conditional) = conditional else { return };
    group.emission.conditional |= conditional;
    let local = symbol.provider_unit.is_some() && symbol.provider_unit == tu.main_file;
    // An implicit or explicit template instantiation (including defaulted or
    // implicit special members and inheriting constructors of an implicit
    // class template specialization) is emitted by the compiling translation
    // unit, even when the template header itself is read-only (e.g. standard
    // library). Every other provider kind requires the provider's own source
    // file to be rebuilt.
    let emitted_where_used = (pattern
        && (matches!(
            symbol.emission,
            Emission::OnUse(OnUse::ImplicitInstantiation) | Emission::Always(Always::WeakOdr)
        ) || (matches!(
            symbol.emission,
            Emission::OnUse(OnUse::NotUserProvided | OnUse::Inline)
        ) && in_implicit_class_instantiation(ast, decl))))
        || (matches!(symbol.emission, Emission::Always(Always::WeakOdr))
            && in_explicit_instantiation_def(ast, decl));
    let rebuilt = if emitted_where_used {
        symbol.provider.is_some()
            && tu.main_file.as_deref().is_some_and(|f| rebuilt_sources.get(f) == Some(&true))
    } else {
        symbol
            .provider
            .as_ref()
            .is_some_and(|p| rebuilt_sources.get(p.file.as_ref()) == Some(&true))
    };
    if local
        && rebuilt
        && (pattern
            || (symbol.provider_kind == Some(ProviderKind::Definition) && symbol.defined_here))
    {
        group.provided.insert(symbol.name.to_string());
    } else {
        group.emission.outside = true;
    }
}

fn collect_rebuilt_sources<'a>(
    input: &'a Input<'_>,
    declared: &Declared,
) -> BTreeMap<&'a str, bool> {
    let mut rebuilt_sources = BTreeMap::new();
    for f in input.sm.file_ids() {
        let owned = declared
            .files()
            .is_some_and(|files| files.class(&(input.subject_path)(f)) != FileClass::ReadOnly);
        rebuilt_sources.entry(input.sm.file_name(f)).and_modify(|ok| *ok &= owned).or_insert(owned);
    }
    rebuilt_sources
}

fn collect_class_typeinfo(input: &Input<'_>, tu: &TuLinkage) -> BTreeMap<DeclId, BTreeSet<String>> {
    let mut class_typeinfo: BTreeMap<DeclId, BTreeSet<String>> = BTreeMap::new();
    for row in &tu.entities {
        let Ok(symbols) = &row.symbols else { continue };
        let canonical =
            input.ast.entity_key(input.ast.described_template(row.decl).unwrap_or(row.decl));
        for symbol in symbols {
            if symbol.variant == slip_kiln::kiln::linkage::LinkageVariant::TypeInfo {
                class_typeinfo.entry(canonical).or_default().insert(symbol.name.to_string());
            }
        }
    }
    class_typeinfo
}

fn build_slip_keys<'a>(
    input: &'a Input<'_>,
    declared: &'a Declared,
    files: &'a ReadOnlyFiles,
    pre: bool,
    use_slip_keys: bool,
) -> Option<Keys<'a>> {
    use_slip_keys.then(|| {
        if pre {
            Keys::new(input)
        } else {
            Keys::with_rules(
                input,
                declared.rules(),
                ReadOnly::files(files),
                declared.existing(),
                declared.existing_local(),
                declared.existing_openings(),
            )
        }
    })
}

fn resolve_row_keys(
    input: &Input<'_>,
    kind: LinkageKind,
    decl: DeclId,
    projected_key: Option<&[u8]>,
    slip_keys: &mut Option<Keys<'_>>,
    pre: bool,
    use_slip_keys: bool,
) -> Result<(Digest, Option<Digest>), AbiError> {
    let kiln_key = identity(projected_key.ok_or("missing projected ABI key")?);
    let key = if kind != LinkageKind::ModuleUnit
        && let Some(keys) = slip_keys.as_mut()
        && let Ok(id) = keys.key_id(keys.entity(decl))
    {
        id
    } else {
        kiln_key
    };
    let original = if pre && (kind == LinkageKind::ModuleUnit || use_slip_keys) {
        Some(key)
    } else if pre {
        Some(identity(
            &decl_identity_key(input.ast, input.sm, decl, None)
                .ok_or("missing original ABI key")?,
        ))
    } else {
        None
    };
    Ok((key, original))
}

fn record(
    input: &Input<'_>,
    declared: &Declared,
    tu: &TuLinkage,
    selection: Selection,
    pre: bool,
    use_slip_keys: bool,
) -> Result<Image, AbiError> {
    let mut image = Image::default();
    let mut pins = if pre { reverse(tu, &selection.subjects) } else { BTreeMap::new() };
    let bounds = certificate::Bounds::new(tu.undetermined(), &selection, pre);
    let files = ReadOnlyFiles::new(declared.files(), input.sm, input.subject_path);
    let mut slip_keys = build_slip_keys(input, declared, &files, pre, use_slip_keys);
    let rebuilt_sources = collect_rebuilt_sources(input, declared);
    let class_typeinfo = collect_class_typeinfo(input, tu);
    for (e, row) in tu.entities.iter().enumerate() {
        let symbols = match &row.symbols {
            Ok(symbols) => symbols,
            Err(why) => {
                let Some(independent) = bounds.independent(e) else {
                    let mut scoped =
                        failing_entity_pins(input, declared, pre, row.decl, &selection);
                    if let Some(certified) = bounds.certified_pins(e, &selection) {
                        scoped.extend(certified);
                    }
                    return Err(AbiError {
                        reason: format!("unavailable ABI set {why:?} for {}", row.qualified_name),
                        pins: (!scoped.is_empty()).then_some(scoped),
                    });
                };
                // These are actual parsed names on each side. A projected
                // pre-image spelling is never evidence of the edited image.
                if let Some(names) = &independent.original_names
                    && !names.is_empty()
                {
                    let key = decl_identity_key(input.ast, input.sm, row.decl, None)
                        .ok_or("missing certified ABI identity")?;
                    image
                        .independent
                        .entry(identity(&key))
                        .or_default()
                        .extend(names.iter().map(ToString::to_string));
                }
                continue;
            }
        };
        if symbols.is_empty()
            || is_unreferenced_in_class_static_const(input.ast, row.kind, row.decl, symbols)
        {
            continue;
        }
        let (key, original) = resolve_row_keys(
            input,
            row.kind,
            row.decl,
            row.key.as_deref(),
            &mut slip_keys,
            pre,
            use_slip_keys,
        )?;
        let (base_deps, base_subjects) =
            base_content_deps(input.ast, input.sm, row.decl, &class_typeinfo, &selection, pre);
        let odr_used = row.kind == LinkageKind::ModuleUnit || is_odr_used(input.ast, row.decl);
        let declared_only = !odr_used && is_owned_declaration_only(row, &rebuilt_sources);
        for (s, symbol) in symbols.iter().enumerate() {
            let member = symbol.member_key.as_deref().map(member_identity);
            let group_key = (key, member, format!("{:?}", symbol.variant));
            let is_new = !image.groups.contains_key(&group_key);
            let group = image.groups.entry(group_key).or_default();
            if is_new {
                group.unused_on_use = true;
                group.unreferenced_declaration = true;
            }
            group.unreferenced_declaration &=
                declared_only && member.is_none() && unprovided(symbol);
            let is_unevaluated_inst = symbol.emission
                == Emission::Elsewhere(Elsewhere::NoDefinition)
                && input.ast.instantiated_from(row.decl).is_some();
            group.unused_on_use &=
                !odr_used && (matches!(symbol.emission, Emission::OnUse(_)) || is_unevaluated_inst);
            if group.original.is_some() && group.original != original {
                return Err("ambiguous ABI projection".into());
            }
            group.original = original;
            group.c_linkage |= row.language == LanguageLinkage::C;
            group.names.insert(symbol.name.to_string());
            if matches!(
                symbol.variant,
                slip_kiln::kiln::linkage::LinkageVariant::TypeInfo
                    | slip_kiln::kiln::linkage::LinkageVariant::VTable
                    | slip_kiln::kiln::linkage::LinkageVariant::Vtt
                    | slip_kiln::kiln::linkage::LinkageVariant::ConstructionVTable
            ) {
                group.content_deps.extend(base_deps.iter().cloned());
                if pre {
                    group.subjects.extend(base_subjects.iter().copied());
                }
            }
            record_provider(input.ast, tu, &rebuilt_sources, row.decl, symbol, group);
            if let Some(subjects) = pins.remove(&(e, s)) {
                group.subjects.extend(subjects);
            }
        }
    }
    for names in image.independent.values_mut() {
        names.sort();
    }
    image.movers = selection.local;
    Ok(image)
}

/// Collect the ABI identities of transitive base classes referenced by a
/// derived class's emitted `TypeInfo`/`VTable`/`Vtt` objects, plus their
/// pre-image fold subjects so an unseen derived provider pins the moving base.
fn base_content_deps(
    ast: &slip_kiln::kiln::ast::Ast,
    sm: &slip_kiln::kiln::source::SourceManager,
    decl: DeclId,
    class_typeinfo: &BTreeMap<DeclId, BTreeSet<String>>,
    selection: &Selection,
    pre: bool,
) -> (BTreeSet<String>, BTreeSet<Digest>) {
    let mut deps = BTreeSet::new();
    let mut subjects = BTreeSet::new();
    let Some(root_def) = ast.definition(decl) else {
        return (deps, subjects);
    };
    let mut visited = BTreeSet::new();
    let mut stack = vec![root_def];
    while let Some(cur) = stack.pop() {
        for base in ast.decls.bases(cur, &ast.lists) {
            let Some(base_decl) = ast.types.as_record(base.ty) else { continue };
            let canonical = ast.entity_key(ast.described_template(base_decl).unwrap_or(base_decl));
            if !visited.insert(canonical) {
                continue;
            }
            if let Some(names) = class_typeinfo.get(&canonical) {
                deps.extend(names.iter().cloned());
            } else if let Some(key) = decl_identity_key(ast, sm, canonical, None) {
                deps.insert(format!("base:{}", identity(&key)));
            }
            if pre
                && let Some(key) = decl_identity_key(ast, sm, canonical, None)
                && let Some(subs) = selection.subjects.get(&key)
            {
                subjects.extend(subs.iter().copied());
            }
            if let Some(base_def) = ast.definition(base_decl) {
                stack.push(base_def);
            }
        }
    }
    (deps, subjects)
}

#[cfg(test)]
use crate::owned::case_scratch;

#[cfg(test)]
mod tests {
    mod zz_review_453r4;
    use super::*;
    use slip_kiln::kiln::linkage::{DependencySites, SiteCause};
    use slip_kiln::{ParseOptions, parse_observer_with};
    use slip_model::{Command, FileRef, Language, Observer, Origin, Phase, Status};
    use slip_verify::abi::Ledger;

    fn observer(root: &std::path::Path) -> Observer {
        observer_std(root, "-std=c++20")
    }

    fn observer_std(root: &std::path::Path, std_flag: &str) -> Observer {
        let file = root.join("test.cpp");
        Observer {
            id: Digest([0; 32]),
            command: Command {
                directory: root.to_str().unwrap().as_bytes().to_vec(),
                argv: ["clang++", std_flag, "-c", "test.cpp"]
                    .iter()
                    .map(|s| s.as_bytes().to_vec())
                    .collect(),
                env: vec![],
            },
            language: Language::Cxx,
            main: FileRef {
                path: file.to_str().unwrap().as_bytes().to_vec(),
                size: 0,
                content: Digest([0; 32]),
            },
            cost_hint: 1,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        }
    }

    fn transition(before: &str, after: &str) -> slip_verify::abi::Findings {
        transition_rule(before, after, "legacy", "acme")
    }

    fn try_transition(before: &str, after: &str) -> Result<slip_verify::abi::Findings, AbiError> {
        try_transition_rule(before, after, "legacy", "acme")
    }

    fn transition_rule(
        before: &str,
        after: &str,
        from: &str,
        to: &str,
    ) -> slip_verify::abi::Findings {
        try_transition_rule(before, after, from, to).unwrap()
    }

    fn try_transition_rule(
        before: &str,
        after: &str,
        from: &str,
        to: &str,
    ) -> Result<slip_verify::abi::Findings, AbiError> {
        try_transition_rule_std(before, after, from, to, "-std=c++20")
    }

    fn try_transition_rule_std(
        before: &str,
        after: &str,
        from: &str,
        to: &str,
        std_flag: &str,
    ) -> Result<slip_verify::abi::Findings, AbiError> {
        let root = case_scratch::Scratch::in_test_root_or_temp("wp453-pair")
            .unwrap()
            .canonicalized()
            .unwrap();
        let file = root.join("test.cpp");
        let observer = observer_std(&root, std_flag);
        let rule = slip_model::migrate::MigrateRule::parse(to, from).unwrap();
        let declared = Declared::new(vec![rule.to_key_rule()], vec![], vec![], vec![])
            .unwrap()
            .with_files(Some(slip_model::transform::Ownership {
                owned: vec![observer.command.directory.clone()],
                readonly: vec![],
                rebuilt: vec![],
            }));
        let parse = |text: &str, movers: Option<&BTreeSet<Digest>>, target: Option<&[String]>| {
            std::fs::write(&file, text).unwrap();
            let mut options = ParseOptions::default();
            options.linkage = true;
            options.pp_record = true;
            options.written = true;
            let (shard, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
                crate::map::with_input(unit, &|p| p.to_vec(), |input| match movers {
                    Some(m) => pre(unit, input, &declared, m, target).map(|img| (img, None)),
                    None => post(unit, input, &declared),
                })
            })
            .unwrap();
            assert_eq!(shard.outcome.status, Status::Ok, "{text}");
            ran.unwrap().unwrap()
        };
        let (post, target) = parse(after, None, None)?;
        let (pre, _) = parse(before, Some(&post.movers), target.as_deref())?;
        let mut ledger = Ledger::default();
        ledger.observe(pre, post);
        Ok(ledger.finish())
    }

    #[test]
    fn wp453_deleted_anonymous_union_constructors_are_not_providers() {
        // Define NT outside the move so that no missing user definition can
        // hide the spurious C1/C2 providers on W. Kiln WP-5359 withholds the
        // anonymous-subobject symbol set directly.
        let source = "struct NT { NT(){} NT(const NT&){} ~NT(){} int v; };
            namespace legacy {
                struct W;
                struct W { union { NT a; int x; }; };
                static_assert(!__is_constructible(W, const W&));
                int use(W *w) { return w->x; }
            }";
        let union = "union { NT a; int x; };";
        for text in [
            source.to_owned(),
            source.replace(union, &format!("struct {{ {union} }};")),
            source
                .replace(union, &format!("struct {{ {union} }} nested;"))
                .replace("w->x", "w->nested.x"),
        ] {
            let err = try_transition(&text, &text.replace("legacy", "acme")).unwrap_err();
            assert!(
                err.reason.contains("unavailable ABI set Emission(AnonymousSubobject)"),
                "{text} {err}"
            );
        }
        // Unchanged names for this class do not block a different move.
        let other = source.replace("legacy", "fixed") + " namespace legacy { int i; }";
        let result = transition(&other, &other.replace("legacy", "acme"));
        assert!(result.reasons.is_empty(), "{result:?}");
    }

    #[test]
    fn wp453_deleted_anonymous_struct_constructors_are_not_providers() {
        let source = "struct NT { NT(){} NT(const NT&)=delete; NT(NT&&)=delete; ~NT(){} int v; };
            namespace legacy {
                struct W { struct { NT a; int x; }; };
                int use(W *w) { return w->x; }
            }";
        let err = try_transition(source, &source.replace("legacy", "acme")).unwrap_err();
        assert!(err.reason.contains("unavailable ABI set Emission(AnonymousSubobject)"), "{err}");
        let other = source.replace("legacy", "fixed") + " namespace legacy { int i; }";
        let result = transition(&other, &other.replace("legacy", "acme"));
        assert!(result.reasons.is_empty(), "{result:?}");
    }

    #[test]
    fn wp453_named_field_of_unnamed_union_type_keeps_its_provider() {
        // llvm::APInt's storage shape. The anonymous-union veto must
        // distinguish an unnamed type from an anonymous union.
        let source = "namespace legacy {
            struct W { union { int x; int* p; } U; W(){ U.x=1; } };
            int use(W *w) { return w->U.x; }
        }";
        let result = transition(source, &source.replace("legacy", "acme"));
        assert!(result.reasons.is_empty(), "{result:?}");
    }

    #[test]
    fn wp453_extern_template_needs_a_symbol_provider() {
        for ty in ["int", "unsigned"] {
            let source = "namespace legacy {
                template<class T> struct R { static int k() { return 7; } static int g(); };
                template<class T> inline int R<T>::g() { return 8; }
                extern template struct R<TYPE>;
                int u() { return R<TYPE>::k() + R<TYPE>::g(); }
            }"
            .replace("TYPE", ty);
            let result = transition(&source, &source.replace("legacy", "acme"));
            assert!(!result.pins.is_empty(), "{ty} {result:?}");
            assert_eq!(result.reasons.len(), 2, "{ty} {result:?}");
            assert!(
                result.reasons.iter().all(|s| s.contains("no definition in closed world")),
                "{ty} {result:?}"
            );
            let supplied = source.replace("extern template", "template");
            let result = transition(&supplied, &supplied.replace("legacy", "acme"));
            assert!(result.reasons.is_empty(), "{ty} {result:?}");
        }
    }

    #[test]
    fn wp453_anonymous_structs_keep_valid_providers() {
        for body in [
            "struct { int a; int x; }; union { int b; };",
            "struct { int a; int x; }; union { int b; }; ~W();",
            "struct { int a; int x; }; union { int b; }; ~W(); void kill() { this->~W(); }",
            "struct { struct { int a; }; int x; };",
        ] {
            let source = format!(
                "namespace legacy {{
                struct W {{ {body} }};
                int use(W *w) {{ return w->x; }}
            }}"
            );
            let result = transition(&source, &source.replace("legacy", "acme"));
            if body.contains("kill") {
                // Only the destroyed variant is referenced and unprovided.
                assert!(!result.reasons.is_empty(), "{body} {result:?}");
                assert!(result.reasons.iter().all(|r| r.contains("no definition")), "{result:?}");
            } else {
                // A destructor nothing in the closed world refers to is released.
                assert!(result.reasons.is_empty(), "{body} {result:?}");
            }
        }
        // Non-trivial anonymous subobjects withhold their symbol sets in Kiln
        // WP-5359 when moving, while leaving unrelated moves unaffected.
        for body in
            ["struct { NT a; int x; }; union { int b; };", "struct { struct { NT a; }; int x; };"]
        {
            let source = format!(
                "namespace legacy {{
                struct NT {{ NT(){{}} NT(const NT&){{}} NT(NT&&){{}}
                    NT& operator=(const NT&){{return *this;}}
                    NT& operator=(NT&&){{return *this;}} ~NT(){{}} int v; }};
                struct W {{ {body} }};
                int use(W *w) {{ return w->x; }}
            }}"
            );
            let err = try_transition(&source, &source.replace("legacy", "acme")).unwrap_err();
            assert!(
                err.reason.contains("unavailable ABI set Emission(AnonymousSubobject)"),
                "{body} {err}"
            );
            let other = source.replace("legacy", "fixed") + " namespace legacy { int i; }";
            let result = transition(&other, &other.replace("legacy", "acme"));
            assert!(result.reasons.is_empty(), "{body} {result:?}");
        }
    }

    #[test]
    fn wp453_unrelated_std_string_does_not_poison_move() {
        let source = "#include <string>\nnamespace legacy { int i = 1; }\n";
        for std_flag in ["-std=c++17", "-std=c++20"] {
            let result = try_transition_rule_std(
                source,
                &source.replace("legacy", "acme"),
                "legacy",
                "acme",
                std_flag,
            )
            .unwrap();
            assert!(result.reasons.is_empty(), "{std_flag}: {result:?}");
        }
    }

    #[test]
    fn wp453_unrelated_std_variant_does_not_poison_move() {
        let source = "#include <variant>
            #include <string>
            namespace legacy { int i = 1; }
            int f(std::variant<int, std::string> v) { return (int)v.index() + legacy::i; }";
        for std_flag in ["-std=c++17", "-std=c++20"] {
            let result = try_transition_rule_std(
                source,
                &source.replace("legacy", "acme"),
                "legacy",
                "acme",
                std_flag,
            )
            .unwrap();
            assert!(result.reasons.is_empty(), "{std_flag}: {result:?}");
        }
    }

    #[test]
    fn wp453_std_vector_of_moved_type_is_emitted_where_used() {
        // Instantiating read-only standard-library templates with a moved type
        // emits implicit instantiations (and their defaulted/implicit special
        // members) in the compiling translation unit, not in libstdc++.
        let source = "#include <memory>
            #include <utility>
            #include <vector>
            namespace legacy { struct S { int x; }; }
            int use() {
                std::vector<legacy::S> v(2);
                auto p = std::make_pair(legacy::S{1}, 2);
                std::unique_ptr<legacy::S> u(new legacy::S{p.first.x});
                return (int)v.size() + u->x;
            }";
        let result = try_transition_rule_std(
            source,
            &source.replace("legacy", "acme"),
            "legacy",
            "acme",
            "-std=c++17",
        )
        .unwrap();
        assert!(result.reasons.is_empty(), "std templates of legacy::S: {result:?}");

        // Kiln WP-5388 omits unused bodiless local-class members and separates
        // distinct nested members via `LinkageSymbol::member_key`, so both the
        // reduced local-class `_Guard` repro and real `std::vector::push_back`
        // (libstdc++ `_M_realloc_append`) verify with zero ABI findings.
        let local_guard = "namespace std_like {
            template <typename T> void push(T) {
                struct _Guard {
                    _Guard(T*) {}
                    ~_Guard() {}
                private:
                    _Guard(const _Guard&);
                };
                T x{};
                _Guard g(&x);
            }
        }
        namespace legacy { struct S { int x; }; }
        void use() { std_like::push(legacy::S{1}); }";
        let guard_res = try_transition_rule_std(
            local_guard,
            &local_guard.replace("legacy", "acme"),
            "legacy",
            "acme",
            "-std=c++17",
        )
        .unwrap();
        assert!(guard_res.reasons.is_empty(), "std_like::push _Guard: {guard_res:?}");

        let push = "#include <vector>
            namespace legacy { struct S { int x; }; }
            int use() { std::vector<legacy::S> v; v.push_back({1}); return (int)v.size(); }";
        let push_res = try_transition_rule_std(
            push,
            &push.replace("legacy", "acme"),
            "legacy",
            "acme",
            "-std=c++17",
        )
        .unwrap();
        assert!(push_res.reasons.is_empty(), "std::vector::push_back: {push_res:?}");

        // Kiln WP-5387 encodes deeply nested template identities iteratively,
        // so unrelated deep instantiations no longer fail with `Identity`.
        let deep = "namespace fixed {
            template <typename T> struct Box { int f() { return 1; } };
            template <int N, typename T> struct Nest { using type = typename Nest<N - 1, Box<T>>::type; };
            template <typename T> struct Nest<0, T> { using type = T; };
        }
        namespace legacy { int ok = 1; }
        int use() { fixed::Nest<30, int>::type b; return b.f() + legacy::ok; }";
        let deep_res = try_transition_rule_std(
            deep,
            &deep.replace("legacy", "acme"),
            "legacy",
            "acme",
            "-std=c++17",
        )
        .unwrap();
        assert!(deep_res.reasons.is_empty(), "deep template nesting: {deep_res:?}");
    }

    #[test]
    fn wp453_unavailable_abi_set_scopes_pins_to_failing_entity() {
        // When W's own ABI set is unavailable (AnonymousSubobject), scoped pins
        // identify only W, not unrelated mover `other` in the same TU.
        let source = "struct NT { NT(){} NT(const NT&){} ~NT(){} int v; };
            namespace legacy {
                struct W { union { NT a; int x; }; };
                int other() { return 7; }
                int use(W *w) { return w->x + other(); }
            }";
        let err = try_transition(source, &source.replace("legacy", "acme")).unwrap_err();
        assert!(err.reason.contains("unavailable ABI set Emission(AnonymousSubobject)"), "{err}");
        let pins = err.pins.expect("scoped pins for W");
        assert_eq!(pins.len(), 1, "must pin only W, not unrelated mover: {pins:?}");
    }

    #[test]
    fn wp453_template_parameter_object_keeps_its_provider() {
        let source = "namespace legacy { struct A { int v; };
            template<A a> int f() { return *&a.v; } int use() { return f<A{3}>(); } }";
        let result = transition(source, &source.replace("legacy", "acme"));
        assert!(result.reasons.is_empty(), "{result:?}");
    }

    #[test]
    fn wp453_nested_and_uninstantiated_patterns_require_rebuilt_sources() {
        let root = case_scratch::Scratch::in_test_root_or_temp("wp453-patterns")
            .unwrap()
            .canonicalized()
            .unwrap();
        let header = root.join("x.h");
        std::fs::write(
            &header,
            "namespace legacy {
                struct W { struct { int as; }; union { int bs; }; };
                inline int ua() { return W{}.as + W{}.bs; }
                template<class T> struct R { static int h; static int get(); };
                template<class T> int R<T>::h = 1;
                template<class T> int R<T>::get() { return h; }
                template<> int R<char>::h = 2;
                R<long> raw;
            }",
        )
        .unwrap();
        std::fs::write(root.join("test.cpp"), "#include \"x.h\"\n").unwrap();
        let observer = observer(&root);
        let mut options = ParseOptions::default();
        options.linkage = true;
        options.pp_record = true;
        options.written = true;
        let (shard, ran) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
            crate::map::with_input(unit, &|p| p.to_vec(), |input| {
                let tu = unit.linkage_names(None).unwrap();
                for class in [FileClass::Owned, FileClass::Rebuilt, FileClass::ReadOnly] {
                    let mut files = slip_model::transform::Ownership {
                        owned: vec![observer.main.path.clone()],
                        rebuilt: vec![],
                        readonly: vec![],
                    };
                    match class {
                        FileClass::Owned => &mut files.owned,
                        FileClass::Rebuilt => &mut files.rebuilt,
                        FileClass::ReadOnly => &mut files.readonly,
                    }
                    .push(header.as_os_str().as_encoded_bytes().to_vec());
                    let declared = Declared::none().with_files(Some(files));
                    let image =
                        record(input, &declared, &tu, Selection::default(), false, false).unwrap();
                    // Non-template special members and uninstantiated static
                    // storage patterns still require the header itself to be
                    // rebuilt.
                    for name in [
                        "_ZN6legacy1WUt_D1Ev",
                        "_ZN6legacy1WUt_D2Ev",
                        "_ZN6legacy1WUt0_D1Ev",
                        "_ZN6legacy1WUt0_D2Ev",
                        "_ZN6legacy1RIlE1hE", // storage pattern, no local instantiation
                    ] {
                        let group = image
                            .groups
                            .values()
                            .find(|g| g.names.contains(name))
                            .unwrap_or_else(|| panic!("missing {name}"));
                        assert!(group.emission.conditional, "{name}");
                        assert_eq!(
                            group.provided.contains(name),
                            class != FileClass::ReadOnly,
                            "{class:?} {name} {group:?}"
                        );
                        assert_eq!(group.emission.outside, class == FileClass::ReadOnly, "{name}");
                    }
                    // Implicit template instantiations are emitted on-use in
                    // the compiling (owned) TU even when the template header is
                    // ReadOnly.
                    let inst = "_ZN6legacy1RIcE3getEv";
                    let group = image
                        .groups
                        .values()
                        .find(|g| g.names.contains(inst))
                        .unwrap_or_else(|| panic!("missing {inst}"));
                    assert!(group.emission.conditional, "{inst}");
                    assert!(group.provided.contains(inst), "{class:?} {inst} {group:?}");
                    assert!(!group.emission.outside, "{class:?} {inst} {group:?}");
                }
                // When the compiling TU itself is ReadOnly, even an implicit
                // instantiation is outside the rebuilt world.
                let ro_tu = Declared::none().with_files(Some(slip_model::transform::Ownership {
                    owned: vec![],
                    rebuilt: vec![],
                    readonly: vec![
                        observer.main.path.clone(),
                        header.as_os_str().as_encoded_bytes().to_vec(),
                    ],
                }));
                let image = record(input, &ro_tu, &tu, Selection::default(), false, false).unwrap();
                let inst = "_ZN6legacy1RIcE3getEv";
                let group = image
                    .groups
                    .values()
                    .find(|g| g.names.contains(inst))
                    .unwrap_or_else(|| panic!("missing {inst}"));
                assert!(!group.provided.contains(inst), "ro_tu {group:?}");
                assert!(group.emission.outside, "ro_tu {group:?}");
            })
            .unwrap();
        })
        .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok);
        assert!(ran.is_some());
    }

    #[test]
    fn wp453_nested_namespace_uses_both_parent_paths() {
        // An unreferenced declaration without a definition is released.
        for (decl, accepted) in [
            ("void f(); int u() { f(); return 0; }", false),
            ("void f();", true),
            ("void f() {}", true),
        ] {
            let result = transition_rule(
                &format!("namespace old::api {{ {decl} }}"),
                &format!("namespace new_api::v2 {{ {decl} }}"),
                "old::api",
                "new_api::v2",
            );
            assert_eq!(result.reasons.is_empty(), accepted, "{result:?}");
        }
    }

    #[test]
    fn wp453_variable_class_and_c_providers() {
        for (source, ok) in [
            ("extern int variable;", true),
            ("extern int variable; int *p = &variable;", false),
            ("struct A { static const int value = 1; };", true),
            ("struct A { static const int value = 1; }; const int *p = &A::value;", false),
            ("struct A { inline static const int value = 1; };", true),
            ("inline int variable = 42;", true),
            ("struct Dynamic { virtual void f(); };", false),
            ("struct Dynamic { virtual void f(); }; void Dynamic::f() {}", true),
            ("extern \"C\" void api();", true),
            ("struct T {}; template<class U> void f(U); template<> void f<T>(T);", true),
            (
                "struct T {}; template<class U> void f(U); template<> void f<T>(T); void u() { f(T{}); }",
                false,
            ),
            ("struct T {}; template<class U> void f(U); template<> void f<T>(T) {}", true),
        ] {
            let result = transition(
                &format!("namespace legacy {{ {source} }}"),
                &format!("namespace acme {{ {source} }}"),
            );
            assert_eq!(result.reasons.is_empty(), ok, "{source}: {result:?}");
            if !ok {
                assert!(!result.pins.is_empty(), "{source}");
            }
        }
    }

    // WP-453. The first declaration is local to u, but its namespace
    // entity has a separate linkage key. Project both keys even when the
    // matching definition can only be supplied by a different command.
    #[test]
    fn wp453_block_externs_project_independently_of_the_writer() {
        for (decl, use_, def) in [
            ("extern int aa;", "aa", "int aa = 1;"),
            ("int aa();", "aa()", "int aa() { return 1; }"),
        ] {
            let writer = format!("int u() {{ {decl} return {use_}; }}");
            let instantiated = format!(
                "namespace legacy {{ template<class T> {writer} }} int v() {{ return legacy::u<int>(); }}"
            );
            let result = transition(&instantiated, &instantiated.replace("legacy", "acme"));
            assert_eq!(result.reasons.len(), 1, "{instantiated} {result:?}");
            assert!(
                result.reasons.iter().all(|s| s.contains("no definition in closed world")),
                "{instantiated} {result:?}"
            );
            for provider in ["", def] {
                let pre = format!("namespace legacy {{ {writer} {provider} }}");
                let result = transition(&pre, &pre.replace("legacy", "acme"));
                if provider.is_empty() {
                    assert_eq!(result.reasons.len(), 1, "{pre} {result:?}");
                    assert!(
                        result.reasons.iter().all(|s| s.contains("no definition in closed world")),
                        "{pre} {result:?}"
                    );
                } else {
                    assert!(result.reasons.is_empty(), "{pre} {result:?}");
                }
            }
        }
    }

    #[test]
    fn wp453_block_scoped_extern_and_constexpr_template_use_actual_linkage() {
        let lib = "namespace lib { inline void run(){ void finish(); finish(); } }
            template<class T> constexpr int width = 1; auto p = &width<int>;";
        let good = transition(
            &format!("{lib} namespace legacy {{ int value() {{ return 1; }} }}"),
            &format!("{lib} namespace acme {{ int value() {{ return 1; }} }}"),
        );
        assert!(good.reasons.is_empty(), "{good:?}");
        let before = "namespace legacy { struct Arg {}; }
            namespace lib { inline void run(){ void finish(legacy::Arg); finish({}); } }";
        let bad = transition(before, &before.replace("legacy", "acme"));
        assert!(!bad.pins.is_empty(), "{bad:?}");
        assert!(bad.reasons.iter().any(|s| s.contains("no definition")), "{bad:?}");
    }

    #[test]
    fn wp453_typedef_and_function_pointer_signature_links_to_moved_type() {
        // `call` stays while its parameter type moves. Only a reference in the
        // closed world needs the unprovided old name.
        for (use_, refused) in
            [(" int use() { legacy::call(nullptr); return 0; }", true), ("", false)]
        {
            let findings = transition(
                &format!(
                    "namespace legacy {{ struct S {{}}; using P = int (*)(S); void call(P); }}{use_}"
                ),
                &format!(
                    "namespace acme {{ struct S {{}}; using P = int (*)(S); }} namespace legacy {{ void call(acme::P); }}{use_}"
                ),
            );
            assert_eq!(!findings.pins.is_empty(), refused, "{use_} {findings:?}");
            assert_eq!(
                findings.reasons.iter().any(|r| r.contains("no definition in closed world")),
                refused,
                "{use_} {findings:?}"
            );
        }
    }

    /// WP-453 release rule on Kiln's actual records. The declaration has no
    /// visible definition (`LinkageEntity::definition`), Kiln emits it
    /// `Elsewhere(NoDefinition)` and no command ODR-uses it
    /// (`DeclFlags::USED`). Its changed name binds no object, so it moves.
    /// A call, an address or a virtual slot of an emitted vtable holds it.
    #[test]
    fn wp453_unreferenced_owned_declaration_is_released() {
        for source in [
            "void call(int);",
            "extern int value;",
            "struct H { static int member; };",
            "struct H { void call(); };",
            "struct H { H(); ~H(); };",
        ] {
            let before = format!("namespace legacy {{ {source} }}");
            let found = transition(&before, &before.replace("legacy", "acme"));
            assert!(found.reasons.is_empty(), "{source} {found:?}");
        }
        for source in [
            "void call(int); int u() { call(1); return 0; }",
            "void call(int); auto p = &call;",
            "extern int value; int *p = &value;",
            "struct H { static int member; }; int *p = &H::member;",
            "struct H { void call(); }; void u(H h) { h.call(); }",
            "struct H { H(); }; void u() { H h; }",
            "struct H { virtual void call(); virtual void key(); }; void H::key() {}",
        ] {
            let before = format!("namespace legacy {{ {source} }}");
            let found = transition(&before, &before.replace("legacy", "acme"));
            assert!(
                found.reasons.iter().any(|r| r.contains("no definition in closed world")),
                "{source} {found:?}"
            );
            assert!(!found.pins.is_empty(), "{source} {found:?}");
        }
    }

    /// Kiln WP-5336 guarantees the keys even when these three occurrence
    /// tables are partial. Exercise the actual index and erase every site.
    #[test]
    fn wp453_occurrence_diagnostics_never_select_abi_pins_or_verdicts() {
        for (cause, source) in [
            (
                SiteCause::ConversionTemplate,
                "struct X { template<class T> operator T(); };
                template<class T> X::operator T() { return T{}; }
                template<> X::operator a::S() { return {}; }",
            ),
            (
                SiteCause::SpecializationResult,
                "template<class T> T mk() { return T{}; }
                template<> a::S mk<a::S>() { return {}; }",
            ),
            (
                SiteCause::MacroExpansion,
                "#define DECLARE void first(a::S); void second(a::S);\nDECLARE",
            ),
        ] {
            let root = case_scratch::Scratch::in_test_root_or_temp("wp453-sites")
                .unwrap()
                .canonicalized()
                .unwrap();
            let file = root.join("test.cpp");
            std::fs::write(&file, format!("namespace a {{ struct S {{}}; }}\n{source}\n")).unwrap();
            let observer = observer(&root);
            let mut options = ParseOptions::default();
            options.written = true;
            options.linkage = true;
            options.pp_record = true;
            let (shard, ran) =
                parse_observer_with(&observer, Phase::Map, 0, options, move |unit| {
                    crate::map::with_input(unit, &|p| p.to_vec(), |input| {
                        let movement = DeclIdentityMove::new(
                            input.ast,
                            input.sm,
                            NamespaceRename { from: &["a"], to: &["b"] },
                            &[],
                            &[],
                        )
                        .unwrap();
                        let mut tu = unit.linkage_names(Some(&movement)).unwrap();
                        let key = tu
                            .entities
                            .iter()
                            .find(|e| e.qualified_name.as_ref() == "a::S")
                            .unwrap()
                            .key
                            .clone()
                            .unwrap();
                        let pin = Digest([3; 32]);
                        let subjects = Subjects::from([(key, BTreeSet::from([pin]))]);
                        let capture = |tu: &TuLinkage| {
                            let pre = record(
                                input,
                                &Declared::none(),
                                tu,
                                Selection { subjects: subjects.clone(), ..Selection::default() },
                                true,
                                false,
                            )
                            .unwrap();
                            let mut post = pre.clone();
                            let mut hit = false;
                            for row in
                                post.groups.values_mut().filter(|r| r.subjects.contains(&pin))
                            {
                                row.names = BTreeSet::from(["different".into()]);
                                hit = true;
                            }
                            assert!(hit, "no dependency for {cause:?}");
                            let mut ledger = Ledger::default();
                            ledger.observe(pre, post);
                            ledger.finish()
                        };
                        let original = capture(&tu);
                        for e in &mut tu.entities {
                            for sym in e.symbols.as_mut().unwrap() {
                                for dep in sym.attribution.iter_mut().flatten() {
                                    dep.occurrences = std::sync::Arc::from([]);
                                    dep.sites = DependencySites::Incomplete(cause);
                                }
                            }
                        }
                        assert_eq!(original.pins, BTreeSet::from([pin]));
                        assert_eq!(original, capture(&tu));
                    })
                })
                .unwrap();
            assert_eq!(shard.outcome.status, Status::Ok);
            ran.unwrap().unwrap();
        }
    }
}
