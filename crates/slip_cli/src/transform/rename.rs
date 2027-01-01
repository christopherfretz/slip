//! `slip rename` (`spec/exec.md` §8.11, `spec/edits.md` §10.1): the whole
//! run of a native rename. `map`'s steps with a rename request, reduce,
//! `check`'s steps, then, when `--write` or `--patch` was given and the
//! result's state permits it, what `apply` does; one transform run record
//! for all of it. Work package WP-076.

use std::io::Write;
use std::os::unix::ffi::OsStrExt;

use slip_exec::progress;
use slip_exec::store::{Access, Object};
use slip_model::editset::SetState;
use slip_model::transform_run::StepName;
use slip_verify::conclude::Allow;

use super::apply::{self, Applied, apply_result, refused_name};
use super::batch;
use super::check::{CheckInput, check, status_with};
use super::lines::edit_set_summary;
use super::map::{MapInput, map, request_of_input, start};
use super::reduce::{line_sets, publish_batch, reduce_round};
use super::report::{Details, details};
use super::run_record::{Clock, Record, begin_write, install_signals, interrupted};
use super::store::PreImage;
use super::unjudged::{self, Places};
use super::{CommandError, failure};
use crate::args::{ApplyAction, RenameArgs};
use crate::commands::{self, Failure, open_store};

