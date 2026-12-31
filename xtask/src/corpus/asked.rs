//! What a run was asked against what it achieved (`spec/harness.md` §6.6.2,
//! design breadth-plan §2 and §4.3): the policy entries `slip migrate run`
//! reports as honoured or held, the registry's witnesses, and verify's proof
//! that the kept keys stayed.
//!
//! Nothing here reads C++. The policy report is the fold's (the summary's
//! `policy`); a witness is bound by the product, `slip units --name`, the
//! fold's own designator index, and looked up by unit id in the summary's
//! `sides`; the kept counts are copied from the verify report's
//! `agreement.kept`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use slip_exec::jobserver::Pool;
use slip_model::json::Value;

/// The most observers one `slip units` selects (`spec/exec.md` §8.8: it parses
/// every one in its own process).
pub const UNITS_SELECTION_MAX: usize = 64;

/// The side a witness asks its entity to end on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Asked {
    /// A registry `moved` witness: every unit it binds is a mover.
    Moved,
    /// A registry `stayed` witness: every unit it binds is a stayer.
    Stayed,
}

impl Asked {
    pub fn name(self) -> &'static str {
        match self {
            Self::Moved => "moved",
            Self::Stayed => "stayed",
        }
    }
}

/// One witness of a target (`bench/targets.toml` `moved` and `stayed`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Witness {
    pub asked: Asked,
    /// The name target, as written in the registry: handed to `slip units
    /// --name` and never read here.
    pub name: String,
}

/// A witness's units and where each ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessResult {
    pub witness: Witness,
    /// The unit ids it binds, sorted.
    pub units: Vec<String>,
    /// Its units that did not end on the side asked, with the side they ended
    /// on: `mover`, `stayer`, or `outside` (neither: no owned unit under
    /// `--from`).
    pub wrong_side: Vec<(String, &'static str)>,
}

impl WitnessResult {
    pub fn ok(&self) -> bool {
        self.wrong_side.is_empty()
    }
}

/// The run's movers and stayers by unit id (the summary's `sides`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sides {
    pub movers: BTreeSet<String>,
    pub stayers: BTreeSet<String>,
}

impl Sides {
    /// The summary's `sides`; `None` when it is `null` (no fold) or absent (a
    /// `slip` that does not write it).
    pub fn from_summary(summary: &Value) -> Result<Option<Self>, String> {
        let sides = match summary.get("sides") {
            None | Some(Value::Null) => return Ok(None),
            Some(v) => v,
        };
        let ids = |field: &str| -> Result<BTreeSet<String>, String> {
            let Some(Value::Array(items)) = sides.get(field) else {
                return Err(format!("migration summary `sides.{field}` is not an array"));
            };
            items
                .iter()
                .map(|v| {
                    v.as_str().map(str::to_owned).ok_or_else(|| {
                        format!("migration summary `sides.{field}` holds a non-string")
                    })
                })
                .collect()
        };
        Ok(Some(Self { movers: ids("movers")?, stayers: ids("stayers")? }))
    }

    fn side(&self, unit: &str) -> &'static str {
        if self.movers.contains(unit) {
            "mover"
        } else if self.stayers.contains(unit) {
            "stayer"
        } else {
            "outside"
        }
    }
}

/// Checks each witness's bound units against the run's sides. A witness
/// that binds no unit is an error naming it: it would pass vacuously.
pub fn check_witnesses(
    bound: &BTreeMap<Witness, BTreeSet<String>>,
    sides: &Sides,
) -> Result<Vec<WitnessResult>, String> {
    let unbound: Vec<String> = bound
        .iter()
        .filter(|(_, units)| units.is_empty())
        .map(|(w, _)| format!("{} `{}`", w.asked.name(), w.name))
        .collect();
    if !unbound.is_empty() {
        return Err(format!(
            "witness(es) binding no unit of the selection's pre-image (`slip units --name`): {}",
            unbound.join(", ")
        ));
    }
    Ok(bound
        .iter()
        .map(|(w, units)| {
            let want = match w.asked {
                Asked::Moved => "mover",
                Asked::Stayed => "stayer",
            };
            let wrong_side = units
                .iter()
                .filter_map(|u| {
                    let side = sides.side(u);
                    (side != want).then(|| (u.clone(), side))
                })
                .collect();
            WitnessResult { witness: w.clone(), units: units.iter().cloned().collect(), wrong_side }
        })
        .collect())
}

