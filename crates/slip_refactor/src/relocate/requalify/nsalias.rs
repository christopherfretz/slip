//! U3 (design 09 §7): the owned namespace aliases whose target the image names
//! under `--to`, read from the fold's decision ([`AliasMoves`]). Such an alias
//! denotes the movers' view in the rows' walks, and its target's claim carries the
//! decision's subjects: an image that refutes the respelling turns the alias back.

use std::collections::HashMap;

use slip_kiln::Unit;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::ast::ids::DeclId;
use slip_kiln::kiln::ast::types::TypeNames;
use slip_model::Digest;
use slip_model::migrate::{AliasMoves, BASIS_EXT_ALIASES, BasisLookup, BasisPartLoader};
use slip_model::transform::FileClass;

use crate::relocate::survey_directives::alias_span_offsets;
use crate::relocate::{FileCache, NsCache, is_synthetic_or_invalid};

/// An alias at the movers' view.
#[derive(Clone, Debug)]
pub(in crate::relocate) struct MovedAlias {
    /// The namespace its target is respelled toward.
    pub(super) view: DeclId,
    /// The moving units that hold it there.
    pub(super) subjects: Vec<(Digest, String)>,
}

/// Each alias at the movers' view.
pub(in crate::relocate) type MovedAliases = HashMap<DeclId, MovedAlias>;

/// The aliases of `unit` at the movers' view.
///
/// # Errors
///
/// A basis part that fails to load, or an extension row that does not decode.
pub(super) fn moved_aliases<L: BasisPartLoader>(
    unit: &Unit<'_>,
    basis: &mut BasisLookup<'_, L>,
    file_cache: &mut FileCache<'_>,
    ns_cache: &mut NsCache<'_>,
) -> Result<MovedAliases, String> {
    let ast = unit.ast();
    let sm = unit.sm();
    let mut out = MovedAliases::new();
    let mut by_file: HashMap<Vec<u8>, Option<AliasMoves>> = HashMap::new();
    // The guards are for safety: the survey writes a row only for an owned alias of a
    // namespace under `--from`, and the row is found by its file and offset.
    for d in ast.decls.ids() {
        let node = ast.decls.get(d);
        if node.kind() != DeclKind::NamespaceAlias || is_synthetic_or_invalid(ast, d) {
            continue;
        }
        let nominee = ast.resolve_alias(d);
        if ast.decls.get(nominee).kind() != DeclKind::Namespace
            || !ns_cache.under_from(ast, nominee)
        {
            continue;
        }
        let Some((path, FileClass::Owned)) = file_cache.expansion_file(sm, node.loc()) else {
            continue;
        };
        if !by_file.contains_key(&path) {
            let moves = basis
                .file_extension(&path, BASIS_EXT_ALIASES)?
                .map(|bytes| AliasMoves::from_bytes(&bytes))
                .transpose()
                .map_err(|e| format!("basis extension 24 of a file: {e}"))?;
            by_file.insert(path.clone(), moves);
        }
        let mut name = String::new();
        ast.write_decl_name(d, false, &mut name);
        let (lo, _) = alias_span_offsets(ast, sm, d, name.len() as u64);
        if let Some(subjects) = by_file[&path].as_ref().and_then(|moves| moves.at(lo)) {
            let view = ast.primary_context(nominee);
            out.insert(d, MovedAlias { view, subjects: subjects.to_vec() });
        }
    }
    Ok(out)
}
