use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVE_FALLBACK, BasisRoot, DirectiveFallback, FACT_KIND_ORDINARY_LOOKUP,
    FactBlob, LookupHoldsFact, PinsPart, UnitRef,
};
use slip_model::transform::Transform;
use slip_model::{Digest, Phase, Plan, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, Derived, FoldOptions, NoFiles, ProbeOrdinary, Wraps, fold};

const PLAN: &str = "84754e0851be40b60377566ced860e26cbc0076e61534a1bad85ba1e56136c98";
const TRANSFORM: &str = "89b4493e20bb94b03ad8e73de296f737401ae2a32d593dbc55605862e71ee461";

struct Survey<'a> {
    store: &'a Store,
    plan: Digest,
    observers: Vec<Digest>,
}

impl Shards for Survey<'_> {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        self.store
            .read_shard(&self.plan, Phase::Map, 0, &self.observers[index])
            .map_err(|error| error.to_string())
    }
    fn len(&self) -> usize {
        self.observers.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.observers[index]
    }
}

struct Blobs<'a>(&'a Store);

impl BlobStore for Blobs<'_> {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        self.0.read_blob(id).map_err(|error| error.to_string())
    }
}

type Site = (Vec<u8>, u64);
type Pair = (UnitRef, UnitRef);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Reading {
    reader: Digest,
    role: String,
    keep: [String; 6],
    witnessed: bool,
}

impl Reading {
    fn class(&self, witnessed: bool) -> (&'static str, &str) {
        let classes = ["K1", "K2", "K3", "K4", "K5", "K6"];
        if let Some((i, reason)) =
            self.keep.iter().enumerate().find(|(i, s)| *s != "-" && !(*i == 5 && witnessed))
        {
            (classes[i], reason)
        } else if witnessed {
            ("R-W", "-")
        } else {
            ("R-U", "-")
        }
    }
}

fn unhex(s: &str) -> Vec<u8> {
    assert_eq!(s.len() % 2, 0);
    s.as_bytes()
        .chunks_exact(2)
        .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
        .collect()
}

fn unit(s: &str) -> UnitRef {
    match s {
        "fixed" => UnitRef::Fixed,
        "pinned" => UnitRef::Pinned,
        _ => UnitRef::Keyed(Digest::from_hex(s).unwrap()),
    }
}

struct Census {
    rows: BTreeMap<(Site, Pair), BTreeSet<Reading>>,
    witnesses: BTreeSet<(Site, String)>,
    sites: BTreeSet<Site>,
}

impl Census {
    fn load(path: &Path, basis: &BasisRoot) -> Self {
        let mut rows = BTreeMap::<_, BTreeSet<_>>::new();
        let mut witnesses = BTreeSet::new();
        let mut sites = BTreeSet::new();
        let mut checked = BTreeSet::new();
        let mut complete = false;
        for line in BufReader::new(fs::File::open(path).unwrap()).lines() {
            let line = line.unwrap();
            let fields: Vec<_> = line.split('\t').collect();
            match fields.as_slice() {
                ["row", reader, file, site, holder, found, role, k1, k2, k3, k4, k5, seen] => {
                    let witnessed = *seen == "1";
                    let site = (unhex(file), site.parse().unwrap());
                    let pair = (unit(holder), unit(found));
                    let reader = Digest::from_hex(reader).unwrap();
                    assert!(basis.observers.binary_search(&reader).is_ok());
                    sites.insert(site.clone());
                    if witnessed {
                        witnesses.insert((site.clone(), (*role).to_owned()));
                    }
                    let keep = [
                        *k1,
                        *k2,
                        *k3,
                        if *k4 == "1" { "outside_using_shadow" } else { "-" },
                        if *k5 == "1" { "typed_template_id" } else { "-" },
                        if *role == "named" && !witnessed {
                            "unwitnessed_named_proxy"
                        } else {
                            "-"
                        },
                    ]
                    .map(str::to_owned);
                    let row = Reading { reader, role: (*role).to_owned(), keep, witnessed };
                    rows.entry((site, pair)).or_default().insert(row);
                }
                ["witness", reader, file, site, role] => {
                    let reader = Digest::from_hex(reader).unwrap();
                    assert!(basis.observers.binary_search(&reader).is_ok());
                    witnesses.insert(((unhex(file), site.parse().unwrap()), (*role).to_owned()));
                }
                ["checked", reader] => assert!(checked.insert(Digest::from_hex(reader).unwrap())),
                ["complete", exact, "151"] => {
                    assert_eq!(*exact, basis.root_digest().to_string());
                    complete = true;
                }
                _ => panic!("unrecognized scan row: {line}"),
            }
        }
        assert!(complete);
        assert_eq!(checked, basis.observers.iter().copied().collect());
        Self { rows, witnesses, sites }
    }

