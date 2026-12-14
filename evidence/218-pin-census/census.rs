//! Decode a kept migration store, find candidate S6 pins and replay the
//! exact observers that emitted their lookup refusals. WP-218 probe only.

use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, Write},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
};

use slip_exec::worker::{FRAME_MAX, Job, ToCoordinator, ToWorker, read_frame, write_frame};
use slip_model::edits::{PinSite, Place, Reason};
use slip_model::editset::{Cause, EditSet};
use slip_model::json::{self, Value};
use slip_model::{Digest, FileRef, Observer, Phase, Plan, Shard, Status};

const CODE: &str = "admit_image_lookup_failed";
const CLASS: &str = "spell_rejected";
const NOTE: &[u8] = b"spell_rejected: admit_image_lookup_failed";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Site {
    path: Vec<u8>,
    lo: u64,
    hi: u64,
}

fn site_of(files: &[FileRef], place: Place) -> Site {
    Site {
        path: files[usize::try_from(place.file).unwrap()].path.clone(),
        lo: place.lo,
        hi: place.hi,
    }
}

fn read_json(path: &Path) -> Value {
    json::parse(&fs::read(path).unwrap()).unwrap()
}

fn parse_digest(text: &str) -> Digest {
    Digest::from_hex(text).unwrap()
}

fn digest(value: &Value, field: &str) -> Digest {
    parse_digest(value.get(field).and_then(Value::as_str).unwrap())
}

fn store_file(store: &Path, plan: Digest, round: u64, observer: Digest) -> PathBuf {
    store
        .join("shards")
        .join(plan.to_string())
        .join(format!("map.{round}"))
        .join(format!("{observer}.shard"))
}

fn tab_columns(line: &str) -> impl Iterator<Item = &str> {
    line.split('\t')
}

struct Witness {
    keys: BTreeMap<Digest, Vec<String>>,
    display: BTreeSet<String>,
    expected_readers: u64,
    first: BTreeSet<Digest>,
    actual: BTreeSet<Digest>,
}

impl Witness {
    fn new() -> Self {
        Self {
            keys: BTreeMap::new(),
            display: BTreeSet::new(),
            expected_readers: 0,
            first: BTreeSet::new(),
            actual: BTreeSet::new(),
        }
    }
}

fn final_s6(store: &Path, round: u64) -> BTreeMap<Digest, String> {
    let contents = fs::read_to_string(store.join(format!("stay-explain.{round}"))).unwrap();
    contents
        .lines()
        .filter_map(|line| {
            let mut row = tab_columns(line);
            if row.next()? != "S6" || row.next()? != "pin" {
                return None;
            }
            let name = row.next()?.to_owned();
            Some((parse_digest(row.next()?), name))
        })
        .collect()
}

