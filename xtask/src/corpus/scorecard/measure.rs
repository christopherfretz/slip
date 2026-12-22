//! What one run of a script transform proposed, what of it was accepted and
//! what was left, with one general cause for each unit left: the counters
//! of `spec/harness.md` §6.7.3, read from the run's store.
//!
//! The numbers are read, never judged: the edit set, the result and the map
//! shards say what happened, and [`Facts::read`] fails if its own count of
//! the units differs from `slip reduce`'s (`reduce.groups`,
//! `reduce.groups.rejected`, `spec/edits.md` §6.3).
//!
//! The conformance test of `slip_cli` includes this file, so that the real
//! `slip`'s runs show each counter: it uses `slip_model` and the standard
//! library alone.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slip_model::edits::{Edits, GroupMember, InsertStance, Piece, Severity, Stance};
use slip_model::editset::{Cause, EditSet, SetState};
use slip_model::result::{State, TransformResult, residue_reasons};
use slip_model::transform::Transform;
use slip_model::transform_run::TransformRun;
use slip_model::{Digest, RunRecord, Shard};

/// A range of a file of the pre-image.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site {
    pub path: Vec<u8>,
    pub lo: u64,
    pub hi: u64,
}

/// One unit: the edits a transform tied into one atomic group, or one edit
/// it tied to nothing (`spec/edits.md` §4.4, §5.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    /// The places the unit writes, ascending, no two equal; not empty.
    pub sites: Vec<Site>,
    /// Why the unit is not in the accepted result; `None` for an accepted
    /// unit.
    pub left: Option<&'static str>,
}

/// The unit causes that are not a [`Cause`] of a refusal, in the order in
/// which the first that holds is the cause of every unit the reduce step
/// left standing (`spec/harness.md` §6.7.3).
pub mod cause {
    /// The transform failed in some unit, so the edit set is refused.
    pub const FAILED_RUN: &str = "failed_run";
    /// The transform reported an error, so the edit set is refused.
    pub const ERROR_REPORT: &str = "error_report";
    /// Some unit of the plan has no usable map shard.
    pub const UNPARSED: &str = "unparsed";
    /// The candidate does not compile.
    pub const NOT_PARSED: &str = "not_parsed";
    /// A name the edits write denotes another entity, or was not found.
    pub const SPELLING: &str = "spelling";
    /// A declared rename left the old name declared.
    pub const STALE: &str = "stale";
    /// The program means something else than declared.
    pub const MISMATCH: &str = "mismatch";
    /// The check did not reach a verdict for some unit.
    pub const INCOMPLETE: &str = "incomplete";
    /// The result is not accepted for another reason.
    pub const NOT_ACCEPTED: &str = "not_accepted";
}

/// One stage of a phase's workers, summed over the phase's run records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Workers {
    /// The phase's run records: how often it ran.
    pub runs: u64,
    pub wall_ns: u64,
    pub cpu_ns: u64,
    /// The largest peak of one worker, bytes.
    pub peak_rss: u64,
}