    fn witnessed(&self, site: &Site, role: &str) -> bool {
        self.witnesses.contains(&(site.clone(), role.to_owned()))
    }

    fn count(&self) {
        let mut readers = BTreeMap::<_, usize>::new();
        let mut folded = BTreeMap::<_, usize>::new();
        let mut by_site = BTreeMap::<(Site, String), BTreeSet<_>>::new();
        for ((site, _), rows) in &self.rows {
            let mut pair_classes = BTreeSet::new();
            for row in rows {
                let (class, reason) = row.class(row.witnessed);
                let labels = (row.role.clone(), class, reason.to_owned());
                *readers.entry((row.reader, labels)).or_default() += 1;
                let (class, reason) = row.class(self.witnessed(site, &row.role));
                pair_classes.insert((row.role.clone(), class, reason.to_owned()));
                by_site
                    .entry((site.clone(), row.role.clone()))
                    .or_default()
                    .insert((class, reason.to_owned()));
            }
            for labels in pair_classes {
                *folded.entry(labels).or_default() += 1;
            }
        }
        let mut totals = BTreeMap::<_, usize>::new();
        for ((reader, (role, class, reason)), count) in readers {
            println!("observer\t{reader}\t{role}\t{class}\t{reason}\t{count}");
            *totals.entry((role, class, reason)).or_default() += count;
        }
        for ((role, class, reason), count) in totals {
            println!("census\tincidence\t{role}\t{class}\t{reason}\t{count}");
        }
        for ((role, class, reason), count) in folded {
            println!("census\tsite_candidate\t{role}\t{class}\t{reason}\t{count}");
        }
        let mut site_counts = BTreeMap::<_, usize>::new();
        for ((_, role), classes) in by_site {
            for (class, reason) in classes {
                *site_counts.entry((role.clone(), class, reason)).or_default() += 1;
            }
        }
        for ((role, class, reason), count) in site_counts {
            println!("census\tsite\t{role}\t{class}\t{reason}\t{count}");
        }
    }

    fn retained(&self, variant: Variant) -> ProbeOrdinary {
        let mut rows = HashSet::new();
        for ((site, (holder, found)), readers) in &self.rows {
            let (file, offset) = site;
            let keep = |row: &Reading| variant.keep(row, self.witnessed(site, &row.role));
            if readers.iter().any(&keep) {
                rows.insert((file.clone(), *holder, *found));
                if matches!(variant, Variant::V1 | Variant::V2)
                    && let (UnitRef::Keyed(holder), UnitRef::Keyed(found)) = (holder, found)
                {
                    let classes = readers
                        .iter()
                        .filter(|r| keep(r))
                        .map(|r| r.class(self.witnessed(site, &r.role)).0)
                        .collect::<BTreeSet<_>>();
                    let file = Path::new(std::ffi::OsStr::from_bytes(file));
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    println!(
                        "kept\t{}\t{holder}\t{found}\t{name}\t{offset}\t{classes:?}",
                        variant.name()
                    );
                }
            }
        }
        rows
    }
}

#[derive(Clone, Copy)]
enum Variant {
    V1,
    V2,
    V3,
    V4,
    Only(usize),
}

impl Variant {
    fn name(self) -> String {
        match self {
            Self::Only(index) => format!("only-K{}", index + 1),
            Self::V1 => "V1".to_owned(),
            Self::V2 => "V2".to_owned(),
            Self::V3 => "V3".to_owned(),
            Self::V4 => "V4".to_owned(),
        }
    }

    fn keep(self, row: &Reading, witnessed: bool) -> bool {
        let hold = |index: usize| row.keep[index] != "-" && !(index == 5 && witnessed);
        if let Self::Only(index) = self {
            return hold(index);
        }
        // V3 intentionally relaxes the no-witness named-call proxy as well.
        // V4 asks what could happen if K1 evidence alone were filled in.
        (0..6).any(|index| hold(index) && !matches!((self, index), (Self::V4, 0) | (Self::V3, 5)))
            || (!witnessed
                && match self {
                    Self::V1 => true,
                    Self::V2 | Self::V4 => row.role == "named",
                    Self::V3 => false,
                    Self::Only(_) => unreachable!(),
                })
    }
}

fn original_rows(survey: &Survey<'_>) -> ProbeOrdinary {
    let blobs = (0..survey.len())
        .flat_map(|i| {
            Shard::from_bytes(&survey.open(i).unwrap().unwrap()).unwrap().facts.unwrap().blobs
        })
        .collect::<BTreeSet<_>>();
    let mut out = HashSet::new();
    for id in blobs {
        let blob = FactBlob::from_bytes(&survey.store.read_blob(&id).unwrap().unwrap()).unwrap();
        for fact in blob.rows.iter().filter(|r| r.kind == FACT_KIND_ORDINARY_LOOKUP) {
            for row in LookupHoldsFact::from_ordinary_lookup_bytes(&fact.payload).unwrap().rows {
                out.insert((blob.file.clone(), row.holder.unwrap(), row.routes[0].found));
            }
        }
    }
    out
}

