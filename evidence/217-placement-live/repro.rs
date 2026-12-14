use std::{env, fs, path::Path};

use kiln_driver::{PlacementOptions, PlacementReason, placement_admissible_with_options};
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::Status;

fn main() {
    let args: Vec<_> = env::args().collect();
    let [_, scratch, path, flags @ ..] = args.as_slice() else {
        panic!("usage: repro SCRATCH SOURCE [CXX_FLAG ...]");
    };
    let source = fs::read_to_string(path).unwrap();
    let cut = u32::try_from(source.find("int stay();").unwrap()).unwrap();
    let tree = Tree::new(Path::new(scratch), "placement", &[("main.cpp", source.as_bytes())]).unwrap();
    let flags: Vec<_> = flags.iter().map(String::as_str).collect();
    let observer = tree.observer("main.cpp", "c++17", &flags);
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.resolve_skipped_includes = true;
    options.written = true;
    let (shard, read) = tree.parse(&observer, &options, |unit| {
        println!("cut {cut}");
        let ast = unit.ast();
        let sm = unit.sm();
        let pp = unit.pp_record().unwrap();
        let (file, _) = sm.offset_of(ast.namespace_defs().find(|ns| {
            ast.decls.get(ns.decl).name().as_ident().is_some_and(|name| {
                name.as_str(ast.symbols()) == "legacy"
            })
        }).unwrap().namespace_kw).unwrap();
        for (label, options) in [
            ("strict", PlacementOptions::off()),
            ("a6", PlacementOptions::off().with_a6_observed_configurations(true)),
            ("qualified", PlacementOptions::with_a5_allowlist(
                ["Owner", "Pointer", "gsl", "nodiscard", "visibility"].map(str::to_owned))
                .with_a6_observed_configurations(true)),
            ("discover", PlacementOptions::with_a5_discover_all()
                .with_a6_observed_configurations(true)),
        ] {
            match placement_admissible_with_options(ast, sm, pp, file, cut, &options) {
                Ok(answer) => println!("{label}: Ok, A5 {:?}, A6 {:?}",
                    answer.assumed_external_macros, answer.assumed_observed_arms),
                Err(PlacementReason::ConditionalArmChangesScope { chain, arm }) => {
                    println!("{label}: CACS, chain {chain:?}, arm {arm:?}");
                    let mut next = Some(chain);
                    while let Some(index) = next {
                        let row = pp.cond(index);
                        let (f, lo) = sm.offset_of(row.hash).unwrap();
                        let (_, hi) = sm.offset_of(row.end).unwrap();
                        println!("  {}@{lo} {:?} {:?}",
                            sm.file_name(f), row.outcome(), &sm.text(f)[lo as usize..hi as usize]);
                        next = row.next();
                    }
                }
                Err(reason) => println!("{label}: {reason:?}"),
            }
        }
        for name in ["UINT64_MAX", "visibility", "nodiscard"] {
            println!("neutrality {name}: {:?}", unit.external_macro_neutrality_with_a6(name).verdict);
        }
    }).unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert!(read.is_some());
}
