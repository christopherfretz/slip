use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_model::designator::DesignatorHow;
use slip_model::hash::content_digest;
use slip_model::keys::KeyKind;
use slip_model::migrate::{
    BASIS_EXT_DIRECTIVE_FALLBACK, BasisRoot, DirectiveFallback, FACT_KIND_LOOKUP_HOLDS,
    FACT_KIND_ORDINARY_LOOKUP, FACT_KIND_OWNERSHIP, FactBlob, HoldClass, HoldRoute, HoldRow,
    LookupHoldsFact, OwnershipEntry, OwnershipFact, PinsPart, RouteKind, UnitRef, local_unit_key,
};
use slip_model::{Digest, Phase, Plan, Shard, Transform};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, Derived, FoldOptions, FoldOutput, NoFiles, Wraps, fold};

struct Survey {
    shards: Vec<Shard>,
}

impl Shards for Survey {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.shards[index].to_bytes()))
    }

    fn len(&self) -> usize {
        self.shards.len()
    }

    fn observer(&self, index: usize) -> Digest {
        self.shards[index].observer
    }
}

struct Blobs<'a> {
    store: &'a Store,
    replacements: HashMap<Digest, Vec<u8>>,
}

impl BlobStore for Blobs<'_> {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        match self.replacements.get(id) {
            Some(bytes) => Ok(Some(bytes.clone())),
            None => self.store.read_blob(id).map_err(|error| error.to_string()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Variant {
    Control,
    B1,
    B2,
    B3,
}

impl Variant {
    fn name(self) -> &'static str {
        match self {
            Self::Control => "control",
            Self::B1 => "B1",
            Self::B2 => "B2",
            Self::B3 => "B3",
        }
    }

    fn cuts(self, kind: u64, row: &HoldRow) -> bool {
        match kind {
            FACT_KIND_ORDINARY_LOOKUP => self >= Self::B1,
            FACT_KIND_LOOKUP_HOLDS if row.class == HoldClass::HReach => self >= Self::B3,
            FACT_KIND_LOOKUP_HOLDS => self >= Self::B2,
            _ => false,
        }
    }
}

#[derive(PartialEq, Eq)]
struct Candidate {
    scope: Vec<Vec<u8>>,
    name: Vec<u8>,
}

#[derive(Default)]
struct Entities {
    candidates: HashMap<Digest, Candidate>,
    held: HashMap<Digest, &'static str>,
}

impl Entities {
    fn record(&mut self, key: Digest, entity: OwnershipEntry) {
        let candidate = candidate_name(entity);
        match candidate {
            Ok(candidate) if self.candidates.get(&key).is_none_or(|old| *old == candidate) => {
                self.candidates.entry(key).or_insert(candidate);
            }
            Ok(_) => {
                self.held.insert(key, "conflicting_designators");
            }
            Err(reason) => {
                self.held.entry(key).or_insert(reason);
            }
        }
    }

    fn classify(&self, found: UnitRef) -> Result<(Digest, &Candidate), &'static str> {
        let UnitRef::Keyed(key) = found else {
            return Err("fixed_or_keyless_candidate");
        };
        if let Some(reason) = self.held.get(&key) {
            return Err(reason);
        }
        self.candidates.get(&key).map(|candidate| (key, candidate)).ok_or("missing_designator")
    }
}

fn candidate_name(entity: OwnershipEntry) -> Result<Candidate, &'static str> {
    if !entity.is_unit {
        return Err("not_namespace_unit");
    }
    if matches!(entity.kind, KeyKind::UsingDeclaration | KeyKind::UsingShadow) {
        return Err("using_declaration");
    }
    if !matches!(entity.kind, KeyKind::Function | KeyKind::FunctionTemplate) {
        return Err("not_function");
    }
    let designator = entity.designator.ok_or("missing_designator")?;
    if designator.scope.iter().any(|seg| seg.unnamed) {
        return Err("unnamed_namespace");
    }
    if designator.how != DesignatorHow::Declared || designator.scope.is_empty() {
        return Err("not_namespace_declaration");
    }
    Ok(Candidate {
        scope: designator.scope.into_iter().map(|seg| seg.name).collect(),
        name: designator.spelling,
    })
}

