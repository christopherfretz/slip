use kiln_driver::placement_admissible_in_with_options;
use slip_kiln::{ParseOptions, tree::Tree};
use std::path::Path;

fn check(scratch: &Path, path: &Path, flags: &[&str]) {
    let name = path.file_stem().unwrap().to_str().unwrap();
    let source = std::fs::read_to_string(path).unwrap();
    let header = std::fs::read_to_string(path.with_extension("h")).ok();
    let reference = header.as_ref().unwrap_or(&source);
    let at = reference.find("int stay();").unwrap().try_into().unwrap();
    let mut files = vec![("a.cpp", source.as_bytes())];
    if let Some(header) = &header {
        files.push(("conditional-entry.h", header.as_bytes()));
    }
    let tree = Tree::new(scratch, name, &files).unwrap();
    let observer = tree.observer("a.cpp", "c++17", flags);
    let mut opt = ParseOptions::default();
    opt.written = true;
    opt.pp_record = true;
    let (_, result) = tree
        .parse(&observer, &opt, |unit| {
            assert_eq!(unit.errors(), 0, "{name}");
            let ast = unit.ast();
            let (f, root) = ast
                .namespace_defs()
                .find_map(|def| {
                    (ast.decls.get(def.decl).name().as_ident()?.as_str(ast.symbols()) == "legacy")
                        .then(|| (unit.sm().offset_of(def.namespace_kw).unwrap().0, def.decl))
                })
                .unwrap();
            let global = unit.placement_admissible_with_evidence(f, at);
            let scoped = placement_admissible_in_with_options(
                ast,
                unit.sm(),
                unit.pp_record().unwrap(),
                f,
                at,
                root,
                slip_kiln::openings::probe_placement_options(),
            );
            let summarize = |result: Result<_, kiln_driver::PlacementReason>| {
                use kiln_driver::{PlacementEvidence, PlacementReason};
                match result {
                    Ok(PlacementEvidence { assumptions, .. }) => {
                        format!("Ok({:?})", assumptions.tags())
                    }
                    Err(PlacementReason::ConditionalArmChangesScope { chain, arm }) => {
                        let pp = unit.pp_record().unwrap();
                        let loc = |c| unit.sm().offset_of(pp.cond(c).hash).unwrap().1;
                        format!("ConditionalArmChangesScope(chain={},arm={})", loc(chain), loc(arm))
                    }
                    Err(err) => format!("{err:?}"),
                }
            };
            println!("{name}\t{at}\t{}\t{}", summarize(global), summarize(scoped));
        })
        .unwrap();
    result.expect("parsed observer");
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    let [_, scratch, path, flags @ ..] = &args[..] else {
        panic!("usage: repro SCRATCH SOURCE [FLAG ...]");
    };
    let flags: Vec<_> = flags.iter().map(|flag| flag.to_str().unwrap()).collect();
    check(Path::new(scratch), Path::new(path), &flags);
}