/// The `--only` sets that select every observer of `mains` (the selection's
/// main files, in plan order) in batches of at most `max`, as `slip`
/// selects: an observer is selected when its main file contains one of the
/// needles. Each needle is a whole main file; one that also selects other
/// observers counts them in its batch.
pub fn units_batches(mains: &[Vec<u8>], max: usize) -> Result<Vec<Vec<Vec<u8>>>, String> {
    let contains = |hay: &[u8], needle: &[u8]| {
        needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
    };
    let picks = |needle: &[u8]| -> BTreeSet<usize> {
        mains.iter().enumerate().filter(|(_, m)| contains(m, needle)).map(|(i, _)| i).collect()
    };
    let mut batches: Vec<Vec<Vec<u8>>> = Vec::new();
    let mut current: Vec<Vec<u8>> = Vec::new();
    let mut selected: BTreeSet<usize> = BTreeSet::new();
    let mut covered: BTreeSet<usize> = BTreeSet::new();
    for (i, main) in mains.iter().enumerate() {
        if covered.contains(&i) {
            continue;
        }
        let more = picks(main);
        if more.len() > max {
            return Err(format!(
                "`slip units --only {}` selects {} observers, more than {max}",
                String::from_utf8_lossy(main),
                more.len()
            ));
        }
        if selected.union(&more).count() > max {
            batches.push(std::mem::take(&mut current));
            selected.clear();
        }
        current.push(main.clone());
        covered.extend(more.iter().copied());
        selected.extend(more);
    }
    if !current.is_empty() {
        batches.push(current);
    }
    Ok(batches)
}

/// The unit ids of `slip units --fields` lines: the first field, 64
/// hexadecimal digits, or `-` (a TU-local record of no file, no unit id).
pub fn parse_units_fields(stdout: &[u8]) -> Result<BTreeSet<String>, String> {
    let text =
        std::str::from_utf8(stdout).map_err(|_| "`slip units` wrote non-UTF-8".to_owned())?;
    let mut ids = BTreeSet::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let id = line.split('\t').next().unwrap_or_default();
        if id == "-" {
            continue;
        }
        if id.len() != 64 || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(format!("`slip units --fields` line without a unit id: {line}"));
        }
        ids.insert(id.to_owned());
    }
    Ok(ids)
}

/// Binds each witness through `slip units --plan <plan> --store <store>
/// --fields --name <witness>` over every batch of `mains`, one process per
/// witness and batch, at most `max_jobs` at once, each holding a token of
/// `pool`.
#[allow(clippy::too_many_arguments)]
pub fn bind_witnesses(
    slip: &Path,
    store: &Path,
    plan: &str,
    mains: &[Vec<u8>],
    witnesses: &[Witness],
    pool: &Pool,
    max_jobs: usize,
    timeout: Duration,
) -> Result<BTreeMap<Witness, BTreeSet<String>>, String> {
    let batches = units_batches(mains, UNITS_SELECTION_MAX)?;
    let jobs: Vec<(&Witness, &Vec<Vec<u8>>)> =
        witnesses.iter().flat_map(|w| batches.iter().map(move |b| (w, b))).collect();
    let bound: Mutex<BTreeMap<Witness, BTreeSet<String>>> =
        Mutex::new(witnesses.iter().map(|w| (w.clone(), BTreeSet::new())).collect());
    let first_err: Mutex<Option<String>> = Mutex::new(None);
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..max_jobs.max(1).min(jobs.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((w, batch)) = jobs.get(i) else { break };
                    let token = pool.acquire();
                    let r = units_once(slip, store, plan, &w.name, batch, timeout);
                    drop(token);
                    match r {
                        Ok(ids) => bound
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .entry((*w).clone())
                            .or_default()
                            .extend(ids),
                        Err(e) => {
                            first_err
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .get_or_insert(e);
                        }
                    }
                }
            });
        }
    });
    if let Some(e) = first_err.into_inner().unwrap_or_else(PoisonError::into_inner) {
        return Err(e);
    }
    Ok(bound.into_inner().unwrap_or_else(PoisonError::into_inner))
}

