//! Read-only replay of the two strict unit streams bound to a verify run.
//! Reuse the job's object readers and the digest's own second writing.
//! Never start a job, publish a plan file, or initialise a store.

use std::fmt::Write as _;
use std::io::Write;

use slip_digest::map::with_input;
use slip_digest::trace::{self, Field, Fields, Trace};
use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles, SkippedIncludePolicy};
use slip_exec::store::Store;
use slip_exec::worker::{Post, PostImage};
use slip_model::declared::{Declared, ExistingOpening};
use slip_model::text_escape::escape;
use slip_model::{Digest, FileRef, Observer, Phase, RunRecord, Shard, Status};
use slip_verify::run::world::World;

use crate::args::{UnitDiff, UnitsArgs};
use crate::commands::{self, Failure, Result};
use crate::image::Side;
use crate::skipped_includes::SkippedIncludes;
use crate::verify_cmd::{MapRead, last_shards, read_map_shard, this_runs_shard};
use crate::verify_job::openers::Before;
use crate::worker::post::{Loaded, reads};
use crate::{status, verify_job, worker};

fn input(reason: impl std::fmt::Display) -> Failure {
    Failure::Input(format!("units: {reason}"))
}

pub(super) fn run(a: &UnitsArgs, diff: UnitDiff, out: &mut dyn Write) -> Result<u8> {
    let store = Store::open_existing(&a.store).map_err(input)?;
    // Only the id form of load_plan_for_kiln is read-only.
    let id = a.plan.to_str().and_then(Digest::from_hex).ok_or_else(|| input("need a plan id"))?;
    let (plan, _) = commands::load_plan_for_kiln(&store, &id.to_string().into())?;
    let may_hold = World::of(&plan, plan.observers.iter().map(|o| o.id)).holds();
    let selected = match diff.observer {
        None => commands::select(&plan.observers, &a.only, a.limit),
        Some(o) => plan.observers.into_iter().filter(|x| x.id == o).collect(),
    };
    let [observer] = selected.as_slice() else {
        return Err(input(format!("--diff needs one observer, selected {}", selected.len())));
    };
    let round = diff.round;
    let bytes = store
        .latest_run_of_round(&id, Phase::Verify, round)
        .map_err(input)?
        .ok_or_else(|| input(format!("no verify run for plan {id} round {round}")))?;
    let run = RunRecord::from_bytes(&bytes).map_err(input)?;
    let (overlay, left, right) =
        replay(&store, &run, id, diff, observer, may_hold).map_err(|e| {
            let Failure::Input(message) = e else { return e };
            let tool = commands::tool();
            Failure::Input(format!(
                "{message} (verify recorded slip {}, kiln {}. Running slip {}, kiln {})",
                run.run.tool_slip, run.run.tool_kiln, tool.slip, tool.kiln
            ))
        })?;
    writeln!(out, "observer\t{}\toverlay\t{overlay}\tkey\t{}", observer.id, diff.key)
        .map_err(input)?;
    if let ([(a, _)], [(b, _)]) = (left.units.as_slice(), right.units.as_slice()) {
        if a.stream == b.stream {
            writeln!(out, "equal").map_err(input)?;
        } else {
            writeln!(
                out,
                "first_difference\t{}",
                crate::locate::first_difference(&a.stream, &b.stream)
            )
            .map_err(input)?;
        }
    }
    for (side, image) in [("pre", left), ("post", right)] {
        if image.units.is_empty() {
            writeln!(out, "{side}\tabsent").map_err(input)?;
        }
        for (t, fields) in image.units {
            print(out, side, &t, &fields).map_err(input)?;
        }
    }
    Ok(status::OK)
}