type Cut = (Vec<u8>, u64, Option<UnitRef>, HoldClass, Vec<HoldRoute>);
type Tie = (Digest, Digest);

struct VariantInput<'a> {
    blobs: Blobs<'a>,
    survey: Survey,
    cuts: HashMap<Cut, BTreeSet<Digest>>,
    ties: BTreeSet<Tie>,
    held: BTreeMap<&'static str, usize>,
}

fn read_holds(kind: u64, payload: &[u8]) -> Vec<HoldRow> {
    if kind == FACT_KIND_ORDINARY_LOOKUP {
        LookupHoldsFact::from_ordinary_lookup_bytes(payload).unwrap().rows
    } else {
        LookupHoldsFact::from_bytes(payload).unwrap().rows
    }
}

fn variant_input<'a>(
    variant: Variant,
    store: &'a Store,
    original: &Survey,
    readers: &BTreeMap<Digest, BTreeSet<Digest>>,
    entities: &Entities,
) -> VariantInput<'a> {
    let mut blobs = Blobs { store, replacements: HashMap::new() };
    let mut rewrites = HashMap::new();
    let mut cuts = HashMap::<Cut, BTreeSet<Digest>>::new();
    let mut ties = BTreeSet::new();
    let mut held = BTreeMap::new();
    for (id, observers) in readers {
        let bytes = store.read_blob(id).unwrap().expect("retained fact blob");
        let blob = FactBlob::from_bytes(&bytes).unwrap();
        let mut changed = false;
        let mut new_rows = Vec::new();
        for fact in blob.rows {
            if !matches!(fact.kind, FACT_KIND_ORDINARY_LOOKUP | FACT_KIND_LOOKUP_HOLDS) {
                new_rows.push(fact);
                continue;
            }
            let ordinary = fact.kind == FACT_KIND_ORDINARY_LOOKUP;
            let mut kept = Vec::new();
            for row in read_holds(fact.kind, &fact.payload) {
                if variant.cuts(fact.kind, &row) {
                    let mut bridgeable = false;
                    for route in &row.routes {
                        match entities.classify(route.found) {
                            Ok(_) => bridgeable = true,
                            Err(reason) => *held.entry(reason).or_default() += 1,
                        }
                    }
                    if bridgeable {
                        // A row is a disjunction. For the upper bound a bridge can
                        // satisfy one eligible route, so remove the whole row.
                        // Keep the original alternatives for the post-fold count.
                        cuts.entry((
                            blob.file.clone(),
                            row.site,
                            row.holder,
                            row.class,
                            row.routes,
                        ))
                        .or_default()
                        .extend(observers);
                        changed = true;
                        continue;
                    }
                }
                if ordinary
                    && let (Some(UnitRef::Keyed(holder)), UnitRef::Keyed(found)) =
                        (row.holder, row.routes[0].found)
                {
                    ties.insert((holder, found));
                }
                kept.push(row);
            }
            if !kept.is_empty() {
                let fact_rows = LookupHoldsFact::from_rows(kept).unwrap();
                new_rows.push(if ordinary {
                    fact_rows.into_ordinary_lookup_row()
                } else {
                    fact_rows.into_row()
                });
            }
        }
        if changed {
            let replacement = FactBlob::new(blob.file, new_rows).to_bytes();
            let new_id = content_digest(&replacement);
            rewrites.insert(*id, new_id);
            blobs.replacements.insert(new_id, replacement);
        }
    }

    let mut shards = original.shards.clone();
    for shard in &mut shards {
        let fact_ids = &mut shard.facts.as_mut().unwrap().blobs;
        for id in &mut *fact_ids {
            if let Some(new_id) = rewrites.get(id) {
                *id = *new_id;
            }
        }
        fact_ids.sort_unstable();
        fact_ids.dedup();
    }
    VariantInput { blobs, survey: Survey { shards }, cuts, ties, held }
}

