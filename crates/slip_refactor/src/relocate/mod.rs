//! Raw fact writers for namespace migration (`spec/migrate.md` §2–§3,
//! work package WP-175).
//!
//! Each writer computes a pure function of one translation unit and the run's
//! [`MigrateRule`] and [`Ownership`]. Nothing here reads a stay set, a policy,
//! a basis, or another observer, and nothing here writes edit claims.

mod defined;
mod existing;
mod members;
mod ownership;
mod primaries;

use std::collections::{BTreeMap, HashMap};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::decl::{DeclFlags, DeclKind};
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::kiln::pp::{Conditional, IncOutcome};
use slip_kiln::kiln::source::{FileId, Loc, SourceManager};
use slip_model::Digest;
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{FactBlob, FactRow, Facts, MigrateRule};
use slip_model::transform::{Ownership, is_file_path};

/// Sink for publishing content-addressed [`FactBlob`]s.
///
/// [`publish_facts`] queries [`BlobSink::has_blob`] first and never calls
/// [`BlobSink::put_blob`] when a blob with that content digest is already
/// present (`WP-175` decision 2).
pub trait BlobSink {
    /// Returns `true` iff a blob with content digest `id` is already stored.
    fn has_blob(&self, id: &Digest) -> Result<bool, String>;
    /// Writes `bytes` under content digest `id`.
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String>;
}

impl BlobSink for BTreeMap<Digest, Vec<u8>> {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.contains_key(id))
    }

    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.insert(*id, bytes.to_vec());
        Ok(())
    }
}

/// All raw facts extracted from one translation unit.
#[derive(Clone, Debug)]
pub struct ObserverFacts {
    pub rule: MigrateRule,
    /// `true` iff preprocessing completed without error.
    pub pp_complete: bool,
    /// Per-file [`FactBlob`]s keyed by their content digest `BLAKE3(bytes)`.
    pub blobs: BTreeMap<Digest, (FactBlob, Vec<u8>)>,
}

/// Extracts all six raw facts (`ownership`, `defined`, `members`, `primaries`,
/// `existing`, and the observer fact) from one parsed translation unit.
///
/// Pure function of `(unit, rule, ownership)`: takes no stay set, policy,
/// basis or other observer (`WP-175` decision 1).
///
/// # Errors
///
/// Returns `Err` if `rule` is invalid or if the unit was not parsed with
/// declaration extents (`ParseOptions::written`).
pub fn extract_facts(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Result<ObserverFacts, String> {
    rule.validate().map_err(|e| format!("invalid migrate rule: {e}"))?;
    if !unit.ast().decl_extents.is_on() {
        return Err("extract_facts requires a unit parsed with ParseOptions::written".to_owned());
    }

    let input = slip_digest::Input { ast: unit.ast(), sm: unit.sm(), subject_path };
    let mut keys = Keys::new(&input);

    // Collect pre-image entity metadata (key -> (KeyKind, namespace_path)) once.
    let entity_meta = collect_entity_meta(unit.ast(), &mut keys);

    let own_rows = ownership::collect(unit, &input, rule, ownership, &entity_meta, subject_path)?;
    let def_rows = defined::collect(unit, rule, &mut keys, subject_path);
    let mem_rows = members::collect(unit, rule, ownership, &mut keys, subject_path);
    let pri_rows = primaries::collect(unit, rule, &mut keys, subject_path);
    let ex_rows = existing::collect(unit, rule, &mut keys, subject_path);

    // Group rows by canonical file path.
    let mut by_file: BTreeMap<Vec<u8>, Vec<FactRow>> = BTreeMap::new();
    for (file, fact) in own_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in def_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in mem_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in pri_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }
    for (file, fact) in ex_rows {
        by_file.entry(file).or_default().push(fact.into_row());
    }

    let mut blobs: BTreeMap<Digest, (FactBlob, Vec<u8>)> = BTreeMap::new();
    for (file, mut rows) in by_file {
        if rows.is_empty() || !is_file_path(&file) {
            continue;
        }
        rows.sort_by_key(|r| r.kind);
        let blob = FactBlob::new(file, rows);
        blob.validate().map_err(|e| format!("internal invalid FactBlob: {e}"))?;
        let bytes = blob.to_bytes();
        let id = content_digest(&bytes);
        blobs.insert(id, (blob, bytes));
    }

    let pp_complete = is_pp_complete(unit);
    Ok(ObserverFacts { rule: rule.clone(), pp_complete, blobs })
}

