//! Map-phase claim writer connecting [`super::RequalifyEngine`] to
//! [`crate::relocate::MigrateClaimBuilder`] (`WP-195.md` deliverable 7).

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};

use slip_digest::query::Keys;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::written_refs::{REF_BUILTIN, REF_DEPENDENT, REF_UNRESOLVED};
use slip_kiln::kiln::source::FileId;
use slip_kiln::written;
use slip_model::FileRef;
use slip_model::migrate::{BasisLookup, BasisPartLoader, MigrateRule};
use slip_model::transform::Ownership;

use crate::relocate::MigrateClaimBuilder;

use super::{
    AliasSource, CaptureSource, Decision, DependentRefInput, DirectiveSource, RequalifyEngine,
    ResolvedRefInput,
};

/// Deterministic `m4.r1a.*` counters emitted by [`plan_requalify`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RequalifyCounters {
    pub references_examined: u64,
    pub dependents_examined: u64,
    pub keeps_written: u64,
    pub edits_written: u64,
    pub refusals_written: u64,
    /// Rows of the unit's written-reference table that reached no decision
    /// (WP-195 fix round 2, ruling 0): a row neither decided, nor a duplicate
    /// of a decided row, nor a namespace component of a decided row's
    /// qualifier. Always 0; a non-zero value is a defect.
    pub defaults_reached: u64,
}

/// Process-wide sum of [`RequalifyCounters::defaults_reached`] over every
/// [`plan_requalify`] call (WP-195 fix round 2, ruling 0): the property test
/// over the index cases and the review probes reads it and requires 0.
static DEFAULTS_REACHED: AtomicU64 = AtomicU64::new(0);

/// The process-wide count of rows that reached no decision (see
/// [`RequalifyCounters::defaults_reached`]).
#[must_use]
pub fn defaults_reached_total() -> u64 {
    DEFAULTS_REACHED.load(Ordering::Relaxed)
}

/// Runs [`RequalifyEngine`] over every written reference and dependent name
/// of `unit`, appending `replace`, `keep`, and `refuse` claims (with pin sets)
/// and `m4.r1a.*` counters to `builder`.
///
/// Every row of the unit's table is accounted for (ruling 0): decided
/// itself, a duplicate of a decided row, or a namespace component of a
/// decided row's qualifier. A row left over is counted in
/// `m4.r1a.defaults_reached`.
///
/// # Errors
///
/// Returns `Err` if the rule is invalid, `unit` lacks written-reference tables,
/// a basis part fails to load, or a claim references a file absent from `files`.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub fn plan_requalify<L: BasisPartLoader>(
    unit: &Unit<'_>,
    rule: &MigrateRule,
    ownership: &Ownership,
    keys: &mut Keys<'_>,
    basis: &mut BasisLookup<'_, L>,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    subject_path: &dyn Fn(FileId) -> Vec<u8>,
    capture: &mut dyn CaptureSource,
    directives: &mut dyn DirectiveSource,
    aliases: &mut dyn AliasSource,
    builder: &mut MigrateClaimBuilder,
) -> Result<RequalifyCounters, String> {
    let mut engine = RequalifyEngine::new(
        unit,
        rule,
        ownership,
        keys,
        basis,
        subject_path,
        capture,
        directives,
        aliases,
    )?;

    let mut counters = RequalifyCounters::default();
    let table = &unit.ast().written_refs;
    // Accounting (ruling 0): 0 = not reached, 1 = decided, 2 = covered as a
    // namespace component of a decided row.
    let mut state: Vec<u8> = vec![0; table.len()];
    // `(role, lo, hi, entity)` of every decided row: Kiln repeats a row for
    // one written name in a few forms (`all_written_refs` keeps the first).
    let mut decided_keys: HashSet<(written::Role, u32, u32, Option<u32>)> = HashSet::new();
    let key_of = |id: slip_kiln::kiln::ast::written_refs::WrittenRefId| {
        let e = table.get(id);
        (
            e.role,
            e.range.lo.to_raw(),
            e.range.hi.to_raw(),
            e.entity.map(slip_kiln::kiln::ast::ids::DeclId::index),
        )
    };

    // 1. Resolved written references (every role; WP-176's `all_written_refs`).
    for r in written::all_written_refs(unit) {
        let input = ResolvedRefInput {
            id: r.id,
            role: r.role,
            name: r.name,
            first: r.first,
            referent: r.referent,
            found: r.found,
            enclosing: r.enclosing,
            global: r.global,
            how: r.how,
            using_directive: r.using_directive,
            found_in: r.found_in,
            using_shadow: r.using_shadow,
        };
        let decision = engine.decide_resolved(&input)?;
        if !matches!(decision, Decision::Component) {
            counters.references_examined += 1;
            state[r.id.index()] = 1;
            decided_keys.insert(key_of(r.id));
            for q in engine.qualifier_components(r.id) {
                if state[q.index()] == 0 {
                    state[q.index()] = 2;
                }
            }
        }
        emit_decision(decision, builder, files, &mut counters)?;
    }

    // 2. Dependent written names (with definition-context found sets, Kiln
    //    §18.12), built-in operator candidates, and unresolved / entity-less
    //    entries (SF3: never silently drop).
    let mut seen_dep = HashSet::new();
    for (id, e) in table.iter() {
        let is_unresolved = e.flags & REF_UNRESOLVED != 0;
        let builtin = e.flags & REF_BUILTIN != 0;
        if e.entity.is_some() && !is_unresolved && !builtin {
            continue;
        }
        let unresolved = !builtin && (is_unresolved || (e.flags & REF_DEPENDENT == 0));
        if !seen_dep.insert((e.role, e.range.lo.to_raw(), e.range.hi.to_raw(), unresolved)) {
            continue;
        }
        let input = DependentRefInput {
            id,
            role: e.role,
            name: e.range,
            enclosing: e.enclosing,
            unresolved,
            builtin,
            found_at_def: table.found_at_definition(id),
        };
        let decision = engine.decide_dependent(&input)?;
        counters.references_examined += 1;
        if !unresolved && !builtin {
            counters.dependents_examined += 1;
        }
        state[id.index()] = 1;
        decided_keys.insert(key_of(id));
        for q in engine.qualifier_components(id) {
            if state[q.index()] == 0 {
                state[q.index()] = 2;
            }
        }
        emit_decision(decision, builder, files, &mut counters)?;
    }

    // 3. Ruling 0: every row is accounted for.
    for (id, _) in table.iter() {
        if state[id.index()] == 0 && !decided_keys.contains(&key_of(id)) {
            counters.defaults_reached += 1;
        }
    }
    DEFAULTS_REACHED.fetch_add(counters.defaults_reached, Ordering::Relaxed);

    builder.add_counter("m4.r1a.references_examined", counters.references_examined);
    builder.add_counter("m4.r1a.dependents_examined", counters.dependents_examined);
    builder.add_counter("m4.r1a.keeps_written", counters.keeps_written);
    builder.add_counter("m4.r1a.edits_written", counters.edits_written);
    builder.add_counter("m4.r1a.refusals_written", counters.refusals_written);
    builder.add_counter("m4.r1a.defaults_reached", counters.defaults_reached);

    Ok(counters)
}