fn replay(
    store: &Store,
    run: &RunRecord,
    id: Digest,
    diff: UnitDiff,
    observer: &Observer,
    may_hold: bool,
) -> Result<(Digest, Fields, Fields)> {
    let UnitDiff { round, key, .. } = diff;
    if (run.run.plan, run.run.phase, run.run.round) != (id, Phase::Verify, round) {
        return Err(input(format!(
            "expected verify plan {id} round {round}, stored {:?} plan {} round {}",
            run.run.phase, run.run.plan, run.run.round
        )));
    }
    commands::check_kiln_version("verify run", &run.run.tool_kiln)?;
    let post = this_runs_shard(store, &id, round, observer, &last_shards(run))?
        .filter(|s| (s.observer, s.phase, s.round) == (observer.id, Phase::Verify, round))
        .ok_or_else(|| input(format!("no matching verify shard for observer {}", observer.id)))?;
    let binding = post.binding.as_ref().ok_or_else(|| input("missing verify binding"))?;
    let overlay = binding.overlay.ok_or_else(|| input("verify run has no overlay"))?;
    let Some(MapRead::Shard(pre, pre_id)) = read_map_shard(store, &id, binding.pre, &observer.id)?
    else {
        return Err(input("missing or invalid map shard"));
    };
    let verdict = post.verdict.as_ref().ok_or_else(|| input("no stored verdict"))?;
    if verdict.pre != pre_id {
        return Err(input(format!(
            "map shard id differs for round {}: verify recorded {}, store has {pre_id}",
            binding.pre, verdict.pre
        )));
    }
    let job =
        Post { pre: binding.pre, declared: binding.declared, image: PostImage::Overlay(overlay) };
    let (_, _, mut params, _) =
        worker::make_params(store, &job, 0, 0, (false, may_hold), None).map_err(input)?;
    let declared = &params.declared;
    if declared.rules_id() != verdict.rules {
        return Err(input(format!(
            "declared rules differ: verify recorded {}, replay has {}",
            verdict.rules,
            declared.rules_id()
        )));
    }
    let openings = verify_job::active_existing_openings(
        store,
        Some(&pre),
        declared.files(),
        declared.existing_openings(),
    )
    .map_err(input)?;
    let (before, fields) = params
        .image
        .parse_pp(observer, Side::Pre, Phase::Map, pre.round, true, |i| {
            walk(i, &Declared::none(), None, &[], key)
        })
        .map_err(input)?;
    let left = checked("pre", &pre, &before, fields)?;
    let right = match post_fields(store, &params, observer, (&pre, &post), &openings, key) {
        // The store does not say whether the run selected every command, so
        // whether its closed world held. The stored TU digest tells: a walk
        // that does not have it is never printed.
        Err(closed) if may_hold => {
            params.skipped_includes = SkippedIncludes::new(false);
            post_fields(store, &params, observer, (&pre, &post), &openings, key)
                .map_err(|open| neither_world(closed, open))?
        }
        right => right?,
    };
    if left.units.is_empty() && right.units.is_empty() {
        return Err(input(format!("no unit with KeyId {key} on either side")));
    }
    Ok((overlay, left, right))
}

/// The replays in the closed and in the open world have both failed.
fn neither_world(closed: Failure, open: Failure) -> Failure {
    match (closed, open) {
        (Failure::Input(closed), Failure::Input(open)) => {
            let open = open.strip_prefix("units: ").unwrap_or(&open);
            Failure::Input(format!("{closed} (closed world); {open} (open world)"))
        }
        (_, open) => open,
    }
}

fn post_fields(
    store: &Store,
    params: &verify_job::Params,
    observer: &Observer,
    (pre, post): (&Shard, &Shard),
    openings: &[ExistingOpening],
    key: Digest,
) -> Result<Fields> {
    let (id, overlay) = params.image.overlay_of().ok_or_else(|| input("no overlay"))?;
    let mut loaded = Loaded::new(overlay, id);
    loaded.index().map_err(input)?;
    // We have the final input list. Include aliases by identity just as
    // the verify loading loop does, without doing any exploratory parse.
    let inputs = post.inputs.as_deref().ok_or_else(|| input("missing post inputs"))?;
    let indices: Vec<_> = inputs.iter().filter_map(|f| loaded.entry_of(&f.path)).collect();
    loaded.load_indices(store, &mut indices.into_iter()).map_err(input)?;
    let mut options = loaded.parse_options();
    options.pp_record = true;
    // The stored walk's rows of skipped includes are in its TU digest (WP-242).
    options.resolve_skipped_includes |= !params.declared.rules().is_empty();
    let named = params.skipped_includes.owned_named(params.declared.files(), &params.image);
    let before = Before::new(
        &params.image,
        observer,
        pre.round,
        Some(pre.inputs.as_deref().unwrap_or_default()),
        None,
        params.declared.files(),
    );
    let policy = params.skipped_includes.policy(&named, before.usable());
    let (after, fields) = params
        .image
        .parse_unit(
            observer,
            Side::Post,
            Phase::Verify,
            post.round,
            options,
            None,
            |unit, subject| {
                if unit.errors() != 0 {
                    return None;
                }
                if let Some(path) = loaded.not_overlaid(unit.inputs(), &reads(unit)) {
                    return Some(Err(format!("{} was read outside the overlay", escape(path))));
                }
                Some(
                    with_input(unit, subject, |i| {
                        walk(i, &params.declared, Some(&policy), openings, key)
                    })
                    .and_then(|f| f),
                )
            },
        )
        .map_err(input)?;
    checked("post", post, &after, fields.flatten())
}