fn units_once(
    slip: &Path,
    store: &Path,
    plan: &str,
    name: &str,
    batch: &[Vec<u8>],
    timeout: Duration,
) -> Result<BTreeSet<String>, String> {
    use std::os::unix::ffi::OsStrExt as _;
    let mut args: Vec<OsString> = vec![
        "units".into(),
        "--plan".into(),
        plan.into(),
        "--store".into(),
        store.into(),
        "--fields".into(),
        "--name".into(),
        name.into(),
    ];
    for main in batch {
        args.extend(["--only".into(), std::ffi::OsStr::from_bytes(main).to_owned()]);
    }
    let mut cmd = Command::new(slip);
    cmd.args(&args);
    let done = crate::corpus::migrate::run_verify_child(cmd, "units", timeout)?;
    if done.status.code() != Some(0) {
        return Err(format!(
            "`slip units --name {name}` failed ({}): {}",
            done.status,
            String::from_utf8_lossy(&done.stderr).trim()
        ));
    }
    parse_units_fields(&done.stdout)
}

/// What became of the run's policy (the summary's `policy`): its entries, and
/// those whose every unit ended on the side asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PolicyCounts {
    pub entries: u64,
    pub honoured: u64,
}

/// The summary's `policy`, checked, and its counts; `None` when it is `null`
/// (no fold) or absent.
pub fn policy_counts(summary: &Value) -> Result<Option<(Value, PolicyCounts)>, String> {
    let entries = match summary.get("policy") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::Array(e)) => e,
        Some(_) => return Err("migration summary `policy` is not an array".to_owned()),
    };
    let mut counts = PolicyCounts::default();
    for e in entries {
        let num = |k: &str| {
            e.get(k)
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("migration summary policy entry without `{k}`"))
        };
        let (units, achieved) = (num("units")?, num("achieved")?);
        let held = match e.get("held") {
            Some(Value::Array(h)) => h.len() as u64,
            _ => return Err("migration summary policy entry without `held`".to_owned()),
        };
        if achieved + held != units {
            return Err(format!(
                "migration summary policy entry has {achieved} achieved and {held} held of {units} units"
            ));
        }
        counts.entries += 1;
        counts.honoured += u64::from(held == 0);
    }
    Ok(Some((Value::Array(entries.clone()), counts)))
}

/// Verify's proof that the kept keys stayed (`spec/verify.md` §9.2, the
/// report's `agreement.kept`), counted by key: `held` by some folded
/// observer, `via` (some observer moved it: stale), `unfit`, and `held_0`,
/// held by no folded observer (a triage item, design breadth-plan §4.3
/// limit 1), with those keys and names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeptCounts {
    pub keys: u64,
    pub held: u64,
    pub via: u64,
    pub unfit: u64,
    pub held_0: Vec<(String, Option<String>)>,
}

/// [`KeptCounts`] of a verify report.
pub fn kept_counts(report: &Value) -> Result<KeptCounts, String> {
    let mut c = KeptCounts::default();
    let Some(rows) = report.get("agreement").and_then(|a| a.get("kept")) else {
        return Ok(c);
    };
    let Value::Array(rows) = rows else {
        return Err("verify report `agreement.kept` is not an array".to_owned());
    };
    for row in rows {
        let num = |k: &str| {
            row.get(k)
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("verify report kept row without `{k}`"))
        };
        let key = row
            .get("key")
            .and_then(Value::as_str)
            .ok_or("verify report kept row without `key`")?
            .to_owned();
        let (held, via, unfit) = (num("held")?, num("via")?, num("unfit")?);
        c.keys += 1;
        c.held += u64::from(held > 0);
        c.via += u64::from(via > 0);
        c.unfit += u64::from(unfit > 0);
        if held == 0 {
            let name = match row.get("name") {
                None | Some(Value::Null) => None,
                Some(Value::Str(name)) => Some(name.clone()),
                Some(_) => return Err("verify report kept row whose `name` is not text".to_owned()),
            };
            c.held_0.push((key, name));
        }
    }
    Ok(c)
}