fn main() {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [store, scan] = args.as_slice() else {
        panic!("usage: replay MIGRATE_STORE SCAN.tsv");
    };
    let store = Store::open(Path::new(store), Access::Shared).unwrap();
    let basis = BasisRoot::from_bytes(&fs::read(store.root().join("basis.7")).unwrap()).unwrap();
    assert!(
        fs::read_to_string(store.root().join("frozen-explain.7"))
            .unwrap()
            .lines()
            .all(|line| line.starts_with("totals\t"))
    );
    let plan_id = Digest::from_hex(PLAN).unwrap();
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).unwrap()).unwrap();
    assert!(plan.closed_world && plan.observers.len() == 151);
    let transform = Transform::from_bytes(
        &fs::read(store.root().join("transforms").join(format!("{TRANSFORM}.trfm"))).unwrap(),
    )
    .unwrap();
    assert_eq!(basis.observers.len(), 151);
    let survey = Survey { store: &store, plan: plan_id, observers: basis.observers.clone() };
    let pins = PinsPart::from_bytes(&store.read_blob(&basis.pins).unwrap().unwrap()).unwrap().pins;
    assert_eq!(pins.len(), 486);
    let fallback = basis
        .extensions
        .iter()
        .find(|x| x.kind == BASIS_EXT_DIRECTIVE_FALLBACK)
        .map(|x| DirectiveFallback::from_bytes(&x.payload).unwrap())
        .unwrap_or_default();
    let run = |selection_coverage, rows| {
        let mut options = FoldOptions::new(
            basis.rule.clone(),
            transform.ownership.clone(),
            Wraps::Wired,
            Derived::Unwired,
        );
        options.unlisted_readonly = true;
        options.policy.clone_from(&basis.policy);
        options.pins.clone_from(&pins);
        options.directive_fallback.clone_from(&fallback);
        options.selection_coverage = selection_coverage;
        options.probe_ordinary = rows;
        fold(&survey, &Blobs(&store), &NoFiles, &mut options).unwrap()
    };
    let matched = run(true, None);
    assert_eq!(matched.root_digest, basis.root_digest());
    assert_eq!(matched.mover_units.len(), 1746);
    assert_eq!(matched.stayer_units.len(), 1091);
    println!(
        "prototype\t{}\t{}\t{}",
        matched.root_digest,
        matched.mover_units.len(),
        matched.stayer_units.len()
    );
    let original = original_rows(&survey);
    let census = Census::load(Path::new(scan), &basis);
    let observed: ProbeOrdinary = census
        .rows
        .keys()
        .map(|((file, _), (holder, found))| (file.clone(), *holder, *found))
        .collect();
    assert!(observed == original, "raw census and original rows do not cover the same pairs");
    println!("observed\t{}\t{}\t{}", observed.len(), census.rows.len(), census.sites.len());
    census.count();
    let baseline = run(false, None);
    let old_movers = baseline.mover_units.iter().copied().collect::<BTreeSet<_>>();
    let old_stayers = baseline.stayer_units.iter().copied().collect::<BTreeSet<_>>();
    let result = |label: &str, answer: slip_reduce::fold::FoldOutput, retained| {
        let movers = answer.mover_units.into_iter().collect::<BTreeSet<_>>();
        println!(
            "result\t{label}\t{}\t{}\t{}\t{}\t{}\t{retained}",
            answer.root_digest,
            movers.len(),
            answer.stayer_units.len(),
            movers.intersection(&old_stayers).count(),
            old_movers.difference(&movers).count()
        );
        if matches!(label, "V1" | "V2") {
            for key in answer.stayer_units {
                println!("owned-stayer\t{label}\t{key}");
            }
            for why in answer.stay_why {
                let file = why
                    .at
                    .as_ref()
                    .and_then(|(p, _)| p.rsplit(|b| *b == b'/').next())
                    .unwrap_or(&[]);
                let at = why.at.as_ref().map_or(0, |(_, at)| *at);
                let via = why.via.iter().map(|(k, _)| k.to_string()).collect::<Vec<_>>().join(",");
                println!(
                    "witness\t{label}\t{}\t{:?}\t{}\t{via}\t{}\t{at}\t{:?}",
                    why.key,
                    why.rule,
                    why.arm,
                    String::from_utf8_lossy(file),
                    why.name
                );
            }
        }
    };
    result("V0", baseline, observed.len());
    for variant in [Variant::V1, Variant::V2, Variant::V3, Variant::V4]
        .into_iter()
        .chain((0..6).map(Variant::Only))
    {
        let name = variant.name();
        let allowed = census.retained(variant);
        let count = allowed.len();
        eprintln!("c6-variant\t{name}");
        result(&name, run(false, Some(allowed)), count);
    }
}