/// `slip rename` (§10.1, §10.5). It says on standard error which step it is in
/// (`spec/landed/migrate/WP-1009.md` §6).
pub(crate) fn main(
    a: &RenameArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> commands::Result<u8> {
    let run = progress::Run::start(progress::To { quiet: a.quiet, ..Default::default() });
    let result = run_steps(a, out, err);
    run.finish(result.as_ref().ok().copied());
    result
}

#[allow(
    clippy::too_many_lines,
    reason = "one sequence of steps over a dozen locals: map, reduce, check, write, the lines"
)]
fn run_steps(a: &RenameArgs, out: &mut dyn Write, err: &mut dyn Write) -> commands::Result<u8> {
    let (request, numbers) = request_of_input(&a.target, &a.options)?;
    let lines = request.lines();
    let relative_to = match &a.options.relative_to {
        None => None,
        Some(d) => Some(
            // The real path spelled as on disk (`spec/edits.md` §2.1), as
            // the edit set's and overlay's paths are.
            slip_spelling::real_path(d)
                .map_err(|e| Failure::Input(format!("{}: {}", d.display(), e.detail())))?
                .as_os_str()
                .as_bytes()
                .to_vec(),
        ),
    };
    let mut record = Record::new();
    let store = open_store(&a.run.store, Access::Exclusive)?;
    let published = install_signals(&store, apply::remove_patch_tmp);
    if let Some(ApplyAction::Patch(file)) = &a.output {
        for p in apply::patch_leftovers(file) {
            let _ = writeln!(
                err,
                "slip: {}: the temporary of a patch by another run (killed, or still running); \
                 not removed",
                p.display()
            );
        }
    }
    progress::begin_uncounted("database", "entries");
    let s = start(&store, &a.source, &a.run, &request, &mut record, out, err)?;
    progress::count(s.plan.observers.len() + s.plan.excluded.len());
    let tokens = commands::token_pool(a.run.jobs);
    let options = commands::pool_options(&a.run, tokens.jobs(), err);
    let worker = commands::worker_command(&a.run)?;

    // §8.4 (WP-947): the plan is every build there is and all of it runs,
    // so what no observer compiles no build compiles. It is listed, and
    // does not need `--allow-residue`.
    let every_build = !a.options.strict_residue
        && crate::skipped_includes::runs_every_compile(&s.plan, s.selected.len());

    // Everything from the map phase on publishes the record, whatever
    // happens (§10.6).
    let run = (|| -> Result<_, CommandError> {
        let input = MapInput {
            store: &store,
            plan_id: s.plan_id,
            plan: &s.plan,
            selected: &s.selected,
            transform_id: s.transform_id,
            transform: &request,
            round: s.round,
            pool: &options,
            worker: &worker,
            tokens: &tokens,
        };
        map(&input, &mut record.steps, out, err)?;
        if interrupted() {
            return Err(CommandError::Interrupted);
        }
        progress::begin("reduce", s.selected.len(), "readers");
        let clock = Clock::start(StepName::Reduce);
        let mut held = Vec::new();
        while held.len() < tokens.jobs() {
            match tokens.try_acquire() {
                Some(t) => held.push(t),
                None => break,
            }
        }
        let threads = held.len().max(1);
        let (plan, round, named) = (&s.plan, s.round, (s.transform_id, &request));
        // WP-1005: of a batch, the set of each rename, then the one set.
        let mut sets = Vec::new();
        let reduced = if numbers.is_empty() {
            reduce_round(&store, s.plan_id, plan, round, &s.selected, named, threads)
        } else {
            line_sets(&store, s.plan_id, plan, round, &s.selected, named, threads).and_then(|of| {
                sets = of;
                publish_batch(&store, &sets, &request)
            })
        };
        drop(held);
        let mut reduced = reduced?;
        let places = if every_build {
            let read =
                |(i, line)| Places::read(&store, &s.plan_id, plan, round, &s.selected, line, i);
            let places = lines.iter().enumerate().map(read).collect::<Result<Vec<_>, _>>()?;
            // §8.4 (WP-962): a place no build compiles is edited only when
            // asked for.
            if !a.options.write_unjudged {
            } else if numbers.is_empty() {
                if let Some(set) = places[0].unjudged(&reduced.1, &request) {
                    reduced = unjudged::publish(&store, set, &request)?;
                }
            } else if reduced.1.state == SetState::Accepted
                && let Some(with) = batch::unjudged(&places, &lines, &sets)
            {
                sets = with;
                reduced = publish_batch(&store, &sets, &request)?;
            }
            Some(places)
        } else {
            None
        };
        let (set_id, set, declared) = reduced;
        record.steps.push(clock.end(None));
        record.edits = Some(set_id);
        record.declared = declared.as_ref().map(|d| d.0);
        edit_set_summary(
            set_id,
            &set,
            declared.as_ref().map(|(id, d)| (*id, d)),
            request.indivisible,
            out,
        );
        debug_assert!(set.state == SetState::Refused || declared.is_some());
        let input = CheckInput {
            store: &store,
            plan_id: s.plan_id,
            plan: &s.plan,
            round: s.round,
            selected: &s.selected,
            partial: s.selected.len() < s.plan.observers.len(),
            transform_id: s.transform_id,
            transform: &request,
            set_id,
            set: &set,
            declared,
            options: &a.options,
            places: places.as_deref(),
            report: a.report.as_deref(),
            findings: a.findings,
            locate: a.locate,
            pool: &options,
            worker: &worker,
            tokens: &tokens,
        };
        let checked = check(&input, &mut record, out, err)?;
        let listed = every_build && unjudged::only_uncompiled(&checked.result, &set);
        // Before anything is written: it reads the places left.
        let told = if numbers.is_empty() || interrupted() {
            None
        } else {
            let run = batch::Run {
                store: &store,
                plan_id: &s.plan_id,
                plan,
                round,
                selected: &s.selected,
                transform: &request,
                numbers: &numbers,
                sets: &sets,
                set: &set,
                residue: &checked.result.residue,
                scanned: checked.scanned,
                report: checked.report.as_ref(),
            };
            Some(batch::Lines::of(&run)?)
        };
        let before = PreImage::of(&set);
        let applied = match &a.output {
            Some(action) if begin_write() => {
                progress::begin("write", set.edits.len(), "edits");
                let clock = Clock::start(StepName::Write);
                let allow = Allow {
                    residue: a.options.allow_residue || listed,
                    errors: a.options.allow_errors,
                    partial: a.options.allow_partial,
                };
                let applied = apply_result(
                    &store,
                    checked.result_id,
                    action,
                    a.options.relative_to.as_deref(),
                    allow,
                    out,
                )?;
                record.steps.push(clock.end(None));
                Some((action, applied))
            }
            _ => None,
        };
        // §8.6: the candidate changes no state and not the status.
        if let Some(file) = &a.candidate_patch
            && !interrupted()
        {
            let relative_to = a.options.relative_to.as_deref();
            apply::write_candidate(&store, checked.result_id, file, relative_to, out, err);
        }
        Ok((set_id, set, checked, before, applied, listed, told))
    })();
    let published_record = record.publish(&store, s.plan_id, s.round, s.transform_id);
    drop(published);
    let (set_id, set, checked, before, applied, listed, told) = run.map_err(failure)?;
    published_record.map_err(failure)?;
    if interrupted() {
        return Err(Failure::Interrupted);
    }

    let wrote = match &applied {
        None => a.output.is_none(),
        Some((_, Applied::Written(_) | Applied::Patch(_))) => true,
        Some((action, Applied::NotPermitted(state))) => {
            let asked = if **action == ApplyAction::Write { "--write" } else { "--patch" };
            let allow = Allow {
                residue: a.options.allow_residue || listed,
                errors: a.options.allow_errors,
                partial: a.options.allow_partial,
            };
            let _ = writeln!(
                err,
                "{}",
                super::report::not_permitted_message(
                    checked.result_id,
                    *state,
                    asked,
                    &checked.result,
                    checked.report.as_ref(),
                    0,
                    allow,
                )
            );
            false
        }
        Some((_, Applied::Refused(r))) => {
            let (name, _) = refused_name(r);
            let _ = write!(err, "slip: refused {name}: ");
            let _ = err.write_all(&apply::refused_detail(r));
            let _ = writeln!(err, "; nothing was written");
            false
        }
    };
    details(
        &Details {
            store: &store,
            plan: &s.plan,
            set: &set,
            set_record: &store.object_path(Object::EditSet, &set_id),
            files: &before,
            declared: checked.declared.as_ref(),
            result: &checked.result,
            result_record: &store.object_path(Object::Result, &checked.result_id),
            overlay: checked.overlay.as_ref(),
            report: checked.report.as_ref(),
            report_file: a.report.as_deref(),
            relative_to: relative_to.as_deref(),
            listed: every_build || told.is_some(),
            scanned: checked.scanned,
        },
        out,
    );
    if let Some(told) = &told {
        told.write(relative_to.as_deref(), out);
    }
    // The plan's exclusions are its lines' (`plan`), not the result's.
    Ok(status_with(&checked.result, &set, wrote, listed))
}