/// Publishes each distinct [`FactBlob`] of `facts` to `sink`, skipping any
/// blob already present (`WP-175` decision 2), and returns the shard's
/// section 40 [`Facts`] payload.
pub fn publish_facts(facts: &ObserverFacts, sink: &mut dyn BlobSink) -> Result<Facts, String> {
    let mut blob_ids = Vec::with_capacity(facts.blobs.len());
    for (id, (_, bytes)) in &facts.blobs {
        debug_assert_eq!(content_digest(bytes), *id);
        if !sink.has_blob(id)? {
            sink.put_blob(id, bytes)?;
        }
        blob_ids.push(*id);
    }
    Ok(Facts { rule: facts.rule.clone(), pp_complete: facts.pp_complete, blobs: blob_ids })
}

/// Whether preprocessing of `unit` completed cleanly.
fn is_pp_complete(unit: &Unit<'_>) -> bool {
    if unit.errors() > 0 {
        return false;
    }
    if let Some(pp) = unit.pp_record() {
        if pp.conds().iter().any(Conditional::is_unterminated) {
            return false;
        }
        if pp.incs().iter().any(|inc| {
            matches!(
                inc.outcome,
                IncOutcome::NotFound | IncOutcome::DepthLimit | IncOutcome::Malformed
            )
        }) {
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------------------
// Shared AST helpers

pub(super) struct EntityMeta {
    pub kind: KeyKind,
    pub namespace_path: Vec<Vec<u8>>,
}

fn collect_entity_meta(ast: &Ast, keys: &mut Keys<'_>) -> HashMap<Digest, EntityMeta> {
    let mut out = HashMap::new();
    for d in ast.decls.ids() {
        let e = keys.entity(d);
        if let Ok(key) = keys.key(e) {
            let id = key.id();
            out.entry(id).or_insert_with(|| {
                let ns = enclosing_namespace_path(ast, e).unwrap_or_default();
                EntityMeta { kind: key.kind, namespace_path: ns }
            });
        }
    }
    out
}

/// Returns the canonical namespace path enclosing `d` (outermost first), or
/// `None` if `d` is inside an anonymous namespace. For a `Namespace` decl
/// itself, returns its own full namespace path (including its name).
pub(super) fn enclosing_namespace_path(ast: &Ast, d: DeclId) -> Option<Vec<Vec<u8>>> {
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let mut cur = Some(d);
    for _ in 0..256 {
        let Some(x) = cur else { break };
        let node = ast.decls.get(x);
        match node.kind() {
            DeclKind::TranslationUnit => break,
            DeclKind::Namespace => {
                if ast.decls.namespace(x).is_some_and(|ns| ns.flags & 2 != 0) {
                    return None;
                }
                let name = node.name();
                if name.is_empty() {
                    return None;
                }
                let mut s = String::new();
                ast.write_decl_name(x, false, &mut s);
                if s.is_empty() {
                    return None;
                }
                parts.push(s.into_bytes());
            }
            _ => {}
        }
        cur = node.ctx();
    }
    parts.reverse();
    Some(parts)
}

/// Returns the enclosing namespace path of `d` even when `d` is inside an
/// anonymous namespace (used for `existing` local entities under `--to`).
pub(super) fn enclosing_named_namespace_prefix(ast: &Ast, d: DeclId) -> Vec<Vec<u8>> {
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let mut cur = Some(d);
    for _ in 0..256 {
        let Some(x) = cur else { break };
        let node = ast.decls.get(x);
        match node.kind() {
            DeclKind::TranslationUnit => break,
            DeclKind::Namespace => {
                let is_anon = ast.decls.namespace(x).is_some_and(|ns| ns.flags & 2 != 0);
                if !is_anon && !node.name().is_empty() {
                    let mut s = String::new();
                    ast.write_decl_name(x, false, &mut s);
                    if !s.is_empty() {
                        parts.push(s.into_bytes());
                    }
                }
            }
            _ => {}
        }
        cur = node.ctx();
    }
    parts.reverse();
    parts
}

/// Canonical file path of `loc` (expansion location), or `None` if not a file.
pub(super) fn file_path_of_loc(
    sm: &SourceManager,
    loc: Loc,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
) -> Option<Vec<u8>> {
    if !loc.is_valid() {
        return None;
    }
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    let (file, _) = sm.offset_of(exp)?;
    let path = subject_path(file);
    is_file_path(&path).then_some(path)
}

/// True if `d` is an implicit or invalid declaration that should be skipped.
pub(super) fn is_synthetic_or_invalid(ast: &Ast, d: DeclId) -> bool {
    let n = ast.decls.get(d);
    n.has(DeclFlags::IMPLICIT) || n.has(DeclFlags::INVALID)
}