fn adopted_sites(
    store: &Path,
    summary: &Value,
    final_pins: &BTreeMap<Digest, String>,
) -> (BTreeMap<(u64, Site), Witness>, BTreeMap<(u64, Digest), Digest>) {
    let mut earlier = BTreeSet::new();
    let mut out = BTreeMap::new();
    let mut bases = BTreeMap::new();
    for round in summary.get("rounds").and_then(Value::as_array).unwrap() {
        let ordinal = round.get("round").and_then(Value::as_u64).unwrap();
        let added = round.get("pins_added").and_then(Value::as_u64).unwrap();
        if added == 0 {
            continue;
        }
        let capture = fs::read_to_string(store.join(format!("wp218-adopted.{ordinal}.tsv"))).ok();
        let mut deferred = BTreeSet::new();
        let mut first_admissions = BTreeMap::new();
        if let Some(capture) = &capture {
            for mut row in capture.lines().map(tab_columns) {
                match row.next() {
                    Some("key") => {
                        let key = parse_digest(row.next().unwrap());
                        let classes: Vec<_> = row.map(str::to_owned).collect();
                        if final_pins.contains_key(&key)
                            && classes.iter().any(|c| c == &format!("{CLASS}:{CODE}"))
                        {
                            first_admissions.insert(key, classes);
                        }
                    }
                    Some("deferred") => {
                        let path = row.next().unwrap().as_bytes().to_vec();
                        let lo = row.next().unwrap().parse().unwrap();
                        let hi = row.next().unwrap().parse().unwrap();
                        deferred.insert(Site { path, lo, hi });
                    }
                    _ => panic!("unsupported captured row in round {ordinal}"),
                }
            }
        } else {
            let ledger = fs::read_to_string(store.join(format!("pins-explain.{ordinal}"))).unwrap();
            for mut row in ledger.lines().map(tab_columns) {
                if row.next() != Some("pin") {
                    continue;
                }
                let key = parse_digest(row.next().unwrap());
                let _site_count = row.next().unwrap();
                let classes: Vec<_> = row
                    .next()
                    .unwrap()
                    .strip_prefix("classes=")
                    .unwrap()
                    .split(',')
                    .map(str::to_owned)
                    .collect();
                if earlier.insert(key)
                    && final_pins.contains_key(&key)
                    && classes.iter().any(|c| c == CLASS)
                {
                    first_admissions.insert(key, classes);
                }
            }
        }
        let set_id = digest(round, "edit_set_id");
        let set = EditSet::from_bytes(
            &fs::read(store.join("edits").join(format!("{set_id}.edts"))).unwrap(),
        )
        .unwrap();
        let mut codes = BTreeMap::<Place, BTreeSet<&[u8]>>::new();
        let mut exact_notes = BTreeMap::new();
        for note in &set.reports {
            if let Some(place) = note.report.place
                && note.report.message.starts_with(b"spell_rejected: ")
            {
                codes.entry(place).or_default().insert(note.report.message.as_slice());
                if note.report.message == NOTE {
                    exact_notes.insert(place, note);
                }
            }
        }
        for refusal in &set.refusals {
            if refusal.cause != Cause::SiteRefused || refusal.reason != Reason::SpellRejected {
                continue;
            }
            let place = Place { file: refusal.file.unwrap(), lo: refusal.lo, hi: refusal.hi };
            let Some(note) = exact_notes.get(&place) else { continue };
            let site = site_of(&set.files, place);
            if codes[&place].len() != 1
                || (refusal.macro_site.is_none() && deferred.contains(&site))
            {
                continue;
            }
            let keys: BTreeMap<_, _> = set
                .pins_of(PinSite::Range(place))
                .unwrap_or_default()
                .iter()
                .filter_map(|key| first_admissions.get(key).map(|class| (*key, class.clone())))
                .collect();
            if keys.is_empty() {
                continue;
            }
            let witness = out.entry((ordinal, site)).or_insert_with(Witness::new);
            witness.keys.extend(keys);
            witness.display.extend(refusal.display.iter().cloned());
            witness.expected_readers = note.observers;
            witness.first.extend(note.first.iter().copied());
            for &observer in &witness.first {
                bases.insert((ordinal, observer), digest(round, "basis_id"));
            }
        }
    }
    (out, bases)
}

