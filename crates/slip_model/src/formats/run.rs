//! The run record, kind `RUNR` (`spec/model.md` §9).

use crate::json::Value;
use crate::wire::{Decoder, Encoder};
use crate::{Digest, End, Job, Phase, Run, RunRecord, SpellingWork};

use super::common::{
    JResult, Result, dec_enum, dec_list, dec_opt, enc_enum, json_digest, json_enum, json_opt,
    json_uv, malformed, object, read_bool, read_digest, read_enum, read_list, read_opt,
    read_record, read_str, read_uv,
};
use super::{At, Extra, OwnedExtras, SectionName, open, read_container, render_container, seal};

const RUN: u64 = 1;
const JOBS: u64 = 2;

const SPELLING_WORK: u64 = 65;

fn eligible(phase: Phase, job: &Job) -> bool {
    phase == Phase::Verify && job.end == End::Completed && job.shard.is_some()
}

const INELIGIBLE: &str = "spelling work requires a completed verify job with a shard";
const LENGTH: &str = "spelling_work must have one entry per job";
const EMPTY: &str = "spelling_work has no measurements";

pub(super) fn check(r: &RunRecord) -> std::result::Result<(), (String, &'static str)> {
    for (i, job) in r.jobs.iter().enumerate() {
        if job.spelling_work.is_some() && !eligible(r.run.phase, job) {
            return Err((format!("sections.spelling_work[{i}]"), INELIGIBLE));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Binary

pub(super) fn encode(r: &RunRecord, extras: &[Extra<'_>]) -> Vec<u8> {
    let x = &r.run;
    let mut run = Encoder::new();
    run.str(&x.tool_slip).str(&x.tool_kiln).digest(&x.plan);
    enc_enum(&mut run, x.phase);
    run.uv(x.round)
        .uv(x.started_unix_ns)
        .uv(x.wall_ns)
        .uv(x.cores)
        .uv(x.workers_max)
        .uv(x.memory_budget)
        .uv(x.peak_rss_sum);
    let mut jobs = Encoder::new();
    jobs.count(r.jobs.len());
    for j in &r.jobs {
        jobs.digest(&j.observer).uv(j.attempt);
        enc_enum(&mut jobs, j.end);
        match &j.shard {
            None => jobs.u8(0),
            Some(d) => jobs.u8(1).digest(d),
        };
        jobs.uv(j.queued_ns).uv(j.wall_ns).uv(j.cpu_ns).uv(j.peak_rss).uv(j.estimate);
    }
    let mut sections = vec![(RUN, run.as_bytes()), (JOBS, jobs.as_bytes())];
    let mut spelling_work = Encoder::new();
    if r.jobs.iter().any(|j| j.spelling_work.is_some()) {
        spelling_work.count(r.jobs.len());
        for j in &r.jobs {
            match j.spelling_work {
                None => spelling_work.u8(0),
                Some(w) => {
                    spelling_work.u8(1).uv(w.frontend_runs).bool(w.eligible).bool(w.extra_pre_parse)
                }
            };
        }
        sections.push((SPELLING_WORK, spelling_work.as_bytes()));
    }
    seal(RunRecord::KIND, RunRecord::VERSION, &sections, extras)
}

/// `opt<digest>` (§2): `Malformed` at the tag byte unless it is 0 or 1.
fn dec_opt_digest(d: &mut Decoder<'_>) -> Result<Option<Digest>> {
    dec_opt(d, Decoder::digest)
}

/// The run record, its unknown ignorable sections and its content id.
pub(super) fn decode(bytes: &[u8]) -> Result<(RunRecord, Vec<Extra<'_>>, Digest)> {
    let opened = open(bytes, RunRecord::KIND, RunRecord::VERSION, [RUN, JOBS, SPELLING_WORK])?;
    let end = opened.end;
    let [run, jobs, spelling_work] = opened.sections;

    let mut d = super::required(run, end, "run record has no run section")?;
    let run = Run {
        tool_slip: d.str()?.to_owned(),
        tool_kiln: d.str()?.to_owned(),
        plan: d.digest()?,
        phase: dec_enum(&mut d)?,
        round: d.uv()?,
        started_unix_ns: d.uv()?,
        wall_ns: d.uv()?,
        cores: d.uv()?,
        workers_max: d.uv()?,
        memory_budget: d.uv()?,
        peak_rss_sum: d.uv()?,
    };
    d.finish()?;

    let mut d = super::required(jobs, end, "run record has no jobs section")?;
    let mut jobs = dec_list(&mut d, None, |d| {
        Ok(Job {
            observer: d.digest()?,
            attempt: d.uv()?,
            end: dec_enum(d)?,
            shard: dec_opt_digest(d)?,
            queued_ns: d.uv()?,
            wall_ns: d.uv()?,
            cpu_ns: d.uv()?,
            peak_rss: d.uv()?,
            estimate: d.uv()?,
            spelling_work: None,
        })
    })?;
    d.finish()?;

    if let Some(mut d) = spelling_work {
        let start = d.offset();
        if d.count()? != jobs.len() {
            return Err(malformed(start, LENGTH));
        }
        for job in &mut jobs {
            let offset = d.offset();
            job.spelling_work = dec_opt(&mut d, |d| {
                Ok(SpellingWork {
                    frontend_runs: d.uv()?,
                    eligible: d.bool()?,
                    extra_pre_parse: d.bool()?,
                })
            })?;
            if job.spelling_work.is_some() && !eligible(run.phase, job) {
                return Err(malformed(offset, INELIGIBLE));
            }
        }
        d.finish()?;
        if jobs.iter().all(|j| j.spelling_work.is_none()) {
            return Err(malformed(start, EMPTY));
        }
    }
    Ok((RunRecord { run, jobs }, opened.extras, opened.content_id))
}

// ---------------------------------------------------------------------------
// JSON

const NAMES: [SectionName; 3] = [
    SectionName { id: RUN, name: "run", required: true },
    SectionName { id: JOBS, name: "jobs", required: true },
    SectionName { id: SPELLING_WORK, name: "spelling_work", required: false },
];

const RUN_FIELDS: [&str; 11] = [
    "tool_slip",
    "tool_kiln",
    "plan",
    "phase",
    "round",
    "started_unix_ns",
    "wall_ns",
    "cores",
    "workers_max",
    "memory_budget",
    "peak_rss_sum",
];

const JOB_FIELDS: [&str; 9] = [
    "observer",
    "attempt",
    "end",
    "shard",
    "queued_ns",
    "wall_ns",
    "cpu_ns",
    "peak_rss",
    "estimate",
];

pub(super) fn render(r: &RunRecord, extras: &[Extra<'_>]) -> Value {
    let x = &r.run;
    let run = object(
        RUN_FIELDS
            .into_iter()
            .zip([
                Value::Str(x.tool_slip.clone()),
                Value::Str(x.tool_kiln.clone()),
                json_digest(&x.plan),
                json_enum(x.phase),
                json_uv(x.round),
                json_uv(x.started_unix_ns),
                json_uv(x.wall_ns),
                json_uv(x.cores),
                json_uv(x.workers_max),
                json_uv(x.memory_budget),
                json_uv(x.peak_rss_sum),
            ])
            .collect(),
    );
    let jobs = r
        .jobs
        .iter()
        .map(|j| {
            object(
                JOB_FIELDS
                    .into_iter()
                    .zip([
                        json_digest(&j.observer),
                        json_uv(j.attempt),
                        json_enum(j.end),
                        j.shard.as_ref().map_or(Value::Null, json_digest),
                        json_uv(j.queued_ns),
                        json_uv(j.wall_ns),
                        json_uv(j.cpu_ns),
                        json_uv(j.peak_rss),
                        json_uv(j.estimate),
                    ])
                    .collect(),
            )
        })
        .collect();
    let mut sections = vec![("run", run), ("jobs", Value::Array(jobs))];
    if r.jobs.iter().any(|j| j.spelling_work.is_some()) {
        let spelling_work = r
            .jobs
            .iter()
            .map(|j| {
                json_opt(j.spelling_work.as_ref(), |w| {
                    object(vec![
                        ("frontend_runs", json_uv(w.frontend_runs)),
                        ("eligible", Value::Bool(w.eligible)),
                        ("extra_pre_parse", Value::Bool(w.extra_pre_parse)),
                    ])
                })
            })
            .collect();
        sections.push(("spelling_work", Value::Array(spelling_work)));
    }
    render_container(RunRecord::KIND, RunRecord::VERSION, &NAMES, sections, extras)
}

/// The run record and the unknown ignorable sections of a JSON rendering.
pub(super) fn read(v: &Value) -> JResult<(RunRecord, OwnedExtras)> {
    let s = read_container(v, RunRecord::KIND, RunRecord::VERSION, &NAMES)?;
    let [Some(run), Some(jobs), spelling_work] = s.known else {
        unreachable!("read_container returns every required section")
    };
    let root = At::Root;
    let sections = root.key("sections");

    let at = sections.key("run");
    let [tool_slip, tool_kiln, plan, phase, round, started, wall, cores, workers, budget, peak] =
        read_record(run, &at, RUN_FIELDS)?;
    let run = Run {
        tool_slip: read_str(tool_slip, &at.key(RUN_FIELDS[0]))?.to_owned(),
        tool_kiln: read_str(tool_kiln, &at.key(RUN_FIELDS[1]))?.to_owned(),
        plan: read_digest(plan, &at.key(RUN_FIELDS[2]))?,
        phase: read_enum(phase, &at.key(RUN_FIELDS[3]))?,
        round: read_uv(round, &at.key(RUN_FIELDS[4]))?,
        started_unix_ns: read_uv(started, &at.key(RUN_FIELDS[5]))?,
        wall_ns: read_uv(wall, &at.key(RUN_FIELDS[6]))?,
        cores: read_uv(cores, &at.key(RUN_FIELDS[7]))?,
        workers_max: read_uv(workers, &at.key(RUN_FIELDS[8]))?,
        memory_budget: read_uv(budget, &at.key(RUN_FIELDS[9]))?,
        peak_rss_sum: read_uv(peak, &at.key(RUN_FIELDS[10]))?,
    };

    let mut jobs = read_list(jobs, &sections.key("jobs"), |v, at| {
        let [observer, attempt, end, shard, queued, wall, cpu, peak, estimate] =
            read_record(v, at, JOB_FIELDS)?;
        let shard = match shard {
            Value::Null => None,
            v => Some(read_digest(v, &at.key("shard"))?),
        };
        Ok(Job {
            observer: read_digest(observer, &at.key(JOB_FIELDS[0]))?,
            attempt: read_uv(attempt, &at.key(JOB_FIELDS[1]))?,
            end: read_enum(end, &at.key(JOB_FIELDS[2]))?,
            shard,
            queued_ns: read_uv(queued, &at.key(JOB_FIELDS[4]))?,
            wall_ns: read_uv(wall, &at.key(JOB_FIELDS[5]))?,
            cpu_ns: read_uv(cpu, &at.key(JOB_FIELDS[6]))?,
            peak_rss: read_uv(peak, &at.key(JOB_FIELDS[7]))?,
            estimate: read_uv(estimate, &at.key(JOB_FIELDS[8]))?,
            spelling_work: None,
        })
    })?;

    if let Some(v) = spelling_work {
        let at = sections.key("spelling_work");
        let rows = v.as_array().ok_or_else(|| at.error("wrong type: expected an array"))?;
        if rows.len() != jobs.len() {
            return Err(at.error(LENGTH));
        }
        for (i, (job, v)) in jobs.iter_mut().zip(rows).enumerate() {
            let at = at.index(i);
            job.spelling_work = read_opt(v, &at, |v, at| {
                let [runs, eligible, extra] =
                    read_record(v, at, ["frontend_runs", "eligible", "extra_pre_parse"])?;
                Ok(SpellingWork {
                    frontend_runs: read_uv(runs, &at.key("frontend_runs"))?,
                    eligible: read_bool(eligible, &at.key("eligible"))?,
                    extra_pre_parse: read_bool(extra, &at.key("extra_pre_parse"))?,
                })
            })?;
            if job.spelling_work.is_some() && !eligible(run.phase, job) {
                return Err(at.error(INELIGIBLE));
            }
        }
        if jobs.iter().all(|j| j.spelling_work.is_none()) {
            return Err(at.error(EMPTY));
        }
    }
    Ok((RunRecord { run, jobs }, s.extras))
}
