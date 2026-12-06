//! A retained declarator query over whole opening renames and added directives (WP-328).

use slip_kiln::Unit;
use slip_kiln::kiln::ast::written_refs::RefRole;
use slip_kiln::kiln::requal::{AddedUsingDirective, RequalReason, RequalSession};
use slip_model::migrate::MigrateRule;

use super::rows::{Proposal, Row};
use super::udir::{AfterImage, UdirEdit};
use super::world::World;

/// Sets up the exact whole-opening projection for a retained declarator query.
/// Wraps and directive or alias replacements require a richer projection.
pub(super) fn session<'u>(
    unit: &'u Unit<'u>,
    rule: &MigrateRule,
    world: &World<'u>,
    rows: &[Row],
    after_image: &AfterImage,
) -> Option<Result<RequalSession<'u, 'static>, RequalReason>> {
    let ([_], [new_root]) = (rule.from.as_slice(), rule.to.as_slice()) else { return None };
    let openings = world.retained_openings()?;
    let ast = unit.ast();
    let sm = unit.sm();
    let pp = unit.pp_record()?;
    if rows.iter().any(|row| {
        matches!(row.proposal, Proposal::Reroot | Proposal::Spell { .. })
            && ast.written_refs.get(row.terminal).role == RefRole::NamespaceAlias
    }) {
        return None;
    }
    let new_root = ast.symbols().intern(std::str::from_utf8(new_root).ok()?);
    let mut additions = Vec::new();
    for (&decl, applied) in after_image {
        let UdirEdit::Pair { file, at, path, .. } = &applied.edit else { return None };
        let site = ast.decl_extents.get(decl)?.semi()?.hi;
        if !sm.offset_of(site).is_some_and(|(f, offset)| f == *file && u64::from(offset) == *at) {
            return Some(Err(RequalReason::DirectiveSite));
        }
        additions.push((
            decl,
            AddedUsingDirective { at: site, written: path, rooted: true, target: path },
        ));
    }
    // Same insertion order as `claims::write_directive_edits` at one position.
    additions.sort_unstable_by_key(|(decl, _)| *decl);
    let additions: Vec<_> = additions.into_iter().map(|(_, directive)| directive).collect();
    Some(RequalSession::with_retained_openings(ast, sm, pp, &openings, new_root, &additions))
}
