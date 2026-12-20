//! Read-only replay of the two strict unit streams bound to a verify run.
//! Reuse the job's object readers and the digest's own second writing.
//! Never start a job, publish a plan file, or initialise a store.

use std::fmt::Write as _;
use std::io::Write;

use slip_digest::map::with_input;
use slip_digest::trace::{self, Field, Fields, Trace};
use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles};
use slip_exec::store::Store;
use slip_exec::worker::{Post, PostImage};
use slip_model::declared::{Declared, ExistingOpening};
use slip_model::{Digest, Observer, Phase, RunRecord, Shard, Status};

use crate::args::{UnitDiff, UnitsArgs};
use crate::commands::{self, Failure, Result};
use crate::image::Side;
use crate::verify_cmd::{MapRead, last_shards, read_map_shard, this_runs_shard};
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
    if (run.run.plan, run.run.phase, run.run.round) != (id, Phase::Verify, round) {
        return Err(input("verify run does not match the plan and round"));
    }
    commands::check_kiln_version("verify run", &run.run.tool_kiln)?;
    let post = this_runs_shard(&store, &id, round, observer, &last_shards(&run))?
        .filter(|s| (s.observer, s.phase, s.round) == (observer.id, Phase::Verify, round))
        .ok_or_else(|| input(format!("no matching verify shard for observer {}", observer.id)))?;
    let binding = post.binding.as_ref().ok_or_else(|| input("missing verify binding"))?;
    let overlay = binding.overlay.ok_or_else(|| input("verify run has no overlay"))?;
    let Some(MapRead::Shard(pre, pre_id)) = read_map_shard(&store, &id, binding.pre, &observer.id)?
    else {
        return Err(input("missing or invalid map shard"));
    };
    let verdict = post.verdict.as_ref().ok_or_else(|| input("no stored verdict"))?;
    if verdict.pre != pre_id {
        return Err(input("map shard does not match the verify run"));
    }
    let job =
        Post { pre: binding.pre, declared: binding.declared, image: PostImage::Overlay(overlay) };
    let (_, _, params) = worker::make_params(&store, &job, 0, 0, false, None).map_err(input)?;
    let declared = &params.declared;
    if declared.rules_id() != verdict.rules {
        return Err(input("declared rules do not match the verify run"));
    }
    let openings = verify_job::active_existing_openings(
        &store,
        Some(&pre),
        declared.files(),
        declared.existing_openings(),
    )
    .map_err(input)?;
    let (before, fields) = params
        .image
        .parse_pp(observer, Side::Pre, Phase::Map, pre.round, true, |i| {
            walk(i, &Declared::none(), &[], diff.key)
        })
        .map_err(input)?;
    let left = checked("pre", &pre, &before, fields)?;
    let right = post_fields(&store, &params, observer, &post, &openings, diff.key)?;
    if left.units.is_empty() && right.units.is_empty() {
        return Err(input(format!("no unit with KeyId {} on either side", diff.key)));
    }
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

fn post_fields(
    store: &Store,
    params: &verify_job::Params,
    observer: &Observer,
    post: &Shard,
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
                if unit.errors() != 0 || loaded.not_overlaid(unit.inputs(), &reads(unit)).is_some()
                {
                    return None;
                }
                Some(
                    with_input(unit, subject, |i| walk(i, &params.declared, openings, key))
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
    if replay.outcome.status != Status::Ok
        || replay.inputs.is_none()
        || replay.inputs != stored.inputs
    {
        return Err(input(format!("{side}-image parse or inputs differ from the stored run")));
    }
    let fields =
        fields.ok_or_else(|| input(format!("cannot replay {side}-image")))?.map_err(input)?;
    if stored.digests.as_ref().map(|d| d.tu) != Some(fields.tu) {
        return Err(input(format!("{side}-image digest differs from the stored run")));
    }
    Ok(fields)
}

fn walk(
    input: &slip_digest::Input<'_>,
    declared: &Declared,
    openings: &[ExistingOpening],
    key: Digest,
) -> std::result::Result<Fields, String> {
    let files = ReadOnlyFiles::new(declared.files(), input.sm, input.subject_path);
    let options = Options {
        rules: declared.rules(),
        read_only: ReadOnly::files(&files),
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