fn checked(
    side: &str,
    stored: &Shard,
    replay: &Shard,
    fields: Option<std::result::Result<Fields, String>>,
) -> Result<Fields> {
    if replay.outcome.status != Status::Ok {
        return Err(input(format!(
            "{side}-image parse: stored {:?}, replay {:?}: {}",
            stored.outcome.status, replay.outcome.status, replay.outcome.message
        )));
    }
    let expected = stored
        .inputs
        .as_deref()
        .ok_or_else(|| input(format!("missing stored {side}-image inputs")))?;
    let actual = replay
        .inputs
        .as_deref()
        .ok_or_else(|| input(format!("missing replay {side}-image inputs")))?;
    check_inputs(side, expected, actual)?;
    let fields = fields
        .ok_or_else(|| input(format!("cannot replay {side}-image")))?
        .map_err(|e| input(format!("{side}-image walk: {e}")))?;
    let tu = stored
        .digests
        .as_ref()
        .ok_or_else(|| input(format!("missing stored {side}-image TU digest")))?
        .tu;
    if tu != fields.tu {
        return Err(input(format!(
            "{side}-image TU digest differs: stored {tu}, replay {}",
            fields.tu
        )));
    }
    Ok(fields)
}

// Both input lists are sorted by path. At the first difference the
// smaller path is absent on the other side, even in the middle of a list.
fn check_inputs(side: &str, expected: &[FileRef], actual: &[FileRef]) -> Result<()> {
    let i = expected.iter().zip(actual).take_while(|(a, b)| a == b).count();
    let (old, new) = (expected.get(i), actual.get(i));
    let Some(path) = old.iter().chain(&new).map(|file| &file.path).min() else {
        return Ok(());
    };
    let describe = |file: Option<&FileRef>| {
        file.filter(|f| &f.path == path)
            .map_or_else(|| "absent".to_owned(), |f| format!("{} ({} bytes)", f.content, f.size))
    };
    Err(input(format!(
        "{side}-image inputs differ for {}: stored {}, replay {}",
        escape(path),
        describe(old),
        describe(new)
    )))
}

fn walk(
    input: &slip_digest::Input<'_>,
    declared: &Declared,
    skipped: Option<&SkippedIncludePolicy<'_>>,
    openings: &[ExistingOpening],
    key: Digest,
) -> std::result::Result<Fields, String> {
    let files = ReadOnlyFiles::new(declared.files(), input.sm, input.subject_path);
    let read_only = ReadOnly::files(&files);
    let options = Options {
        rules: declared.rules(),
        read_only: skipped.map_or(read_only, |policy| read_only.with_skipped_includes(policy)),
        existing: declared.existing(),
        existing_local: declared.existing_local(),
        existing_openings: openings,
        tokens: declared.tokens(),
        detail: Detail::None,
        names: true,
        rule_use: false,
        reach_net: false,
        owned_lists: false,
    };
    trace::fields(input, &options, key)
}

fn print(out: &mut dyn Write, side: &str, t: &Trace, fields: &[Field]) -> std::io::Result<()> {
    writeln!(out, "{side}\tunit\t{}", t.digest)?;
    for (i, field) in fields.iter().enumerate() {
        let end = fields.get(i + 1).map_or(t.stream.len(), |f| f.offset);
        let mut hex = String::new();
        for b in &t.stream[field.offset..end] {
            let _ = write!(hex, "{b:02x}");
        }
        let offset = field.offset as u64;
        let section = t.sections.partition_point(|&(_, start)| start <= offset);
        let mark = t.marks.partition_point(|m| m.offset <= offset);
        let label = if section > 0 { t.sections[section - 1].0 } else { t.marks[mark - 1].node };
        writeln!(out, "{side}\t{i}\t{offset}\t{label}\t{}\t{}\t{hex}", field.kind, field.value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_extra_input_names_the_unpaired_file() {
        let file = |path: &[u8]| FileRef { path: path.to_vec(), size: 3, content: Digest([1; 32]) };
        let a = file(b"/a.h");
        let b = file(b"/b\xff.h");
        let c = file(b"/c.h");
        let digest = b.content;
        let short = [a.clone(), c.clone()];
        let long = [a, b, c];
        for (expected, actual, detail) in [
            (
                long.as_slice(),
                short.as_slice(),
                format!("stored {digest} (3 bytes), replay absent"),
            ),
            (
                short.as_slice(),
                long.as_slice(),
                format!("stored absent, replay {digest} (3 bytes)"),
            ),
        ] {
            let Err(Failure::Input(error)) = check_inputs("post", expected, actual) else {
                panic!("different input lists accepted");
            };
            assert_eq!(error, format!("units: post-image inputs differ for /b\\xff.h: {detail}"));
        }
    }
}