/// The records of one run.
#[derive(Clone, Debug)]
pub struct Facts {
    pub state: State,
    pub units: Vec<Unit>,
    /// `(severity, count)` for each severity, 0 or not.
    pub reports: [(&'static str, u64); 3],
    /// Edits in the set.
    pub edits: u64,
    pub unwitnessed: u64,
    pub declared_bytes: u64,
    pub owned_bytes: u64,
    /// The map phase: its `runs` are the passes.
    pub map: Workers,
    /// The verify phase: its `runs` are the judgments.
    pub verify: Workers,
    /// The largest peak of the coordinator that a transform run record of
    /// the round holds, bytes.
    pub coordinator_peak_rss: u64,
}

/// Where the records are.
#[derive(Clone, Copy, Debug)]
pub struct Ids<'a> {
    pub plan: &'a str,
    pub round: u64,
    pub edits: &'a str,
    pub result: &'a str,
}

fn read<T, E: std::fmt::Display>(
    path: &Path,
    decode: impl FnOnce(&[u8]) -> Result<T, E>,
) -> Result<T, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// The files `<prefix>*.<extension>` of `dir`, by name; none when there is
/// no such directory.
fn files_in(dir: &Path, prefix: &str, extension: &str) -> Result<Vec<PathBuf>, String> {
    let error = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(error(e)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let path = entry.map_err(error)?.path();
        let named = path.file_name().and_then(|n| n.to_str());
        if named.is_some_and(|n| n.starts_with(prefix))
            && path.extension().is_some_and(|e| e == extension)
        {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// Whether `state` is accepted: what `slip apply` writes.
pub fn accepted(state: State) -> bool {
    matches!(state, State::Verified | State::VerifiedWithResidue | State::VerifiedByOutcome)
}

/// The identity of one proposed edit across shards (`spec/edits.md` §4.2):
/// its place and what it writes there, files by path.
type Proposal = (Site, Vec<u8>);

/// The proposals of the shards, joined by the groups that tie them.
#[derive(Debug, Default)]
struct Proposals {
    index: BTreeMap<Proposal, usize>,
    /// The subjects each proposal's claims name.
    subjects: Vec<BTreeSet<Digest>>,
    parent: Vec<usize>,
}

impl Proposals {
    fn add(&mut self, p: Proposal, subjects: &[Digest]) -> usize {
        let next = self.parent.len();
        let i = *self.index.entry(p).or_insert(next);
        if i == next {
            self.parent.push(i);
            self.subjects.push(BTreeSet::new());
        }
        self.subjects[i].extend(subjects.iter().copied());
        i
    }

    fn root(&self, mut i: usize) -> usize {
        while self.parent[i] != i {
            i = self.parent[i];
        }
        i
    }

    fn tie(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }

    /// Adds what one observer proposed.
    fn read(&mut self, edits: &Edits) {
        let site = |file: u64, lo: u64, hi: u64| Site {
            path: edits.files[file as usize].path.clone(),
            lo,
            hi,
        };
        let text = |pieces: &[Piece]| {
            let mut s = String::new();
            for p in pieces {
                // A copy's place names its file by an index of this shard.
                if let Piece::Copy(at) = p {
                    let _ = write!(s, "Copy({:?})", site(at.file, at.lo, at.hi));
                } else {
                    let _ = write!(s, "{p:?}");
                }
            }
            s
        };
        let mut claims = BTreeMap::new();
        for (i, c) in edits.claims.iter().enumerate() {
            if c.stance == Stance::Replace {
                let p = (site(c.file, c.lo, c.hi), text(&c.pieces).into_bytes());
                claims.insert(i as u64, self.add(p, &c.subjects));
            }
        }
        let mut insertions = BTreeMap::new();
        for (i, c) in edits.insertions.iter().enumerate() {
            if c.stance == InsertStance::Insert {
                let what = format!("{:?} {} {:?} {}", c.side, c.rank, c.token, text(&c.pieces));
                let p = (site(c.file, c.at, c.at), what.into_bytes());
                insertions.insert(i as u64, self.add(p, &c.subjects));
            }
        }
        let pure = edits.groups.iter().map(|g| g.iter().map(|i| claims.get(i)).collect());
        let mixed = edits.insert_groups.iter().map(|g| {
            g.iter()
                .map(|m| match m {
                    GroupMember::Replace(i) => claims.get(i),
                    GroupMember::Insert(i) => insertions.get(i),
                })
                .collect()
        });
        let groups: Vec<Vec<Option<&usize>>> = pure.chain(mixed).collect();
        for g in groups {
            for pair in g.windows(2) {
                if let [Some(a), Some(b)] = pair {
                    self.tie(**a, **b);
                }
            }
        }
    }

    /// The units: the members of each class, by place.
    fn units(&self) -> Vec<(Vec<Site>, BTreeSet<Digest>)> {
        let mut by_root: BTreeMap<usize, (BTreeSet<Site>, BTreeSet<Digest>)> = BTreeMap::new();
        for ((site, _), i) in &self.index {
            let unit = by_root.entry(self.root(*i)).or_default();
            unit.0.insert(site.clone());
            unit.1.extend(self.subjects[*i].iter().copied());
        }
        let mut units: Vec<_> =
            by_root.into_values().map(|(s, k)| (s.into_iter().collect::<Vec<_>>(), k)).collect();
        units.sort();
        units
    }
}

/// The cause that refused the whole set, if it is refused.
fn set_cause(set: &EditSet) -> Option<&'static str> {
    if set.state != SetState::Refused {
        return None;
    }
    if !set.failures.is_empty() {
        return Some(cause::FAILED_RUN);
    }
    if set.reports.iter().any(|r| r.report.severity == Severity::Error) {
        return Some(cause::ERROR_REPORT);
    }
    let least = set.refusals.iter().filter(|r| r.cause != Cause::WithGroup).map(|r| r.cause).min();
    Some(match least {
        Some(c) => c.name(),
        None if !set.unparsed.is_empty() => cause::UNPARSED,
        None => cause::NOT_ACCEPTED,
    })
}

/// Why the judge did not accept what the set holds; `None` if it did.
fn result_cause(r: &TransformResult) -> Option<&'static str> {
    if accepted(r.state) {
        return None;
    }
    let t = &r.tally;
    Some(if t.not_parsed > 0 {
        cause::NOT_PARSED
    } else if !r.spellings.failed.is_empty() || !r.tokens.failed.is_empty() {
        cause::SPELLING
    } else if !r.agreement.is_empty() {
        cause::STALE
    } else if t.mismatch > 0 {
        cause::MISMATCH
    } else if r.state == State::Incomplete {
        cause::INCOMPLETE
    } else {
        cause::NOT_ACCEPTED
    })
}

/// Every unit with its fate: the least cause that refuses one of its places
/// or subjects, else the cause that refused the set, else the judge's.
fn fates(
    proposals: &Proposals,
    indivisible: bool,
    set: &EditSet,
    result: &TransformResult,
) -> Vec<Unit> {
    let mut at: BTreeMap<Site, Cause> = BTreeMap::new();
    let mut of: BTreeMap<Digest, Cause> = BTreeMap::new();
    let inserts = set.insertions.refusals.iter().map(|r| (r.cause, r.file, r.at, r.at));
    let places = set.refusals.iter().filter_map(|r| Some((r.cause, r.file?, r.lo, r.hi)));
    for (c, file, lo, hi) in places.chain(inserts) {
        let site = Site { path: set.files[file as usize].path.clone(), lo, hi };
        at.entry(site).and_modify(|e| *e = (*e).min(c)).or_insert(c);
    }
    for r in set.refusals.iter().filter(|r| r.cause.is_of_subject()) {
        if let Some(k) = r.subject {
            of.entry(k).and_modify(|e| *e = (*e).min(r.cause)).or_insert(r.cause);
        }
    }
    let whole = set_cause(set).or_else(|| result_cause(result));
    let mut units = proposals.units();
    if indivisible && !units.is_empty() {
        let mut sites: Vec<Site> = units.iter().flat_map(|u| u.0.iter().cloned()).collect();
        sites.sort();
        sites.dedup();
        units = vec![(sites, units.into_iter().flat_map(|u| u.1).collect())];
    }
    units
        .into_iter()
        .map(|(sites, subjects)| {
            // `with_group` says only that another place of the unit is
            // refused, and is greater than every cause such a place has.
            let own = sites
                .iter()
                .filter_map(|s| at.get(s))
                .chain(subjects.iter().filter_map(|k| of.get(k)))
                .min();
            Unit { left: own.map(|c| c.name()).or(whole), sites }
        })
        .collect()
}

/// The bytes of the union of `ranges`.
fn covered(mut ranges: Vec<(u64, u64)>) -> u64 {
    ranges.sort_unstable();
    let (mut sum, mut end) = (0, 0);
    for (lo, hi) in ranges {
        sum += hi.saturating_sub(lo.max(end));
        end = end.max(hi);
    }
    sum
}

/// The phase `name`'s run records of `dir`, added up.
fn workers(dir: &Path, name: &str) -> Result<Workers, String> {
    let mut w = Workers::default();
    for path in files_in(dir, &format!("{name}."), "run")? {
        let r = read(&path, RunRecord::from_bytes)?;
        w.runs += 1;
        w.wall_ns = w.wall_ns.saturating_add(r.run.wall_ns);
        for j in &r.jobs {
            w.cpu_ns = w.cpu_ns.saturating_add(j.cpu_ns);
            w.peak_rss = w.peak_rss.max(j.peak_rss);
        }
    }
    Ok(w)
}

impl Facts {
    /// Reads the records `ids` names from `store`.
    pub fn read(store: &Path, ids: Ids<'_>) -> Result<Facts, String> {
        let set =
            read(&store.join("edits").join(format!("{}.edts", ids.edits)), EditSet::from_bytes)?;
        let result = read(
            &store.join("results").join(format!("{}.rslt", ids.result)),
            TransformResult::from_bytes,
        )?;
        let request = read(
            &store.join("transforms").join(format!("{}.trfm", set.transform)),
            Transform::from_bytes,
        )?;
        let shards = store.join("shards").join(ids.plan).join(format!("map.{}", ids.round));
        let mut proposals = Proposals::default();
        let mut owned: BTreeMap<Vec<u8>, u64> = BTreeMap::new();
        for path in files_in(&shards, "", "shard")? {
            let shard = read(&path, Shard::from_bytes)?;
            for f in shard.inputs.iter().flatten() {
                if request.ownership.is_owned(&f.path) {
                    owned.insert(f.path.clone(), f.size);
                }
            }
            if let Some(edits) = &shard.edits {
                proposals.read(edits);
            }
        }
        let units = fates(&proposals, request.indivisible, &set, &result);
        check_against_reduce(&set, &units)?;

        let mut declared: BTreeMap<u64, Vec<(u64, u64)>> = BTreeMap::new();
        for c in set.changed.iter().filter(|c| c.in_force) {
            if owned.contains_key(&set.files[c.place.file as usize].path) {
                declared.entry(c.place.file).or_default().push((c.place.lo, c.place.hi));
            }
        }
        let severity = |s| set.reports.iter().filter(|r| r.report.severity == s).count() as u64;
        let runs = store.join("runs").join(ids.plan);
        let mut coordinator_peak_rss = 0;
        for path in files_in(&runs, &format!("transform.{}.", ids.round), "run")? {
            let r = read(&path, TransformRun::from_bytes)?;
            for s in &r.steps {
                coordinator_peak_rss = coordinator_peak_rss.max(s.peak_rss);
            }
        }
        let not_instantiated = result
            .residue
            .iter()
            .filter(|r| r.reasons & residue_reasons::NOT_INSTANTIATED != 0)
            .count();
        Ok(Facts {
            state: result.state,
            units,
            reports: [
                ("error", severity(Severity::Error)),
                ("review", severity(Severity::Review)),
                ("note", severity(Severity::Note)),
            ],
            edits: (set.edits.len() + set.insertions.edits.len()) as u64,
            unwitnessed: (result.unwitnessed_patterns.len() + not_instantiated) as u64,
            declared_bytes: declared.into_values().map(covered).sum(),
            owned_bytes: owned.values().sum(),
            map: workers(&runs, "map")?,
            verify: workers(&runs, "verify")?,
            coordinator_peak_rss,
        })
    }

    pub fn proposed(&self) -> u64 {
        self.units.len() as u64
    }

    pub fn accepted_units(&self) -> u64 {
        self.units.iter().filter(|u| u.left.is_none()).count() as u64
    }

    /// The units left, by cause.
    pub fn left(&self) -> BTreeMap<&'static str, u64> {
        let mut by = BTreeMap::new();
        for c in self.units.iter().filter_map(|u| u.left) {
            *by.entry(c).or_default() += 1;
        }
        by
    }
}

/// The units are `slip reduce`'s groups: a count that differs is an error of
/// this file, never a number to publish.
fn check_against_reduce(set: &EditSet, units: &[Unit]) -> Result<(), String> {
    let refused = |u: &&Unit| {
        set.state == SetState::Refused
            || u.left.is_some_and(|c| Cause::ALL.iter().any(|x| x.name() == c))
    };
    for (name, mine) in [
        ("reduce.groups", units.len()),
        ("reduce.groups.rejected", units.iter().filter(refused).count()),
    ] {
        let c = set.counters.iter().find(|c| c.name == name);
        let theirs = c.ok_or_else(|| format!("the edit set has no counter `{name}`"))?.value;
        if theirs != mine as u64 {
            return Err(format!("{name} is {theirs}, and the map shards hold {mine}"));
        }
    }
    Ok(())
}