fn emit_decision(
    decision: Decision,
    builder: &mut MigrateClaimBuilder,
    files: &dyn Fn(FileId) -> Option<FileRef>,
    counters: &mut RequalifyCounters,
) -> Result<(), String> {
    match decision {
        Decision::Component => {}
        Decision::Keep { vote, macro_keeps } => {
            if let Some(k) = vote {
                match k.accepts {
                    Some(piece) => builder.push_keep_accepting(
                        k.file,
                        k.lo,
                        k.hi,
                        k.tier,
                        k.macro_site,
                        piece,
                        files,
                    )?,
                    None => builder.push_keep(k.file, k.lo, k.hi, k.tier, k.macro_site, files)?,
                }
                counters.keeps_written += 1;
            }
            for mk in macro_keeps {
                builder.push_keep(mk.file, mk.lo, mk.hi, mk.tier, mk.macro_site, files)?;
                counters.keeps_written += 1;
            }
        }
        Decision::Replace(rep) => {
            let mut subj_keys = Vec::with_capacity(rep.subjects.len());
            for (k, disp) in rep.subjects {
                builder.ensure_subject(k, disp);
                subj_keys.push(k);
            }
            subj_keys.sort();
            subj_keys.dedup();
            builder.push_replace(
                rep.file,
                rep.lo,
                rep.hi,
                vec![rep.piece],
                subj_keys,
                rep.tier,
                rep.macro_site,
                files,
            )?;
            counters.edits_written += 1;
        }
        Decision::Refuse(refuse) => {
            let mut subj_keys = Vec::with_capacity(refuse.subjects.len());
            for (k, disp) in refuse.subjects {
                builder.ensure_subject(k, disp);
                subj_keys.push(k);
            }
            let mut pin_keys = Vec::with_capacity(refuse.pins.len());
            for (k, disp) in refuse.pins {
                builder.ensure_subject(k, disp);
                pin_keys.push(k);
            }
            subj_keys.extend(pin_keys.iter().copied());
            subj_keys.sort();
            subj_keys.dedup();
            pin_keys.sort();
            pin_keys.dedup();
            builder.push_refuse(
                refuse.file,
                refuse.lo,
                refuse.hi,
                refuse.reason,
                subj_keys,
                pin_keys,
                refuse.tier,
                refuse.macro_site,
                files,
            )?;
            counters.refusals_written += 1;
        }
    }
    Ok(())
}
