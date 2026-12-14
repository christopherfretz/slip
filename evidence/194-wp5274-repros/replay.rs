use kiln_driver::{PlacementEvidence, PlacementReason, placement_admissible_in_with_options};
use slip_kiln::{ParseOptions, Unit, parse_observer_with};
use slip_model::{Digest, Phase, Plan, Status};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::{env, fs};

fn answer(unit: &Unit<'_>, result: Result<PlacementEvidence, PlacementReason>) -> String {
    let pp = unit.pp_record().unwrap();
    let sm = unit.sm();
    let site = |cond| {
        sm.offset_of(pp.cond(cond).hash).map(|(file, offset)| {
            format!("{}@{offset}", sm.file_name(file).rsplit('/').next().unwrap())
        })
    };
    match result {
        Ok(ev) => format!("Ok({:?})", ev.assumptions.tags()),
        Err(PlacementReason::ConditionalArmChangesScope { chain, arm }) => {
            format!("ConditionalArmChangesScope({:?}, {:?})", site(chain), site(arm))
        }
        Err(PlacementReason::ConditionalEntry { file }) => {
            format!("ConditionalEntry({})", sm.file_name(file).rsplit('/').next().unwrap())
        }
        Err(error) => format!("{error:?}"),
    }
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let [plan, trace_dir, local_root, remote_root] = args.as_slice() else {
        panic!("usage: PLAN TRACE_DIR LOCAL_ROOT REMOTE_ROOT");
    };
    let plan = Plan::from_bytes(&fs::read(plan).unwrap()).unwrap();
    let mut cuts: BTreeMap<Digest, BTreeSet<(String, u32, u32, u32)>> = BTreeMap::new();
    for round in [1, 2, 3] {
        let dir = Path::new(trace_dir).join(format!("round-{round}"));
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("trace") {
                continue;
            }
            let id = Digest::from_hex(path.file_stem().unwrap().to_str().unwrap()).unwrap();
            for line in fs::read_to_string(path).unwrap().lines() {
                let columns: Vec<_> = line.split('\t').collect();
                if let ["wp194", file, root, inner, cut, ..] = &columns[..] {
                    cuts.entry(id).or_default().insert((
                        (*file).to_owned(),
                        root.parse().unwrap(),
                        inner.parse().unwrap(),
                        cut.parse().unwrap(),
                    ));
                }
            }
        }
    }
    println!("observer\tfile\troot\tinner\tcut\ttu\tscoped");
    for mut obs in plan.observers {
        let Some(sites) = cuts.get(&obs.id) else {
            continue;
        };
        let localize = |bytes: &mut Vec<u8>| {
            *bytes =
                std::str::from_utf8(bytes).unwrap().replace(remote_root, local_root).into_bytes();
        };
        localize(&mut obs.command.directory);
        localize(&mut obs.main.path);
        for arg in &mut obs.command.argv {
            localize(arg);
        }
        let mut options = ParseOptions::default();
        options.written = true;
        options.pp_record = true;
        let (shard, result) = parse_observer_with(&obs, Phase::Map, 0, options, |u| {
            assert_eq!(u.errors(), 0);
            let ast = u.ast();
            let sm = u.sm();
            let ns: Vec<_> = ast
                .namespace_defs()
                .filter_map(|def| {
                    let ext = ast.decl_extent(def.decl)?;
                    let (file, at) = sm.offset_of(ext.full.lo)?;
                    Some((sm.file_name(file).rsplit('/').next().unwrap(), file, at, def.decl))
                })
                .collect();
            for (name, root, inner, cut) in sites {
                let Some(&(_, f, _, outer)) =
                    ns.iter().find(|&&(n, _, at, _)| n == name && at == *root)
                else {
                    println!("{}\t{name}\t{root}\t{inner}\t{cut}\tMISSING\tMISSING", obs.id);
                    continue;
                };
                let g = u.placement_admissible_with_evidence(f, *cut);
                let s = placement_admissible_in_with_options(
                    ast,
                    sm,
                    u.pp_record().unwrap(),
                    f,
                    *cut,
                    outer,
                    slip_kiln::openings::probe_placement_options(),
                );
                println!(
                    "{}\t{name}\t{root}\t{inner}\t{cut}\t{}\t{}",
                    obs.id,
                    answer(u, g),
                    answer(u, s)
                );
            }
        })
        .unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        assert!(result.is_some());
    }
}
