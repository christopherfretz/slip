use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Digest, Phase, Plan, Status};
use std::{env, fs};

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let [plan, id, local_root, remote_root, remove] = args.as_slice() else {
        panic!("usage: PLAN OBSERVER LOCAL_ROOT REMOTE_ROOT");
    };
    let id = Digest::from_hex(id).unwrap();
    let plan = Plan::from_bytes(&fs::read(plan).unwrap()).unwrap();
    let mut observer = plan.observers.into_iter().find(|o| o.id == id).unwrap();
    let localize = |bytes: &mut Vec<u8>| {
        *bytes = std::str::from_utf8(bytes).unwrap().replace(remote_root, local_root).into_bytes();
    };
    localize(&mut observer.command.directory);
    localize(&mut observer.main.path);
    for arg in &mut observer.command.argv {
        localize(arg);
    }

    let mut options = ParseOptions::default();
    let header = format!("{local_root}/src/llvm/include/llvm/Support/Compiler.h");
    let mut contents = fs::read(&header).unwrap();
    let mut offset = 0;
    for line in contents.split_inclusive_mut(|&byte| byte == b'\n') {
        let word = std::str::from_utf8(line).unwrap().trim_start();
        if (remove.contains("sal") && word.starts_with("#include <sal.h>"))
            || (word.starts_with("# include <sanitizer/")
                && ((remove.contains("msan") && word.contains("msan_interface"))
                    || (remove.contains("asan") && word.contains("asan_interface"))))
        {
            eprintln!("overlay omit Compiler.h@{offset} {}", word.trim_end());
            let end = line.len() - 1;
            line[..end].fill(b' ');
        }
        offset += line.len();
    }
    let overlay = [(header.as_bytes(), std::sync::Arc::<[u8]>::from(contents))];
    options.overlay = &overlay;
    options.written = true;
    options.pp_record = true;
    let (shard, result) = parse_observer_with(&observer, Phase::Map, 0, options, |unit| {
        let ast = unit.ast();
        let sm = unit.sm();
        let target = [("Casting.h", 800), ("Endian.h", 799), ("APInt.h", 843)];
        for ns in ast.namespace_defs() {
            let Some((file, opening)) = sm.offset_of(ns.namespace_kw) else { continue };
            let name = sm.file_name(file).rsplit('/').next().unwrap();
            if !target.contains(&(name, opening)) {
                continue;
            }
            let body = ast.decl_extent(ns.decl).expect("namespace has an extent").full;
            let mut cuts = vec![sm.offset_of(ns.lbrace).unwrap().1 + 1];
            for member in ast.members(ns.decl) {
                if let Some(extent) = ast.decl_extent(member) {
                    for loc in [extent.full.lo, extent.full.hi] {
                        if loc >= body.lo && loc <= body.hi {
                            if let Some((f, at)) = sm.offset_of(loc) {
                                if f == file {
                                    cuts.push(at);
                                }
                            }
                        }
                    }
                }
            }
            cuts.sort_unstable();
            cuts.dedup();
            for cut in cuts {
                eprintln!("query\t{name}\t{opening}\t{cut}\tglobal");
                let global = unit.placement_admissible(file, cut);
                eprintln!("query\t{name}\t{opening}\t{cut}\tscoped");
                let scoped = slip_kiln::openings::placement_admissible_in(
                    ast,
                    sm,
                    unit.pp_record(),
                    file,
                    cut,
                    ns.decl,
                );
                eprintln!("answer\t{name}\t{opening}\t{cut}\t{global:?}\t{scoped:?}");
            }
        }
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert!(result.is_some());
}