fn moves(reference: UnitRef, staying: &HashSet<Digest>) -> bool {
    matches!(reference, UnitRef::Keyed(key) if !staying.contains(&key))
}

fn route_alive(route: &HoldRoute, holder: Option<UnitRef>, staying: &HashSet<Digest>) -> bool {
    let candidate = moves(route.found, staying);
    match &route.kind {
        RouteKind::OrdNs => holder.is_some_and(|unit| moves(unit, staying) == candidate),
        RouteKind::OrdUdir { directives } => {
            holder.is_some_and(|unit| moves(unit, staying) == candidate)
                && directives.iter().all(|&unit| moves(unit, staying) == candidate)
        }
        RouteKind::AdlNs { bringers } => {
            bringers.iter().any(|&unit| moves(unit, staying) == candidate)
        }
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CutPoint {
    file: Vec<u8>,
    offset: u64,
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Anchor {
    Lead(CutPoint),
    Trail(CutPoint),
    Unanchorable,
}

impl Anchor {
    fn label(&self) -> &'static str {
        match self {
            Self::Lead(_) => "A-lead",
            Self::Trail(_) => "A-trail",
            Self::Unanchorable => "unanchorable",
        }
    }
}

type Runs<'a> = BTreeMap<Digest, Vec<(&'a [u8], u64, u64)>>;

fn wrap_runs(output: &FoldOutput) -> Runs<'_> {
    let mut runs = BTreeMap::<_, Vec<_>>::new();
    for (file, part) in &output.file_parts {
        for block in &part.blocks {
            for run in &block.runs {
                for key in &run.keys {
                    runs.entry(*key).or_default().push((file.as_slice(), run.lo, run.hi));
                }
            }
        }
    }
    runs
}

fn anchor(
    file: &[u8],
    site: u64,
    holder: Option<UnitRef>,
    route: &HoldRoute,
    runs: &Runs<'_>,
    staying: &HashSet<Digest>,
    seen_by: &BTreeSet<Digest>,
    file_readers: &HashMap<Vec<u8>, BTreeSet<Digest>>,
) -> Anchor {
    if moves(route.found, staying) {
        // For A-lead, the stayer run has to physically contain the lookup.
        return holder
            .and_then(|unit| match unit {
                UnitRef::Keyed(key) if staying.contains(&key) => runs.get(&key),
                _ => None,
            })
            .and_then(|ranges| {
                ranges.iter().filter(|&&(at, lo, hi)| at == file && lo <= site && site < hi).min()
            })
            .map_or(Anchor::Unanchorable, |&(at, lo, _)| {
                Anchor::Lead(CutPoint { file: at.to_vec(), offset: lo })
            });
    }
    // A-trail has to be at a run containing the staying candidate. For a
    // different file the record can show reader coverage, but not whether
    // that include is before the lookup. That check belongs to the judge.
    let UnitRef::Keyed(candidate) = route.found else {
        return Anchor::Unanchorable;
    };
    runs.get(&candidate)
        .and_then(|ranges| {
            ranges
                .iter()
                .filter(|&&(at, _, hi)| {
                    if at == file {
                        hi <= site
                    } else {
                        file_readers.get(at).is_some_and(|readers| seen_by.is_subset(readers))
                    }
                })
                .min_by_key(|&&(at, _, hi)| (at != file, at, hi))
        })
        .map_or(Anchor::Unanchorable, |&(at, _, hi)| {
            Anchor::Trail(CutPoint { file: at.to_vec(), offset: hi })
        })
}

