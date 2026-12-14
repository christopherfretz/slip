//! Inspect the original Kiln preprocessing records at the replay's witnesses.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use slip_exec::store::{Access, Store};
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::lex::{Punct, TokKind};
use slip_kiln::kiln::pp::{CondIx, DefIx, ExpIx, Origin, ParamUse};
use slip_kiln::kiln::source::Loc;
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::edits::{PinSite, Place, Reason, Stance};
use slip_model::json::{self, Value};
use slip_model::migrate::{FACT_KIND_MEMBERS, FactBlob, MembersFact};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase, Plan, Shard, Transform};

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Site {
    file: String,
    lo: u32,
    hi: u32,
    name: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct Block {
    file: String,
    lo: u32,
    hi: u32,
    opening: bool,
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
struct ClaimSite {
    key: Digest,
    file: String,
    lo: u64,
    hi: u64,
}

fn path_label(path: &[u8]) -> String {
    let name = String::from_utf8_lossy(path);
    if let Some((_, relative)) = name.split_once("/llvm/src/llvm/") {
        return format!("$LLVM/{relative}");
    }
    name.into_owned()
}

fn physical(unit: &Unit<'_>, at: Loc) -> Option<(String, u32)> {
    let (file, offset) = unit.sm().offset_of(at)?;
    Some((path_label(unit.real_path(file)?), offset))
}

fn origin(unit: &Unit<'_>, at: Loc) -> String {
    if !at.is_valid() {
        return "absent".to_owned();
    }
    let pp = unit.pp_record().expect("record enabled");
    match pp.origin(unit.sm(), at) {
        Origin::File(_) => "file".into(),
        Origin::Body { .. } => "body".into(),
        Origin::Arg { .. } => "argument".into(),
        Origin::Made { kind, .. } => format!("made:{kind:?}"),
        Origin::Imported { .. } => "imported".into(),
        Origin::Unknown => "unknown".into(),
    }
}

fn definition_row(
    unit: &Unit<'_>,
    ownership: &Ownership,
    id: DefIx,
    prefix: &str,
    offset: u32,
    parent: &str,
) -> String {
    let pp = unit.pp_record().expect("record enabled");
    let sm = unit.sm();
    let def = pp.def(id);
    let name = def.def.name().as_str(unit.interner());
    let (def_path, def_off) = physical(unit, def.hash).unwrap_or_default();
    let owner = sm
        .offset_of(def.hash)
        .and_then(|(id, _)| unit.real_path(id))
        .map_or_else(|| format!("{:?}", def.source), |path| format!("{:?}", ownership.class(path)));
    let form = if def.def.is_function_like() { "function" } else { "object" };
    let paste = def.def.body().any(|token| token.kind == TokKind::Punct(Punct::HashHash));
    let stringize = (0..def.def.params().len()).any(|parameter| {
        pp.param_uses(id, parameter).iter().any(|op| op.kind == ParamUse::Stringized)
    });
    let body_braces = def
        .def
        .body()
        .any(|token| matches!(token.kind, TokKind::Punct(Punct::LBrace | Punct::RBrace)));
    let conditional = pp
        .conds()
        .iter()
        .enumerate()
        .filter_map(|(i, cond)| {
            let group = pp.group(sm, CondIx::from_index(i))?;
            if def.hash < group.lo || def.hash >= group.hi {
                return None;
            }
            let (left, _) = sm.offset_of(group.lo)?;
            let (right, _) = sm.offset_of(def.hash)?;
            if left != right {
                return None;
            }
            let guard = pp.cond(cond.opener()?).is_guard();
            let (_, cond_offset) = physical(unit, cond.hash)?;
            Some(format!("{}:{:?}:{guard}", cond_offset, cond.kind()))
        })
        .collect::<Vec<_>>()
        .join(",");
    format!(
        "definition\t{prefix}\t{offset}\t{name}\t{parent}\t{form}\t{owner}\t{def_path}\t{def_off}\t{paste}\t{stringize}\t{body_braces}\t{conditional}"
    )
}

fn inspect(unit: &Unit<'_>, ownership: &Ownership, sites: &BTreeSet<Site>) -> Vec<String> {
    let pp = unit.pp_record().expect("record enabled");
    let sm = unit.sm();
    let wanted: BTreeSet<_> = sites.iter().map(|site| site.file.as_str()).collect();
    let eligible = |at: Loc| {
        let (file, offset) = sm.offset_of(at)?;
        let path = path_label(unit.real_path(file)?);
        wanted.contains(path.as_str()).then_some((path, offset))
    };
    let mut expansions = BTreeMap::<(String, u32), Vec<ExpIx>>::new();
    for (i, expansion) in pp.exps().iter().enumerate() {
        let points =
            [eligible(sm.expansion_loc(expansion.name)), eligible(sm.spelling_loc(expansion.name))];
        for point in points.into_iter().flatten().collect::<BTreeSet<_>>() {
            expansions.entry(point).or_default().push(ExpIx::from_index(i));
        }
    }
    let definitions: BTreeMap<(String, u32), Vec<DefIx>> = pp
        .defs()
        .iter()
        .enumerate()
        .filter_map(|(i, def)| {
            let point = eligible(def.def.span().lo)?;
            Some((point, DefIx::from_index(i)))
        })
        .fold(BTreeMap::new(), |mut map, (point, id)| {
            map.entry(point).or_default().push(id);
            map
        });
    let mut out = BTreeSet::new();
    for site in sites {
        let prefix = format!("{}\t{}\t{}\t{}", site.file, site.lo, site.hi, site.name);
        let mut found = false;
        for ((file, offset), ids) in expansions.range((site.file.clone(), site.lo)..) {
            if *file != site.file || *offset > site.hi {
                break;
            }
            for id in ids {
                let expansion = pp.exp(*id);
                let def = pp.def(expansion.def);
                let name = def.def.name().as_str(unit.interner());
                if !site.name.is_empty() && name != site.name && *offset != site.lo {
                    continue;
                }
                found |= site.name.is_empty() || name == site.name;
                let parent = pp
                    .parent(*id)
                    .map(|parent| pp.def(pp.exp(parent).def).def.name().as_str(unit.interner()))
                    .unwrap_or("");
                out.insert(definition_row(
                    unit,
                    ownership,
                    expansion.def,
                    &prefix,
                    *offset,
                    parent,
                ));
            }
        }
        if let Some(ids) = definitions.get(&(site.file.clone(), site.lo)) {
            for id in ids {
                let name = pp.def(*id).def.name().as_str(unit.interner());
                if site.name.is_empty() || name == site.name {
                    found = true;
                    out.insert(definition_row(unit, ownership, *id, &prefix, site.lo, ""));
                }
            }
        }
        if !found {
            out.insert(format!("unmatched\t{prefix}"));
        }
    }
    for (decl, extent) in unit.ast().decl_extents.iter() {
        if !extent.full.lo.is_valid() {
            continue;
        }
        let points = [
            eligible(sm.expansion_loc(extent.full.lo)),
            eligible(sm.spelling_loc(extent.full.lo)),
            eligible(sm.spelling_loc(extent.name.lo)),
        ];
        let kind = unit.ast().decls.get(decl).kind();
        for (path, offset) in points.into_iter().flatten().collect::<BTreeSet<_>>() {
            for site in sites
                .iter()
                .filter(|site| site.file == path && site.lo <= offset && offset <= site.hi)
            {
                let is_scope =
                    matches!(kind, DeclKind::Namespace | DeclKind::LinkageSpec | DeclKind::Export);
                out.insert(format!(
                    "declaration\t{}\t{}\t{}\t{}\t{offset}\t{kind:?}\t{}\t{}\t{}\t{}\t{is_scope}",
                    site.file,
                    site.lo,
                    site.hi,
                    site.name,
                    origin(unit, extent.full.lo),
                    origin(unit, extent.name.lo),
                    origin(unit, extent.qual),
                    origin(unit, extent.body.lo)
                ));
            }
        }
    }
    out.into_iter().collect()
}

fn read_shard(store: &Store, plan: &Digest, observer: &Digest) -> Shard {
    Shard::from_bytes(
        &store
            .read_shard(plan, Phase::Map, 0, observer)
            .expect("read survey shard")
            .expect("survey shard present"),
    )
    .expect("decode survey shard")
}

fn member_witnesses(
    store: &Store,
    plan_id: &Digest,
    plan: &Plan,
    wanted: &BTreeSet<Block>,
    selected: &mut BTreeMap<Digest, BTreeSet<Site>>,
) {
    let mut matched = BTreeSet::new();
    let mut looked = BTreeSet::new();
    for observer in &plan.observers {
        let shard = read_shard(store, plan_id, &observer.id);
        if !shard.inputs.as_ref().is_some_and(|inputs| {
            inputs
                .iter()
                .any(|entry| wanted.iter().any(|block| path_label(&entry.path) == block.file))
        }) {
            continue;
        }
        let Some(facts) = shard.facts else { continue };
        for id in facts.blobs {
            if !looked.insert(id) {
                continue;
            }
            let bytes = store.read_blob(&id).expect("read fact blob").expect("fact blob present");
            let blob = FactBlob::from_bytes(&bytes).expect("decode fact blob");
            let file = path_label(&blob.file);
            let local: Vec<_> = wanted.iter().filter(|block| block.file == file).collect();
            if local.is_empty() {
                continue;
            }
            let Some(row) = blob.row(FACT_KIND_MEMBERS) else { continue };
            let members = MembersFact::from_bytes(row).expect("decode member facts");
            for block in local {
                if members.openings.iter().any(|open| {
                    if block.opening {
                        open.open_offset == u64::from(block.lo)
                    } else {
                        open.members.iter().any(|member| {
                            member.lo == u64::from(block.lo) && member.hi == u64::from(block.hi)
                        })
                    }
                }) {
                    matched.insert(block);
                    selected.entry(observer.id).or_default().insert(Site {
                        file: block.file.clone(),
                        lo: block.lo,
                        hi: block.hi,
                        name: String::new(),
                    });
                }
            }
        }
    }
    for block in wanted.iter().filter(|block| !matched.contains(block)) {
        println!(
            "missing_member_fact\t{}\t{}\t{}\t{}",
            block.file, block.lo, block.hi, block.opening
        );
    }
}

fn claim_causes(
    store: &Store,
    plan: &Digest,
    requests: &BTreeMap<(u64, Digest), BTreeSet<ClaimSite>>,
) {
    for (&(round, observer), sites) in requests {
        let raw = store
            .read_shard(plan, Phase::Map, round, &observer)
            .expect("read original map shard")
            .expect("original map shard present");
        let shard = Shard::from_bytes(&raw).expect("decode original map shard");
        let edits = shard.edits.as_ref().expect("refusing observer edit data");
        let pins = shard.pins.as_deref().unwrap_or_default();
        for site in sites {
            let mut seen = false;
            for claim in edits.claims.iter().filter(|claim| {
                claim.reason == Reason::MacroBody
                    && claim.stance == Stance::Refuse
                    && claim.lo == site.lo
                    && claim.hi == site.hi
                    && path_label(&edits.files[claim.file as usize].path) == site.file
            }) {
                let place = Place { file: claim.file, lo: claim.lo, hi: claim.hi };
                if !pins.iter().any(|entry| {
                    entry.site == PinSite::Range(place) && entry.pins.contains(&site.key)
                }) {
                    continue;
                }
                let causes: Vec<_> = claim
                    .notes
                    .iter()
                    .filter_map(|note| note.strip_prefix(b"cause "))
                    .map(String::from_utf8_lossy)
                    .collect();
                let label = if causes.is_empty() { "unnoted".to_owned() } else { causes.join("+") };
                println!(
                    "map_cause\t{}\t{round}\t{}\t{}\t{}\t{observer}\t{label}",
                    site.key, site.file, site.lo, site.hi
                );
                seen = true;
            }
            if !seen {
                println!(
                    "map_key_not_from_reader\t{}\t{round}\t{}\t{}\t{}\t{observer}",
                    site.key, site.file, site.lo, site.hi
                );
            }
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [kept, replay] = args.as_slice() else { panic!("usage: shapes KEPT_RUN RELEASE.tsv") };
    let kept = Path::new(kept);
    let store = Store::open(&kept.join("migrate-store"), Access::Shared).expect("open store");
    let summary =
        json::parse(&fs::read(kept.join("summary.json")).expect("summary")).expect("decode");
    let plan_id = Digest::from_hex(summary.get("plan").and_then(Value::as_str).expect("plan id"))
        .expect("valid plan id");
    let plan = Plan::from_bytes(&fs::read(store.plan_path(&plan_id)).expect("read plan"))
        .expect("decode plan");
    let candidates: Vec<_> = fs::read_dir(store.root().join("transforms"))
        .expect("read transforms")
        .map(|entry| entry.expect("transform entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "trfm"))
        .collect();
    let [candidate] = candidates.as_slice() else { panic!("expected one transform") };
    let transform =
        Transform::from_bytes(&fs::read(candidate).expect("read transform")).expect("decode");
    let mut selected = BTreeMap::<Digest, BTreeSet<Site>>::new();
    let mut claims = BTreeMap::<(u64, Digest), BTreeSet<ClaimSite>>::new();
    let mut block = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let release = fs::read_to_string(replay).expect("read release output");
    for line in release.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        match fields.as_slice() {
            ["site", round, key, file, lo, hi, macro_name, start, observers, first, _] => {
                let lo = lo.parse().expect("site lo");
                let start: u32 = start.parse().expect("invocation start");
                let site = Site {
                    file: (*file).into(),
                    lo: if macro_name.is_empty() { lo } else { start },
                    hi: hi.parse().expect("site hi"),
                    name: (*macro_name).into(),
                };
                let readers: Vec<_> = first
                    .split(',')
                    .filter(|id| !id.is_empty())
                    .map(|id| Digest::from_hex(id).expect("observer"))
                    .collect();
                if seen.insert(((*file).to_owned(), lo, site.hi)) {
                    println!(
                        "claim_coverage\t{file}\t{lo}\t{hi}\t{macro_name}\t{}\t{observers}",
                        readers.len()
                    );
                }
                for reader in readers {
                    selected.entry(reader).or_default().insert(site.clone());
                    claims.entry((round.parse().expect("map round"), reader)).or_default().insert(
                        ClaimSite {
                            key: Digest::from_hex(key).expect("refused key"),
                            file: (*file).into(),
                            lo: u64::from(lo),
                            hi: u64::from(site.hi),
                        },
                    );
                }
            }
            ["block", _, _, kind, file, lo, hi] => {
                block.insert(Block {
                    file: (*file).into(),
                    lo: lo.parse().expect("block lo"),
                    hi: hi.parse().expect("block hi"),
                    opening: *kind == "opening",
                });
            }
            _ => {}
        }
    }
    claim_causes(&store, &plan_id, &claims);
    block.retain(|block| {
        !seen.iter().any(|(file, lo, hi)| *file == block.file && *lo == block.lo && *hi <= block.hi)
    });
    if !block.is_empty() {
        member_witnesses(&store, &plan_id, &plan, &block, &mut selected);
    }
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.lookups = true;
    options.written = true;
    options.odr_uses = true;
    for observer in &plan.observers {
        let Some(sites) = selected.remove(&observer.id) else { continue };
        let original = read_shard(&store, &plan_id, &observer.id);
        let (parsed, report) = parse_observer_with(observer, Phase::Map, 0, options, |unit| {
            inspect(unit, &transform.ownership, &sites)
        })
        .expect("reparse original observer");
        assert_eq!(parsed.outcome, original.outcome, "outcome {}", observer.id);
        assert_eq!(parsed.inputs, original.inputs, "inputs {}", observer.id);
        for row in report.expect("observer has a report") {
            println!("{}\t{row}", observer.id);
        }
    }
    assert!(selected.is_empty(), "every selected reader is in the retained plan");
}