fn replay(
    slip: &Path,
    store: &Path,
    plan: Digest,
    roots: &[&str; 2],
    transform: Digest,
    files: Digest,
    out: &Path,
    ordinal: u64,
    observer: &Observer,
    basis: Digest,
) {
    let replay_round = u64::MAX - 100 + ordinal;
    let scratch = out.join(format!("round-{ordinal}"));
    fs::create_dir_all(&scratch).unwrap();
    let log = fs::File::create(scratch.join(format!("{}.trace", observer.id))).unwrap();
    let job = Job {
        store: store.as_os_str().as_bytes().to_vec(),
        plan,
        phase: Phase::Map,
        round: replay_round,
        observer: observer.clone(),
        transform: None,
        post: None,
        files: Some(files),
    };
    let mut child = Command::new(slip)
        .env("SLIP_HARNESS", "1")
        .env("SLIP_PROBE_WP218_ADMIT", "1")
        .args([
            "__worker",
            "--worker-jobs",
            "1",
            "--worker-stack",
            "33554432",
            "--survey-from",
            roots[0],
            "--survey-to",
            roots[1],
            "--migrate-basis",
            &basis.to_string(),
            "--migrate-transform",
            &transform.to_string(),
            "--migrate-sites-dir",
            scratch.to_str().unwrap(),
            "--migrate-judge-sites",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::from(log))
        .spawn()
        .unwrap();
    write_frame(&mut child.stdin.take().unwrap(), &ToWorker::Job(Box::new(job)).encode()).unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let ready = read_frame(&mut stdout, FRAME_MAX).unwrap().unwrap();
    assert!(matches!(ToCoordinator::decode(&ready).unwrap(), ToCoordinator::Ready { .. }));
    let result = read_frame(&mut stdout, FRAME_MAX).unwrap().unwrap();
    assert!(child.wait().unwrap().success());
    let result = ToCoordinator::decode(&result).unwrap();
    assert!(matches!(result, ToCoordinator::Done { .. }), "round {ordinal}: {result:?}");

    let mut actual =
        Shard::from_bytes(&fs::read(store_file(store, plan, replay_round, observer.id)).unwrap())
            .unwrap();
    let expected =
        Shard::from_bytes(&fs::read(store_file(store, plan, ordinal, observer.id)).unwrap())
            .unwrap();
    assert_eq!(actual.outcome.status, Status::Ok, "{} round {ordinal}", observer.id);
    // Ignore only the reserved replay round and the running-image build stamp.
    // All input identities and edit/pin sections must match exactly.
    actual.round = ordinal;
    actual.made_by.clone_from(&expected.made_by);
    assert!(actual.inputs == expected.inputs, "changed inputs for {} round {ordinal}", observer.id);
    assert!(actual.edits == expected.edits, "changed edits for {} round {ordinal}", observer.id);
    assert!(actual.pins == expected.pins, "changed pins for {} round {ordinal}", observer.id);
    println!("checked\t{ordinal}\t{}", observer.id);
}

fn main() {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    let [run, out, rest @ ..] = args.as_slice() else {
        panic!("usage: wp218census KEPT_RUN OUTPUT [PROBE_SLIP [WORKERS]]");
    };
    fs::create_dir_all(out).unwrap();
    let store = fs::canonicalize(run.join("migrate-store")).unwrap();
    let summary = read_json(&run.join("summary.json"));
    let plan_id = digest(&summary, "plan");
    let plan =
        Plan::from_bytes(&fs::read(store.join("plans").join(format!("{plan_id}.plan"))).unwrap())
            .unwrap();
    let last = summary.get("rounds_run").and_then(Value::as_u64).unwrap();
    let final_pins = final_s6(&store, last);
    let (mut witnesses, mut bases) = adopted_sites(&store, &summary, &final_pins);
    let mut keys = BTreeMap::new();
    let mut rows = fs::File::create(out.join("key-sites.tsv")).unwrap();
    writeln!(rows, "round\tkey\tunit\tpath\tlo\thi\trefusal\treaders\tkey_classes").unwrap();
    for ((round, site), witness) in &witnesses {
        let path = String::from_utf8_lossy(&site.path);
        let display = witness.display.iter().map(String::as_str).collect::<Vec<_>>().join(" + ");
        for (key, classes) in &witness.keys {
            keys.insert(*key, classes);
            let unit = &final_pins[key];
            writeln!(
                rows,
                "{round}\t{key}\t{unit}\t{path}\t{}\t{}\t{display}\t{}\t{}",
                site.lo,
                site.hi,
                witness.expected_readers,
                classes.join("|")
            )
            .unwrap();
        }
    }
    let exact = summary.get("rounds").and_then(Value::as_array).unwrap().iter().all(|round| {
        let ordinal = round.get("round").and_then(Value::as_u64).unwrap();
        let added = round.get("pins_added").and_then(Value::as_u64).unwrap();
        added == 0 || store.join(format!("wp218-adopted.{ordinal}.tsv")).is_file()
    });
    let code = format!("{CLASS}:{CODE}");
    let expected = summary.get("stayer_census").and_then(|value| value.get("pinned_by_class"));
    let pure = expected.and_then(|table| table.get(&code)).and_then(Value::as_u64).unwrap_or(0);
    let roster = if exact {
        assert_eq!(keys.values().filter(|classes| classes.len() == 1).count() as u64, pure);
        "captured"
    } else {
        "candidate"
    };
    println!("{} {roster} keys, {} sites, summary pure count {pure}", keys.len(), witnesses.len());

    let first_round = summary.get("rounds").and_then(Value::as_array).unwrap().first().unwrap();
    let set_id = digest(first_round, "edit_set_id");
    let set =
        EditSet::from_bytes(&fs::read(store.join("edits").join(format!("{set_id}.edts"))).unwrap())
            .unwrap();
    let roots = [
        summary.get("from").and_then(Value::as_str).unwrap(),
        summary.get("to").and_then(Value::as_str).unwrap(),
    ];
    let by_round: BTreeMap<u64, Digest> =
        bases.iter().map(|(&(round, _), &basis)| (round, basis)).collect();
    let mut originals = BTreeMap::new();
    for &round in by_round.keys() {
        for observer in &plan.observers {
            let path = store_file(&store, plan_id, round, observer.id);
            let bytes = match fs::read(path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => panic!("original shard: {error}"),
            };
            let shard = Shard::from_bytes(&bytes).unwrap();
            let Some(edits) = shard.edits else { continue };
            for note in &edits.reports {
                if note.message == NOTE
                    && let Some(place) = note.place
                    && let Some(witness) = witnesses.get_mut(&(round, site_of(&edits.files, place)))
                {
                    witness.actual.insert(observer.id);
                    bases.insert((round, observer.id), by_round[&round]);
                    let made = shard.made_by.as_ref().unwrap();
                    originals.insert((round, observer.id), (observer, made.files));
                }
            }
        }
    }
    let mut coverage = fs::File::create(out.join("site-coverage.tsv")).unwrap();
    writeln!(coverage, "round\tpath\tlo\thi\trecorded\tmatched\tfirst_matched").unwrap();
    for ((round, site), witness) in &witnesses {
        writeln!(
            coverage,
            "{round}\t{}\t{}\t{}\t{}\t{}\t{}",
            String::from_utf8_lossy(&site.path),
            site.lo,
            site.hi,
            witness.expected_readers,
            witness.actual.len(),
            witness.first.is_subset(&witness.actual),
        )
        .unwrap();
    }
    let mut site_observers = fs::File::create(out.join("site-observers.tsv")).unwrap();
    writeln!(site_observers, "round\tpath\tlo\thi\tobserver").unwrap();
    for ((round, site), witness) in &witnesses {
        let path = String::from_utf8_lossy(&site.path);
        for observer in &witness.actual {
            writeln!(site_observers, "{round}\t{path}\t{}\t{}\t{observer}", site.lo, site.hi)
                .unwrap();
        }
    }
    println!("{} exact observer/round replays", originals.len());
    let Some(slip) = rest.first() else { return };
    let workers = rest
        .get(1)
        .and_then(|value| value.to_str())
        .map_or(1, |value| value.parse::<usize>().unwrap());
    assert!(workers > 0 && workers <= 32);
    let only = env::var_os("SLIP_PROBE_WP218_REPLAY_OBSERVERS").map(|path| {
        fs::read_to_string(path)
            .expect("selected observation list")
            .lines()
            .map(|line| {
                let (round, id) = line.split_once('\t').expect("round and observer");
                (round.parse().expect("round"), parse_digest(id))
            })
            .collect::<BTreeSet<_>>()
    });
    if let Some(only) = &only {
        assert!(only.iter().all(|key| originals.contains_key(key)));
        println!("{} selected observer/round replays", only.len());
    }
    let tasks: Vec<_> = originals
        .into_iter()
        .filter(|(key, _)| only.as_ref().is_none_or(|only| only.contains(key)))
        .collect();
    let next = AtomicUsize::new(0);
    let slip = fs::canonicalize(slip).unwrap();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(&((round, id), (observer, files))) =
                    tasks.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    replay(
                        &slip,
                        &store,
                        plan_id,
                        &roots,
                        set.transform,
                        files,
                        out,
                        round,
                        observer,
                        bases[&(round, id)],
                    );
                }
            });
        }
    });
}