fn report_requests(
    variant: Variant,
    input: &VariantInput<'_>,
    result: &FoldOutput,
    entities: &Entities,
    file_readers: &HashMap<Vec<u8>, BTreeSet<Digest>>,
) {
    let staying = result.stay_why.iter().map(|why| why.key).collect::<HashSet<_>>();
    let runs = wrap_runs(result);
    let mut requests = BTreeMap::new();
    for ((file, site, holder, class, routes), observers) in &input.cuts {
        if routes.iter().any(|route| route_alive(route, *holder, &staying))
            || (*class == HoldClass::HReach && routes.iter().all(|r| !moves(r.found, &staying)))
        {
            continue;
        }
        // One deterministic eligible route per otherwise unsatisfied row.
        let best = routes
            .iter()
            .filter_map(|route| {
                let (key, _) = entities.classify(route.found).ok()?;
                Some((
                    anchor(file, *site, *holder, route, &runs, &staying, observers, file_readers),
                    key,
                ))
            })
            .min();
        let (point, key) = best.expect("a cut has at least one eligible route");
        let request = (file, *site, *holder, key);
        requests
            .entry(request)
            .and_modify(|old: &mut Anchor| {
                if point != *old {
                    *old = Anchor::Unanchorable;
                }
            })
            .or_insert(point);
    }

    let mut counts = [0; 3];
    let mut keys = BTreeSet::new();
    let mut anchored = BTreeSet::new();
    let mut writes = BTreeSet::new();
    for ((file, site, holder, key), point) in requests {
        keys.insert(key);
        match &point {
            Anchor::Lead(_) => counts[0] += 1,
            Anchor::Trail(_) => counts[1] += 1,
            Anchor::Unanchorable => counts[2] += 1,
        }
        let target = &entities.candidates[&key];
        let position = match &point {
            Anchor::Lead(at) | Anchor::Trail(at) => {
                anchored.insert(key);
                writes.insert((point.clone(), &target.scope, &target.name));
                format!("{}@{}", String::from_utf8_lossy(&at.file), at.offset)
            }
            Anchor::Unanchorable => "-".to_owned(),
        };
        println!(
            "request\t{}\t{}\t{}\t{site}\t{holder:?}\t{key}\t{position}\t{}",
            variant.name(),
            point.label(),
            String::from_utf8_lossy(file),
            String::from_utf8_lossy(&target.name),
        );
    }
    println!(
        "forwarders\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
        variant.name(),
        counts[0],
        counts[1],
        counts[2],
        keys.len(),
        anchored.len(),
        writes.len()
    );
}

fn report_component(variant: Variant, result: &FoldOutput, ties: &BTreeSet<Tie>) {
    let mut graph =
        result.stay_why.iter().map(|why| (why.key, Vec::new())).collect::<BTreeMap<_, _>>();
    let witness_edges =
        result.stay_why.iter().flat_map(|why| why.via.iter().map(move |(via, _)| (why.key, *via)));
    for (a, b) in ties.iter().copied().chain(witness_edges) {
        if graph.contains_key(&a) && graph.contains_key(&b) {
            graph.get_mut(&a).unwrap().push(b);
            graph.get_mut(&b).unwrap().push(a);
        }
    }
    let mut unseen = graph.keys().copied().collect::<BTreeSet<_>>();
    let mut largest = (0, BTreeSet::new());
    while let Some(first) = unseen.pop_first() {
        let mut component = BTreeSet::from([first]);
        let mut pending = vec![first];
        while let Some(key) = pending.pop() {
            for neighbor in &graph[&key] {
                if unseen.remove(neighbor) {
                    pending.push(*neighbor);
                    component.insert(*neighbor);
                }
            }
        }
        let owned =
            component.iter().filter(|key| result.stayer_units.binary_search(key).is_ok()).count();
        if (owned, component.len()) > (largest.0, largest.1.len()) {
            largest = (owned, component);
        }
    }
    let seeds = result
        .stay_why
        .iter()
        .filter(|why| largest.1.contains(&why.key) && why.via.is_empty())
        .collect::<Vec<_>>();
    println!("component\t{}\t{}\t{}\t{}", variant.name(), largest.0, largest.1.len(), seeds.len());
    for why in seeds {
        println!(
            "seed\t{}\t{}\t{:?}\t{}\t{:?}",
            variant.name(),
            why.key,
            why.rule,
            why.arm,
            why.name
        );
    }
}

fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [store_path, plan_hex, round, transform_path] = args.as_slice() else {
        panic!("usage: replay MIGRATE_STORE PLAN_ID FINAL_ROUND TRANSFORM.trfm");
    };
    let store = Store::open(Path::new(store_path), Access::Shared).unwrap();
    let basis =
        BasisRoot::from_bytes(&fs::read(store.root().join(format!("basis.{round}"))).unwrap())
            .unwrap();
    let plan_id = Digest::from_hex(plan_hex).unwrap();
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).unwrap()).unwrap();
    assert!(plan.closed_world, "use the retained closed-world target");
    assert_eq!(
        plan.observers.iter().map(|o| o.id).collect::<BTreeSet<_>>(),
        basis.observers.iter().copied().collect()
    );
    let transform = Transform::from_bytes(&fs::read(transform_path).unwrap()).unwrap();
    let survey = Survey {
        shards: basis
            .observers
            .iter()
            .map(|observer| {
                let bytes = store
                    .read_shard(&plan_id, Phase::Map, 0, observer)
                    .unwrap()
                    .expect("round-zero survey shard");
                let shard = Shard::from_bytes(&bytes).unwrap();
                assert_eq!(shard.observer, *observer);
                shard
            })
            .collect(),
    };
    let mut readers = BTreeMap::<_, BTreeSet<_>>::new();
    let mut file_readers = HashMap::<_, BTreeSet<_>>::new();
    for shard in &survey.shards {
        for id in &shard.facts.as_ref().unwrap().blobs {
            readers.entry(*id).or_default().insert(shard.observer);
        }
        for file in shard.inputs.as_ref().unwrap() {
            file_readers.entry(file.path.clone()).or_default().insert(shard.observer);
        }
    }
    let mut entities = Entities::default();
    for id in readers.keys() {
        let blob = FactBlob::from_bytes(&store.read_blob(id).unwrap().unwrap()).unwrap();
        if let Some(bytes) = blob.row(FACT_KIND_OWNERSHIP) {
            let fact = OwnershipFact::from_bytes(bytes).unwrap();
            for entity in fact.entities {
                entities.record(entity.key, entity);
            }
            for entity in fact.local {
                entities.record(local_unit_key(&entity.key, &blob.file), entity);
            }
        }
    }
    let pins = PinsPart::from_bytes(&store.read_blob(&basis.pins).unwrap().unwrap()).unwrap().pins;
    let fallback = basis
        .extension(BASIS_EXT_DIRECTIVE_FALLBACK)
        .map(|bytes| DirectiveFallback::from_bytes(bytes).unwrap())
        .unwrap_or_default();
    let mut baseline = None;
    for variant in [Variant::Control, Variant::B1, Variant::B2, Variant::B3] {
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
        let input = variant_input(variant, &store, &survey, &readers, &entities);
        let output = fold(&input.survey, &input.blobs, &NoFiles, &mut options).unwrap();
        let movers = output.mover_units.len();
        let owned = movers + output.stayer_units.len();
        if variant == Variant::Control {
            assert_eq!(
                output.root_digest,
                basis.root_digest(),
                "control basis differs from retained basis"
            );
            baseline = Some(owned);
        }
        assert_eq!(Some(owned), baseline);
        println!(
            "fold\t{}\t{}\t{movers}\t{owned}\t{:.2}\t{}\t{}",
            variant.name(),
            output.root_digest,
            100.0 * movers as f64 / owned as f64,
            input.cuts.len(),
            pins.len()
        );
        for (reason, count) in &input.held {
            println!("held\t{}\t{reason}\t{count}", variant.name());
        }
        report_requests(variant, &input, &output, &entities, &file_readers);
        report_component(variant, &output, &input.ties);
    }
}