/// The result's `kept` object.
pub fn kept_json(c: &KeptCounts) -> Value {
    let n = |v: u64| Value::Int(i128::from(v));
    Value::Object(vec![
        ("keys".to_owned(), n(c.keys)),
        ("held".to_owned(), n(c.held)),
        ("via".to_owned(), n(c.via)),
        ("unfit".to_owned(), n(c.unfit)),
        ("held_0".to_owned(), n(c.held_0.len() as u64)),
        (
            "held_0_keys".to_owned(),
            Value::Array(
                c.held_0
                    .iter()
                    .map(|(k, name)| {
                        Value::Object(vec![
                            ("key".to_owned(), Value::Str(k.clone())),
                            (
                                "name".to_owned(),
                                name.as_ref().map_or(Value::Null, |s| Value::Str(s.clone())),
                            ),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

/// The result's `witnesses` array.
pub fn witnesses_json(results: &[WitnessResult]) -> Value {
    Value::Array(
        results
            .iter()
            .map(|r| {
                Value::Object(vec![
                    ("name".to_owned(), Value::Str(r.witness.name.clone())),
                    ("asked".to_owned(), Value::Str(r.witness.asked.name().to_owned())),
                    ("ok".to_owned(), Value::Bool(r.ok())),
                    (
                        "units".to_owned(),
                        Value::Array(r.units.iter().cloned().map(Value::Str).collect()),
                    ),
                    (
                        "wrong_side".to_owned(),
                        Value::Array(
                            r.wrong_side
                                .iter()
                                .map(|(u, side)| {
                                    Value::Object(vec![
                                        ("unit".to_owned(), Value::Str(u.clone())),
                                        ("side".to_owned(), Value::Str((*side).to_owned())),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use slip_model::json;

    fn w(asked: Asked, name: &str) -> Witness {
        Witness { asked, name: name.to_owned() }
    }

    fn id(c: char) -> String {
        std::iter::repeat_n(c, 64).collect()
    }

    /// §6.6.2: a witness passes only when every unit it binds ended on its side;
    /// a unit that is neither mover nor stayer fails either kind.
    #[test]
    fn witnesses_pass_only_on_their_side() {
        let sides = Sides {
            movers: [id('a')].into_iter().collect(),
            stayers: [id('b')].into_iter().collect(),
        };
        let bound: BTreeMap<Witness, BTreeSet<String>> = [
            (w(Asked::Moved, "m"), [id('a')].into_iter().collect()),
            (w(Asked::Stayed, "s"), [id('b')].into_iter().collect()),
            (w(Asked::Moved, "m2"), [id('a'), id('b')].into_iter().collect()),
            (w(Asked::Stayed, "s2"), [id('c')].into_iter().collect()),
        ]
        .into_iter()
        .collect();
        let r = check_witnesses(&bound, &sides).unwrap();
        let got: Vec<(&str, bool, Vec<&str>)> = r
            .iter()
            .map(|r| (r.witness.name.as_str(), r.ok(), r.wrong_side.iter().map(|x| x.1).collect()))
            .collect();
        assert_eq!(
            got,
            [
                ("m", true, vec![]),
                ("m2", false, vec!["stayer"]),
                ("s", true, vec![]),
                ("s2", false, vec!["outside"]),
            ]
        );
    }

    /// §6.6.2: a witness that binds nothing is an error naming it, never a pass.
    #[test]
    fn a_witness_binding_nothing_is_an_error_naming_it() {
        let bound: BTreeMap<Witness, BTreeSet<String>> = [
            (w(Asked::Moved, "ok"), [id('a')].into_iter().collect()),
            (w(Asked::Stayed, "llvm::Typo"), BTreeSet::new()),
        ]
        .into_iter()
        .collect();
        let e = check_witnesses(&bound, &Sides::default()).unwrap_err();
        assert!(e.contains("stayed `llvm::Typo`") && !e.contains("`ok`"), "{e}");
    }

    /// §6.6.2: the batches select every observer, at most `max` each, counting
    /// the observers a needle selects besides its own (a main file that is a
    /// substring of another's).
    #[test]
    fn units_batches_cover_every_observer_within_the_bound() {
        let mains: Vec<Vec<u8>> = ["/s/a.cpp", "/s/b.cpp", "/s/c.cpp", "/s/x/a.cpp", "/s/d.cpp"]
            .iter()
            .map(|s| s.as_bytes().to_vec())
            .collect();
        let b = units_batches(&mains, 2).unwrap();
        let text: Vec<Vec<&str>> =
            b.iter().map(|b| b.iter().map(|m| std::str::from_utf8(m).unwrap()).collect()).collect();
        // `/s/a.cpp` does not select `/s/x/a.cpp`; each batch selects at most 2.
        assert_eq!(
            text,
            [vec!["/s/a.cpp", "/s/b.cpp"], vec!["/s/c.cpp", "/s/x/a.cpp"], vec!["/s/d.cpp"]]
        );
        // `a.cpp` selects two observers: it fills a batch of 2 alone.
        let mains: Vec<Vec<u8>> =
            ["b.cpp", "a.cpp", "xa.cpp"].iter().map(|s| s.as_bytes().to_vec()).collect();
        let b = units_batches(&mains, 2).unwrap();
        assert_eq!(b.len(), 2, "{b:?}");
        assert_eq!(b[1], [b"a.cpp".to_vec()], "xa.cpp is covered by a.cpp's batch");
        assert!(units_batches(&mains, 1).is_err(), "a needle selecting more than max");
        assert!(units_batches(&[], 64).unwrap().is_empty());
    }

    /// `slip units --fields` lines: the unit id is the first field; `-` has none.
    #[test]
    fn units_fields_give_unit_ids() {
        let a = id('a');
        let out = format!(
            "{a}\t{a}\tfunction\tdeclared\t-\tl::f\t-\tl::f()\n-\t-\tvar\ttu\t-\t-\t-\tx\n"
        );
        assert_eq!(parse_units_fields(out.as_bytes()).unwrap(), [a].into_iter().collect());
        assert!(parse_units_fields(b"abc\tfunction\n").is_err());
    }

    /// §6.6.2: the kept counts are verify's per key, copied: held by some
    /// observer, via (stale), and held by none, listed.
    #[test]
    fn kept_counts_copy_the_report() {
        let report = json::parse(
            br#"{"agreement":{"rules":1,"kept":[
                {"key":"k1","name":"a","held":3,"via":0,"unfit":0},
                {"key":"k2","name":null,"held":0,"via":0,"unfit":0},
                {"key":"k3","name":"c","held":1,"via":2,"unfit":0}]}}"#,
        )
        .unwrap();
        let c = kept_counts(&report).unwrap();
        assert_eq!((c.keys, c.held, c.via, c.unfit), (3, 2, 1, 0));
        assert_eq!(c.held_0, [("k2".to_owned(), None)]);
        assert_eq!(kept_counts(&json::parse(b"{}").unwrap()).unwrap(), KeptCounts::default());
        let bad = json::parse(br#"{"agreement":{"kept":[{"key":"k"}]}}"#).unwrap();
        assert!(kept_counts(&bad).is_err());
        // A name of another type is not a key without one (WP-562).
        let bad = br#"{"agreement":{"kept":[{"key":"k","name":3,"held":0,"via":0,"unfit":0}]}}"#;
        assert!(kept_counts(&json::parse(bad).unwrap()).unwrap_err().contains("`name`"));
    }

    /// The summary's policy: an entry is honoured when no unit was held; the
    /// counts must add up.
    #[test]
    fn policy_counts_count_honoured_entries() {
        let s = json::parse(
            br#"{"policy":[
              {"entry":"stay l::s","units":1,"achieved":1,"held":[]},
              {"entry":"moves l::f","units":2,"achieved":1,"held":[{"unit":"u","rule":"S6","arm":"pin"}]}]}"#,
        )
        .unwrap();
        let (_, c) = policy_counts(&s).unwrap().unwrap();
        assert_eq!(c, PolicyCounts { entries: 2, honoured: 1 });
        assert!(policy_counts(&json::parse(br#"{"policy":null}"#).unwrap()).unwrap().is_none());
        let bad = json::parse(br#"{"policy":[{"units":2,"achieved":2,"held":[{}]}]}"#).unwrap();
        assert!(policy_counts(&bad).is_err());
    }
}
