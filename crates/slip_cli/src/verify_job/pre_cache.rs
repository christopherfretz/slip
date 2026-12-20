//! A cache of the *parse*, before any digest, exemption, comparison,
//! localisation or tier decision. Every walk uses this job’s detail groups,
//! edits and post-image scope. A miss has exactly the uncached semantics.

use slip_exec::store::Store;
use slip_kiln::{ParseOptions, Unit};
use slip_model::hash::tagged_digest;
use slip_model::wire::Encoder;
use slip_model::{Digest, Observer, Phase, Status};

use super::{Image, Params, Pre, PreParse, Side, negatives, negatives_guards, still_there};

/// The order of the input list also identifies the buffer indices in the
/// snapshot. Use the lookup facts themselves, not the containing shard's
/// round or its unrelated digest and ownership sections.
fn key(
    observer: &Observer,
    pre: &Pre,
    tool: Digest,
    rules: Digest,
    opts: ParseOptions<'_>,
) -> Option<Digest> {
    let mut expected = ParseOptions::default();
    expected.written = true;
    expected.lookups = true;
    expected.pp_record = opts.pp_record;
    if opts != expected {
        return None;
    }
    let mut e = Encoder::new();
    slip_model::formats::encode_observer(observer, &mut e);
    e.digest(&tool).digest(&rules).bool(opts.pp_record);
    let inputs = pre.shard.inputs.as_ref()?;
    e.count(inputs.len());
    for f in inputs {
        e.bytes(&f.path).uv(f.size).digest(&f.content);
    }
    let missing = pre.shard.negatives.as_ref()?;
    e.count(missing.len());
    for path in missing {
        e.bytes(path);
    }
    let found = pre.shard.found.as_ref()?;
    e.count(found.places.len());
    for p in &found.places {
        e.bytes(&p.path).uv(p.input);
    }
    e.count(found.classes.len());
    for class in &found.classes {
        e.count(class.len());
        for &i in class {
            e.uv(i);
        }
    }
    Some(tagged_digest("slip.verify.pre.v1", e.as_bytes()))
}

/// Cache reads must also check inputs inside roots and for identity
/// images, where the ordinary post-image guards deliberately do less.
fn current(pre: &Pre) -> bool {
    let Some(inputs) = pre.shard.inputs.as_deref() else { return false };
    inputs.iter().all(|f| still_there(f).is_ok())
        && negatives_guards(&mut Image::identity().resolver(), pre, inputs).is_none()
}

/// Admit the completed parse only if *its own* inputs and lookups match
/// those used for the key. A different lookup can have the same contents.
fn capture(unit: &Unit<'_>, observer: &Observer, pre: &Pre) -> Option<Vec<u8>> {
    let directory = &observer.command.directory;
    let lookups = unit.lookups()?;
    if unit.inputs() != pre.shard.inputs.as_deref()?
        || &negatives::places(directory, lookups) != pre.shard.negatives.as_ref()?
        || &negatives::record(negatives::found_places(directory, lookups), unit.inputs()).ok()?
            != pre.shard.found.as_ref()?
    {
        return None;
    }
    unit.verify_snapshot()
}

type WalkResult = Option<Result<PreParse, String>>;

/// A cache hit supplies R1 and G2. Recheck R2 from the fresh walk in
/// either case. Only a successful parse may be published.
pub(super) fn run(
    store: &Store,
    observer: &Observer,
    params: &Params,
    pre: &Pre,
    mut opts: ParseOptions<'_>,
    cached: &mut bool,
    walk: impl Fn(&Unit<'_>, &dyn Fn(&[u8]) -> Vec<u8>) -> WalkResult + Sync,
) -> Result<Result<PreParse, String>, String> {
    opts.lookups = true;
    let key = crate::survey_key::running_image()
        .and_then(|tool| key(observer, pre, tool, params.declared.rules_id(), opts));
    if let Some(id) = key
        && let Ok(Some(bytes)) = store.read_verify_pre(&id)
        && current(pre)
        && let Some(parsed) = slip_kiln::with_verify_snapshot(
            observer,
            pre.shard.inputs.as_deref().unwrap_or_default(),
            &bytes,
            |unit| walk(unit, &<[u8]>::to_vec),
        )
    {
        *cached = true;
        return Ok(Ok(parsed.ok_or("the saved pre-image walk did not run")??));
    }
    let (shard, ran) = params.image.parse_unit(
        observer,
        Side::Pre,
        Phase::Map,
        params.pre,
        opts,
        None,
        |unit, subject| (walk(unit, subject), key.and_then(|_| capture(unit, observer, pre))),
    )?;
    let (ran, bytes) = ran.unwrap_or_default();
    let parsed = ran.transpose()?;
    if shard.outcome.status != Status::Ok {
        return Ok(Err(format!(
            "pre-image: no longer parses ({}): {}",
            shard.outcome.status.name(),
            shard.outcome.message
        )));
    }
    let parsed = parsed.ok_or("the pre-image parsed without error and the walk did not run")?;
    if let Some(path) = super::first_difference(
        shard.inputs.as_deref().unwrap_or_default(),
        pre.shard.inputs.as_deref().unwrap_or_default(),
    ) {
        return Ok(Err(format!(
            "pre-image: {} changed since the map phase",
            super::show_path(path)
        )));
    }
    if let (Some(id), Some(snapshot)) = (key, bytes) {
        // A full disk or a read-only store loses the optimisation alone.
        let _ = store.publish_verify_pre(&id, snapshot);
    }
    Ok(Ok(parsed))
}
