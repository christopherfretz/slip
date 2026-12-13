use slip_kiln::kiln::ast::types::TypeNames;
use slip_kiln::{ParseOptions, kiln::pp::CondIx, tree::Tree};
use std::path::Path;

fn main() {
    let dir = Path::new("/build/wp185-r2-check/scope-repro");
    let source = std::fs::read_to_string(dir.join("pre.cpp")).unwrap();
    let tree = Tree::new(dir, "kiln-probe", &[("a.cpp", source.as_bytes())]).unwrap();
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    for flags in [&[][..], &["-DALT"][..]] {
        println!("flags {flags:?}");
        let (_, trace) = tree.parse(&tree.observer("a.cpp", "c++20", flags), &options, |unit| {
            let sm = unit.sm();
            let pp = unit.pp_record().unwrap();
            let off = |loc| sm.offset_of(loc).filter(|&(f, _)| f == unit.main_file().unwrap()).map(|(_, off)| off);
            for (i, row) in pp.conds().iter().enumerate() {
                if let (Some(hash), Some(end)) = (off(row.hash), off(row.end)) {
                    let group = pp.group(sm, CondIx::from_index(i)).and_then(|span| off(span.lo).zip(off(span.hi)));
                    println!("{i}: {hash}..{end} {:?} {:?} group={group:?} opener={:?} next={:?}", row.kind(), row.outcome(), row.opener().map(|id| id.index()), row.next().map(|id| id.index()));
                }
            }
            for point in ["inline int keep1", "inline int keep2() { return 3", "inline int other"] {
                let offset = source.find(point).unwrap() as u32;
                let opening = unit.placement_admissible(unit.main_file().unwrap(), offset).map(|place| {
                    let mut name = String::new();
                    unit.ast().write_decl_name(place.opening, false, &mut name);
                    name
                });
                println!("placement {offset} ({point}): {opening:?}");
            }
        }).unwrap();
        assert!(trace.is_some());
    }
}
