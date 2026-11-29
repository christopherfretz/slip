//! review-180 probes on real disk (untracked; deleted after the review).

use std::path::Path;

use slip_digest::{Detail, FixedAs, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::hash::content_digest;
use slip_model::keys::{Key, KeyKind, Name, Parent, Rule, RuleTable};
use slip_model::transform::Ownership;
use slip_model::{Command, FileRef, Language, Observer, Phase};

struct Got {
    rows: Vec<String>,
    made: Vec<String>,
    fixed_m: Vec<String>,
    order_indet: bool,
    causes: String,
    errors: String,
}

fn run(root: &Path, main_name: &str, src: &str, args: &[&str], readonly: &[&str]) -> Got {
    let main_path = root.join(main_name);
    std::fs::write(&main_path, src).unwrap();
    let real_root = std::fs::canonicalize(root).unwrap();
    let real_main = std::fs::canonicalize(&main_path).unwrap();
    let real_main_bytes = real_main.as_os_str().as_encoded_bytes().to_vec();
    let mut argv: Vec<Vec<u8>> = vec![b"clang++".to_vec(), b"-std=c++20".to_vec()];
    for a in args {
        argv.push(a.as_bytes().to_vec());
    }
    argv.push(b"-c".to_vec());
    argv.push(real_main_bytes.clone());
    let command = Command {
        directory: real_root.as_os_str().as_encoded_bytes().to_vec(),
        argv,
        env: Vec::new(),
    };
    let obs = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef {
            path: real_main_bytes,
            size: src.len() as u64,
            content: content_digest(src.as_bytes()),
        },
        cost_hint: src.len() as u64,
        origins: Vec::new(),
    };
    let rule = Rule {
        parent: Parent::Root,
        kind: KeyKind::Namespace,
        name: Name::Identifier(b"acme".to_vec()),
        disc: None,
        to_parent: Parent::Root,
        to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![real_root.as_os_str().as_encoded_bytes().to_vec()],
        readonly: readonly
            .iter()
            .map(|r| real_root.join(r).as_os_str().as_encoded_bytes().to_vec())
            .collect(),
        rebuilt: Vec::new(),
    };
    let order_key =
        Key { parent: Parent::Root, kind: KeyKind::Order, name: Name::Order, disc: None }.id();
    let mut p_opts = ParseOptions::default();
    p_opts.pp_record = true;
    let (shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        let inc = unit.inclusions().expect("pp_record enabled");
        let rows: Vec<String> = inc
            .rows
            .iter()
            .map(|r| {
                format!(
                    "{:?} {} file={:?} parent={:?} hu={} sk={:?}",
                    r.outcome,
                    r.written,
                    r.file.map(|f| unit.sm().file_name(f).to_owned()),
                    r.parent,
                    r.is_header_import,
                    r.skipped_conds.iter().map(|c| (c.read_def_files.iter().map(|&f| unit.sm().file_name(f).to_owned()).collect::<Vec<_>>(), 0usize)).collect::<Vec<_>>()
                )
            })
            .collect();
        let mut rows = rows;
        rows.push(format!("main_sk={} imported_sk={:?}", inc.main_skipped_conds.len(), inc.imported_skipped_conds.iter().map(|c| (c.file.map(|f| unit.sm().file_name(f).to_owned()), c.read_def_files.len())).collect::<Vec<_>>()));
        if unit.errors() != 0 {
            return (rows, None);
        }
        let subject = |p: &[u8]| p.to_vec();
        let subj_id = |f: slip_kiln::kiln::source::FileId| {
            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
        };
        let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subj_id);
        let d_opts = Options {
            rules: &table,
            read_only: ReadOnly::files(&ro),
            existing: &[],
            existing_local: &[],
            detail: Detail::All,
            names: true,
            rule_use: true,
            owned_lists: false,
        };
        (rows, Some(slip_digest::map::digest_unit(unit, &d_opts, &subject).expect("digest")))
    })
    .expect("parse");
    let Some((rows, out)) = res else {
        return Got {
            rows: Vec::new(),
            made: Vec::new(),
            fixed_m: Vec::new(),
            order_indet: false,
            causes: String::new(),
            errors: format!("{:?} {}", shard.outcome.status, shard.outcome.message),
        };
    };
    let Some(out) = out else {
        return Got {
            rows,
            made: Vec::new(),
            fixed_m: Vec::new(),
            order_indet: false,
            causes: String::new(),
            errors: format!("errors: {}", shard.outcome.message),
        };
    };
    let ord = out
        .digests
        .groups
        .iter()
        .flat_map(|g| g.units.iter().flatten())
        .find(|u| u.key == order_key)
        .copied()
        .expect("<order>");
    Got {
        rows,
        made: out.made.iter().map(|m| m.name.clone()).collect(),
        fixed_m: out.fixed.iter().filter(|f| f.as_ == FixedAs::M).map(|f| f.name.clone()).collect(),
        order_indet: ord.flags & 1 != 0,
        causes: format!("{:?}", out.causes),
        errors: String::new(),
    }
}

fn fresh(name: &str) -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(root.join("own")).unwrap();
    std::fs::create_dir_all(root.join("dep")).unwrap();
    root
}

const OWN: &str = "#pragma once\nnamespace acme { struct T { int v; }; }\n";
const USE: &str = "int u(acme::T* p) { return p->v; }\n";

fn report(case: &str, g: &Got) -> String {
    format!(
        "== {case}\n  errors: {}\n  rows:\n    {}\n  made: {:?}\n  fixed M: {:?}\n  order indeterminate: {} causes: {}\n",
        g.errors,
        g.rows.join("\n    "),
        g.made,
        g.fixed_m,
        g.order_indet,
        g.causes
    )
}

fn closed(g: &Got) -> bool {
    g.errors.is_empty() && g.made.is_empty() && g.fixed_m.iter().any(|n| n == "acme::T")
}

#[test]
fn zz_probes() {
    let mut log = String::new();
    let mut bad = Vec::new();

    // A. #include_next from a read-only wrapper skips the owned header.
    let root = fresh("zz180-include-next");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(
        root.join("dep/own.h"),
        "#pragma once\n#include_next <own.h>\nnamespace dep_ns { void k(); }\n",
    )
    .unwrap();
    let inc_dep = format!("-I{}", root.join("dep").display());
    let inc_own = format!("-I{}", root.join("own").display());
    let g = run(
        &root,
        "main.cpp",
        &format!("#include \"own/own.h\"\n#include <own.h>\n{USE}"),
        &[&inc_dep, &inc_own],
        &["dep"],
    );
    log += &report("A include_next", &g);
    if !closed(&g) {
        bad.push("A");
    }

    // B1. -include of a read-only file that includes the owned header.
    let root = fresh("zz180-forced-ro");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("dep/dep.h"), "#include \"../own/own.h\"\n").unwrap();
    let forced = root.join("dep/dep.h").display().to_string();
    let g = run(
        &root,
        "main.cpp",
        &format!("#include \"own/own.h\"\n{USE}"),
        &["-include", &forced],
        &["dep"],
    );
    log += &report("B1 -include RO first", &g);
    if !closed(&g) {
        bad.push("B1");
    }

    // B2. -include owned first, then -include of a read-only file that skips it.
    let forced_own = root.join("own/own.h").display().to_string();
    let g = run(
        &root,
        "main2.cpp",
        &format!("{USE}"),
        &["-include", &forced_own, "-include", &forced],
        &["dep"],
    );
    log += &report("B2 -include owned then -include RO", &g);
    if !closed(&g) {
        bad.push("B2");
    }

    // B3. -include owned, main includes RO dep.h that skips it.
    let g = run(
        &root,
        "main3.cpp",
        &format!("#include \"dep/dep.h\"\n{USE}"),
        &["-include", &forced_own],
        &["dep"],
    );
    log += &report("B3 -include owned, RO in main", &g);
    if !closed(&g) {
        bad.push("B3");
    }

    // C. A hard link (build volume) of the owned header under the read-only directory.
    let root = fresh("zz180-hardlink");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::hard_link(root.join("own/own.h"), root.join("dep/own_link.h")).unwrap();
    std::fs::write(root.join("dep/dep.h"), "#include \"own_link.h\"\n").unwrap();
    let g = run(
        &root,
        "main.cpp",
        &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"),
        &[],
        &["dep"],
    );
    log += &report("C1 hard link, owned spelling first", &g);
    if !closed(&g) {
        bad.push("C1");
    }
    let g = run(
        &root,
        "main2.cpp",
        &format!("#include \"dep/dep.h\"\n#include \"own/own.h\"\n{USE}"),
        &[],
        &["dep"],
    );
    log += &report("C2 hard link, read-only spelling first", &g);
    if !closed(&g) {
        bad.push("C2");
    }
    // C3. guard instead of pragma once.
    std::fs::remove_file(root.join("dep/own_link.h")).unwrap();
    std::fs::write(
        root.join("own/own.h"),
        "#ifndef OWN_H\n#define OWN_H\nnamespace acme { struct T { int v; }; }\n#endif\n",
    )
    .unwrap();
    std::fs::hard_link(root.join("own/own.h"), root.join("dep/own_link.h")).unwrap();
    let g = run(
        &root,
        "main3.cpp",
        &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"),
        &[],
        &["dep"],
    );
    log += &report("C3 hard link, guard, owned spelling first", &g);
    if !closed(&g) {
        bad.push("C3");
    }

    // D. A header-unit import in a read-only header of an owned header entered first.
    let root = fresh("zz180-header-unit");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("dep/dep.h"), "import \"../own/own.h\";\n").unwrap();
    let g = run(
        &root,
        "main.cpp",
        &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"),
        &[],
        &["dep"],
    );
    log += &report("D header-unit import", &g);
    if !closed(&g) {
        bad.push("D");
    }

    eprintln!("{log}");
    assert!(bad.is_empty(), "not closed: {bad:?}\n{log}");
}

fn w1(g: &Got) -> bool {
    g.errors.is_empty() && g.order_indet && g.causes.contains("skipped-group-in-tainted-file")
}

#[test]
fn zz_probes_b() {
    let mut log = String::new();
    let mut bad = Vec::new();
    // E1. A tainted owned file entered by -include, with a skipped group.
    let root = fresh("zz180b-forced-group");
    std::fs::write(
        root.join("own/x.h"),
        "#pragma once\n#if DEP_WANTS_Y\n#include \"y.h\"\n#endif\nnamespace acme { struct T { int v; }; }\n",
    )
    .unwrap();
    std::fs::write(root.join("own/y.h"), "#pragma once\nnamespace acme { struct Y { int v; }; }\n").unwrap();
    std::fs::write(root.join("dep/dep.h"), "#define DEP_WANTS_Y 1\n#include \"../own/x.h\"\n").unwrap();
    let forced_x = root.join("own/x.h").display().to_string();
    let g = run(&root, "main.cpp", &format!("#include \"dep/dep.h\"\n{USE}"), &["-include", &forced_x], &["dep"]);
    log += &report("E1 -include tainted file with skipped group", &g);
    if !w1(&g) {
        bad.push("E1");
    }
    // E2. A skipped group holding #include_next in a tainted owned file.
    let root = fresh("zz180b-include-next-group");
    std::fs::create_dir_all(root.join("sys")).unwrap();
    std::fs::write(
        root.join("own/x.h"),
        "#pragma once\n#if DEP_WANTS_Y\n#include_next <x.h>\n#endif\nnamespace acme { struct T { int v; }; }\n",
    )
    .unwrap();
    std::fs::write(root.join("sys/x.h"), "#pragma once\nnamespace acme { struct Y { int v; }; }\n").unwrap();
    std::fs::write(root.join("dep/dep.h"), "#define DEP_WANTS_Y 1\n#include <x.h>\n").unwrap();
    let inc_own = format!("-I{}", root.join("own").display());
    let inc_sys = format!("-I{}", root.join("sys").display());
    let g = run(&root, "main.cpp", &format!("#include <x.h>\n#include \"dep/dep.h\"\n{USE}"), &[&inc_own, &inc_sys], &["dep"]);
    log += &report("E2 include_next in skipped group", &g);
    if !w1(&g) {
        bad.push("E2");
    }
    // E3. The main file itself tainted (a read-only header includes it), main has a skipped group.
    let root = fresh("zz180b-main-tainted");
    std::fs::write(root.join("dep/dep.h"), "#include \"../main.cpp\"\n").unwrap();
    let g = run(
        &root,
        "main.cpp",
        &format!("#ifndef MAIN_G\n#define MAIN_G\n#include \"dep/dep.h\"\n#if 0\n#include \"nope.h\"\n#endif\n{OWN_BODY}{USE}#endif\n"),
        &[],
        &["dep"],
    );
    log += &report("E3 main file tainted with skipped group", &g);
    if !w1(&g) {
        bad.push("E3");
    }
    eprintln!("{log}");
    assert!(bad.is_empty(), "not refused: {bad:?}\n{log}");
}

const OWN_BODY: &str = "namespace acme { struct T { int v; }; }\n";

// review-180c probes: header units and the command line.
#[test]
fn zz_probes_c() {
    let mut log = String::new();
    // H1. A skipped group inside an imported read-only header unit whose
    // condition reads an owned file's macro (the header unit includes it).
    let root = fresh("zz180c-hu-group");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("own/cfg.h"), "#pragma once\n#define OWN_HAS_T 1\n").unwrap();
    std::fs::write(
        root.join("dep/hu.h"),
        "#include \"../own/cfg.h\"\n#ifndef OWN_HAS_T\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n",
    )
    .unwrap();
    std::fs::write(root.join("dep/dep.h"), "import \"hu.h\";\n").unwrap();
    let g = run(&root, "main.cpp", &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"), &[], &["dep"]);
    log += &report("H1 skipped group in RO header unit reading owned macro", &g);
    // H2. An import of a read-only header unit that includes an owned header entered first.
    let root = fresh("zz180c-hu-wrap");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("dep/wrap.h"), "#include \"../own/own.h\"\nnamespace dep_ns { void k(); }\n").unwrap();
    std::fs::write(root.join("dep/dep.h"), "import \"wrap.h\";\n").unwrap();
    let g = run(&root, "main.cpp", &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"), &[], &["dep"]);
    log += &report("H2 import RO header unit that includes owned header", &g);
    // H2b. The same with an owned header unit.
    let root = fresh("zz180c-hu-wrap-owned");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("own/wrap.h"), "#include \"own.h\"\nnamespace own2 { void k(); }\n").unwrap();
    std::fs::write(root.join("dep/dep.h"), "import \"../own/wrap.h\";\n").unwrap();
    let g = run(&root, "main.cpp", &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"), &[], &["dep"]);
    log += &report("H2b import owned header unit that includes owned header", &g);
    // H3. A skipped group holding an import in a tainted owned file.
    let root = fresh("zz180c-import-in-group");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("own/x.h"), "#pragma once\n#if DEP_WANTS_Y\nimport \"own.h\";\n#endif\nnamespace xns { int x(); }\n").unwrap();
    std::fs::write(root.join("dep/dep.h"), "#define DEP_WANTS_Y 1\n#include \"../own/x.h\"\n").unwrap();
    let g = run(&root, "main.cpp", &format!("#include \"own/x.h\"\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"), &[], &["dep"]);
    log += &report("H3 import in skipped group of tainted file", &g);
    // K1. -D of the external guard on the observer's command line.
    let root = fresh("zz180c-cmdline-guard");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("dep/dep.h"), "#ifndef OWN_H\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n").unwrap();
    let g = run(&root, "main.cpp", &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"), &["-DOWN_H"], &["dep"]);
    log += &report("K1 -DOWN_H on the observer's command line", &g);
    // K2. -DDEP_NO_OWN on the observer's command line.
    let root = fresh("zz180c-cmdline-dep");
    std::fs::write(root.join("own/own.h"), OWN).unwrap();
    std::fs::write(root.join("dep/dep.h"), "#ifndef DEP_NO_OWN\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n").unwrap();
    let g = run(&root, "main.cpp", &format!("#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"), &["-DDEP_NO_OWN"], &["dep"]);
    log += &report("K2 -DDEP_NO_OWN on the observer's command line", &g);
    // K3. -UOWN... owned #undef of a command-line macro (sweep fix 1, control).
    let g = run(&root, "main2.cpp", &format!("#undef DEP_NO_OWN\n#define DEP_NO_OWN 1\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n{USE}"), &["-DDEP_NO_OWN"], &["dep"]);
    log += &report("K3 owned redefinition of a -D macro", &g);
    eprintln!("{log}");
}

// review-180c cost probe: generated headers with thousands of groups.
fn timed(root: &Path, src: &str, readonly: &[&str]) -> String {
    let main_path = root.join("main.cpp");
    std::fs::write(&main_path, src).unwrap();
    let real_root = std::fs::canonicalize(root).unwrap();
    let real_main = std::fs::canonicalize(&main_path).unwrap();
    let real_main_bytes = real_main.as_os_str().as_encoded_bytes().to_vec();
    let argv: Vec<Vec<u8>> = vec![b"clang++".to_vec(), b"-std=c++20".to_vec(), b"-c".to_vec(), real_main_bytes.clone()];
    let command = Command { directory: real_root.as_os_str().as_encoded_bytes().to_vec(), argv, env: Vec::new() };
    let obs = Observer {
        id: command.observer_id(),
        command,
        language: Language::Cxx,
        main: FileRef { path: real_main_bytes, size: src.len() as u64, content: content_digest(src.as_bytes()) },
        cost_hint: src.len() as u64,
        origins: Vec::new(),
    };
    let rule = Rule {
        parent: Parent::Root, kind: KeyKind::Namespace, name: Name::Identifier(b"acme".to_vec()),
        disc: None, to_parent: Parent::Root, to_name: Name::Identifier(b"legacy".to_vec()),
    };
    let table = RuleTable::new(vec![rule]).expect("table");
    let ownership = Ownership {
        owned: vec![real_root.as_os_str().as_encoded_bytes().to_vec()],
        readonly: readonly.iter().map(|r| real_root.join(r).as_os_str().as_encoded_bytes().to_vec()).collect(),
        rebuilt: Vec::new(),
    };
    let mut p_opts = ParseOptions::default();
    p_opts.pp_record = true;
    let t0 = std::time::Instant::now();
    let (_shard, res) = parse_observer_with(&obs, Phase::Verify, 1, p_opts, |unit| {
        let t_parse = t0.elapsed();
        let inc = unit.inclusions().expect("pp_record");
        let rec = unit.pp_record().expect("rec");
        let t1 = std::time::Instant::now();
        let again = slip_kiln::inclusions::Inclusions::from_record(rec, unit.sm(), inc.main_file);
        let t_from = t1.elapsed();
        let nconds: usize = again.rows.iter().map(|r| r.skipped_conds.len()).sum::<usize>() + again.main_skipped_conds.len();
        let subject = |p: &[u8]| p.to_vec();
        let subj_id = |f: slip_kiln::kiln::source::FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
        let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subj_id);
        let mut t_dig = Vec::new();
        for r in [ReadOnly::files(&ro), ReadOnly::EVERY_FILE] {
            let d_opts = Options { rules: &table, read_only: r, existing: &[], existing_local: &[], detail: Detail::All, names: true, rule_use: true, owned_lists: false };
            let t2 = std::time::Instant::now();
            let out = slip_digest::map::digest_unit(unit, &d_opts, &subject).expect("digest");
            t_dig.push((t2.elapsed(), format!("{:?}", out.causes).len()));
        }
        format!("parse(incl. from_record) {:?}; from_record again {:?}; rows {} skipped conds {}; digest per-file {:?}, every-file {:?}; errors {}",
            t_parse, t_from, again.rows.len(), nconds, t_dig[0].0, t_dig[1].0, unit.errors())
    })
    .expect("parse");
    res.unwrap_or_default()
}

#[test]
fn zz_cost() {
    let n: usize = std::env::var("ZZ_N").ok().and_then(|v| v.parse().ok()).unwrap_or(4000);
    let mut log = String::new();
    // G1: n skipped groups reading never-defined macros, in a read-only header.
    let root = fresh("zz180c-cost-g1");
    let mut g = String::new();
    for i in 0..n { g += &format!("#ifdef ZZ_M{i}\nint zz_{i};\n#endif\n"); }
    std::fs::write(root.join("dep/gen.h"), &g).unwrap();
    log += &format!("G1 n={n}: {}\n", timed(&root, "#include \"dep/gen.h\"\nint main() {}\n", &["dep"]));
    // G1b: the same groups each reading an owned macro definition (taken: #ifndef of defined).
    let mut g = String::from("");
    for i in 0..n { g += &format!("#ifndef OWN_M\nint zz_{i};\n#endif\n"); }
    std::fs::write(root.join("dep/gen2.h"), &g).unwrap();
    log += &format!("G1b n={n}: {}\n", timed(&root, "#define OWN_M 1\n#include \"dep/gen2.h\"\nint main() {}\n", &["dep"]));
    // G2: n define/undef pairs of one macro, then n skipped #ifdef of it.
    let root = fresh("zz180c-cost-g2");
    let mut g = String::new();
    for _ in 0..n { g += "#define ZZX 1\n#undef ZZX\n"; }
    for i in 0..n { g += &format!("#ifdef ZZX\nint zz_{i};\n#endif\n"); }
    std::fs::write(root.join("dep/gen.h"), &g).unwrap();
    log += &format!("G2 n={n}: {}\n", timed(&root, "#include \"dep/gen.h\"\nint main() {}\n", &["dep"]));
    // G3: an X-macro .def included n/4 times, alternately with an optional macro defined.
    let root = fresh("zz180c-cost-g3");
    std::fs::write(root.join("dep/x.def"), "#ifdef XOPT\nXOPT(a)\n#endif\n#ifdef XNONE\n#endif\n#undef XOPT\n").unwrap();
    let mut m = String::new();
    for i in 0..n / 4 {
        if i % 2 == 0 { m += &format!("#define XOPT(x) int x##{i};\n"); }
        m += "#include \"dep/x.def\"\n";
    }
    m += "int main() {}\n";
    log += &format!("G3 n/4={}: {}\n", n / 4, timed(&root, &m, &["dep"]));
    eprintln!("{log}");
}

// review-180c mutant c6: a read-only main file whose skipped group reads an owned macro.
#[test]
fn zz_probes_c6() {
    let root = fresh("zz180c-ro-main");
    std::fs::write(root.join("own/own.h"), "#ifndef OWN_H\n#define OWN_H\nnamespace acme { struct T { int v; }; }\n#endif\n").unwrap();
    let forced = root.join("own/own.h").display().to_string();
    let g = run(&root, "dep/m.cpp", &format!("#ifndef OWN_H\n#include \"../own/own.h\"\n#endif\n{USE}"), &["-include", &forced], &["dep"]);
    eprintln!("{}", report("U2 RO main file, owned guard read by its skipped group", &g));
}


// ===================== review D additions =====================
const OWN_G: &str = "#ifndef Y_H\n#define Y_H\nnamespace acme { struct T { int v; }; }\n#endif\n";
const MAIN_G: &str = "#include \"own/own.h\"\n";

fn row(tag: &str, g: &Got) -> String {
    format!("ZZROW {tag}: errors={:?} made={:?} fixed_m={:?} order_indet={} causes={}\n", g.errors, g.made, g.fixed_m, g.order_indet, g.causes)
}

#[test]
fn zz_d_include_next() {
    let mut log = String::new();
    // N1: influence in the include_next'ed header, skip in the first one.
    let root = fresh("zz180d-inext1");
    std::fs::create_dir_all(root.join("dep/inc1")).unwrap();
    std::fs::create_dir_all(root.join("dep/inc2")).unwrap();
    std::fs::write(root.join("own/own.h"), OWN_G).unwrap();
    std::fs::write(root.join("dep/inc1/dep.h"), "#include_next <dep.h>\n#ifndef DEP_SKIP_Y\n#include \"../../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n").unwrap();
    std::fs::write(root.join("dep/inc2/dep.h"), "#ifdef Y_H\n#define DEP_SKIP_Y 1\n#endif\n").unwrap();
    let g = run(&root, "main.cpp", &format!("{MAIN_G}#include <dep.h>\n{USE}"), &["-Idep/inc1", "-Idep/inc2"], &["dep"]);
    log += &row("N1 include_next: influence in next header", &g);
    // N2: an influenced #include_next defines the derived macro.
    let root = fresh("zz180d-inext2");
    std::fs::create_dir_all(root.join("dep/inc1")).unwrap();
    std::fs::create_dir_all(root.join("dep/inc2")).unwrap();
    std::fs::write(root.join("own/own.h"), OWN_G).unwrap();
    std::fs::write(root.join("dep/inc1/dep.h"), "#ifdef Y_H\n#include_next <dep.h>\n#endif\n#ifndef DEP_SKIP_Y\n#include \"../../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n").unwrap();
    std::fs::write(root.join("dep/inc2/dep.h"), "#define DEP_SKIP_Y 1\n").unwrap();
    let g = run(&root, "main.cpp", &format!("{MAIN_G}#include <dep.h>\n{USE}"), &["-Idep/inc1", "-Idep/inc2"], &["dep"]);
    log += &row("N2 influenced include_next", &g);
    // N3: owned guard read directly in the include_next'ed header (control).
    let root = fresh("zz180d-inext3");
    std::fs::create_dir_all(root.join("dep/inc1")).unwrap();
    std::fs::create_dir_all(root.join("dep/inc2")).unwrap();
    std::fs::write(root.join("own/own.h"), OWN_G).unwrap();
    std::fs::write(root.join("dep/inc1/dep.h"), "#include_next <dep.h>\nnamespace dep_ns { void k(); }\n").unwrap();
    std::fs::write(root.join("dep/inc2/dep.h"), "#ifndef Y_H\n#include \"../../own/own.h\"\n#endif\n").unwrap();
    let g = run(&root, "main.cpp", &format!("{MAIN_G}#include <dep.h>\n{USE}"), &["-Idep/inc1", "-Idep/inc2"], &["dep"]);
    log += &row("N3 include_next: external guard in next header", &g);
    eprintln!("{log}");
}

#[test]
fn zz_d_cmdline() {
    let mut log = String::new();
    let dep = "#ifdef DEP_WANT_Y\n#include \"../own/own.h\"\n#endif\nnamespace dep_ns { void k(); }\n";
    let mk = |n: &str| {
        let root = fresh(n);
        std::fs::write(root.join("own/own.h"), OWN_G).unwrap();
        std::fs::write(root.join("dep/dep.h"), dep).unwrap();
        root
    };
    let r = mk("zz180d-cl1");
    log += &row("C1 -U then -D, no owned directive", &run(&r, "main.cpp", &format!("{MAIN_G}#include \"dep/dep.h\"\n{USE}"), &["-UDEP_WANT_Y", "-DDEP_WANT_Y=1"], &["dep"]));
    log += &row("C2 -D then -U, owned define+undef", &run(&r, "m2.cpp", &format!("{MAIN_G}#define DEP_WANT_Y 1\n#undef DEP_WANT_Y\n#include \"dep/dep.h\"\n{USE}"), &["-DDEP_WANT_Y=1", "-UDEP_WANT_Y"], &["dep"]));
    log += &row("C3 -U then -D, owned undef", &run(&r, "m3.cpp", &format!("{MAIN_G}#undef DEP_WANT_Y\n#include \"dep/dep.h\"\n{USE}"), &["-UDEP_WANT_Y", "-DDEP_WANT_Y=1"], &["dep"]));
    log += &row("C4 -D -U -D, owned undef", &run(&r, "m4.cpp", &format!("{MAIN_G}#undef DEP_WANT_Y\n#include \"dep/dep.h\"\n{USE}"), &["-DDEP_WANT_Y=1", "-UDEP_WANT_Y", "-DDEP_WANT_Y=2"], &["dep"]));
    log += &row("C5 -D, owned push/undef, no pop", &run(&r, "m5.cpp", &format!("{MAIN_G}#pragma push_macro(\"DEP_WANT_Y\")\n#undef DEP_WANT_Y\n#include \"dep/dep.h\"\n{USE}"), &["-DDEP_WANT_Y=1"], &["dep"]));
    log += &row("C6 -include owned header that undefs a -D macro", &{
        std::fs::write(r.join("own/pre.h"), "#undef DEP_WANT_Y\n").unwrap();
        let forced = std::fs::canonicalize(r.join("own/pre.h")).unwrap().display().to_string();
        run(&r, "m6.cpp", &format!("{MAIN_G}#include \"dep/dep.h\"\n{USE}"), &["-DDEP_WANT_Y=1", "-include", &forced], &["dep"])
    });
    eprintln!("{log}");
}

#[test]
fn zz_d_cost_names() {
    use std::fmt::Write as _;
    let n: usize = std::env::var("ZZ_NAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(10000);
    let k: usize = std::env::var("ZZ_TIMES").ok().and_then(|v| v.parse().ok()).unwrap_or(10);
    let mut log = String::new();
    // X1: n names each #define'd and #undef'd k times, then one skipped #ifdef of each.
    let root = fresh("zz180d-cost-x1");
    let mut g = String::new();
    for i in 0..n { for _ in 0..k { let _ = write!(g, "#define ZN{i} 1\n#undef ZN{i}\n"); } }
    for i in 0..n { let _ = write!(g, "#ifdef ZN{i}\nint zz_{i};\n#endif\n"); }
    std::fs::write(root.join("dep/gen.h"), &g).unwrap();
    log += &format!("X1 names={n} times={k}: {}\n", timed(&root, "#include \"dep/gen.h\"\nint main() {}\n", &["dep"]));
    // X2: interleaved: per name, k pairs each followed by a skipped #ifdef.
    let root = fresh("zz180d-cost-x2");
    let mut g = String::new();
    for i in 0..n { for _ in 0..k { let _ = write!(g, "#define ZN{i} 1\n#undef ZN{i}\n#ifdef ZN{i}\n#endif\n"); } }
    std::fs::write(root.join("dep/gen.h"), &g).unwrap();
    log += &format!("X2 interleaved names={n} times={k}: {}\n", timed(&root, "#include \"dep/gen.h\"\nint main() {}\n", &["dep"]));
    // X3: owned undefs (cleared) of n read-only names, then skipped reads.
    let root = fresh("zz180d-cost-x3");
    let mut cfg = String::new();
    for i in 0..n { let _ = writeln!(cfg, "#define ZN{i} 1"); }
    let mut own = String::new();
    for i in 0..n { let _ = writeln!(own, "#undef ZN{i}"); }
    let mut dep = String::new();
    for i in 0..n { let _ = write!(dep, "#ifdef ZN{i}\nint zz_{i};\n#endif\n"); }
    std::fs::write(root.join("dep/cfg.h"), &cfg).unwrap();
    std::fs::write(root.join("own/u.h"), &own).unwrap();
    std::fs::write(root.join("dep/gen.h"), &dep).unwrap();
    log += &format!("X3 cleared names={n}: {}\n", timed(&root, "#include \"dep/cfg.h\"\n#include \"own/u.h\"\n#include \"dep/gen.h\"\nint main() {}\n", &["dep"]));
    // X4: a deep include stack (depth 150) where each level defines, undefines and tests ZZX.
    let root = fresh("zz180d-cost-x4");
    let depth = 150;
    for d in 0..depth {
        let mut s = String::new();
        for _ in 0..20 { s += "#define ZZX 1\n#undef ZZX\n#ifdef ZZX\n#endif\n"; }
        if d + 1 < depth { let _ = writeln!(s, "#include \"l{}.h\"", d + 1); }
        for _ in 0..20 { s += "#ifdef ZZX\n#endif\n#define ZZX 1\n#undef ZZX\n"; }
        std::fs::write(root.join(format!("dep/l{d}.h")), s).unwrap();
    }
    log += &format!("X4 depth={depth}: {}\n", timed(&root, "#include \"dep/l0.h\"\nint main() {}\n", &["dep"]));
    eprintln!("{log}");
}

#[test]
fn zz_d_pp_record_cost() {
    let file = std::env::var("ZZ_TU").unwrap_or_else(|_| "/build/slip-helper/corpus/llvm/src/llvm/lib/Support/APFloat.cpp".into());
    let dir = b"/build/slip-helper/corpus/llvm/build/lib/Support".to_vec();
    let flags = "-DGTEST_HAS_RTTI=0 -D_GNU_SOURCE -D__STDC_CONSTANT_MACROS -D__STDC_FORMAT_MACROS -D__STDC_LIMIT_MACROS -I/build/slip-helper/corpus/llvm/build/lib/Support -I/build/slip-helper/corpus/llvm/src/llvm/lib/Support -I/build/slip-helper/corpus/llvm/build/include -I/build/slip-helper/corpus/llvm/src/llvm/include -O3 -DNDEBUG -std=c++17 -fno-exceptions -fno-rtti";
    let mut argv: Vec<Vec<u8>> = vec![b"/usr/bin/clang++-19".to_vec()];
    argv.extend(flags.split(' ').map(|s| s.as_bytes().to_vec()));
    argv.push(b"-c".to_vec());
    argv.push(file.as_bytes().to_vec());
    let src = std::fs::read(&file).unwrap();
    let command = Command { directory: dir, argv, env: Vec::new() };
    let obs = Observer {
        id: command.observer_id(), command, language: Language::Cxx,
        main: FileRef { path: file.as_bytes().to_vec(), size: src.len() as u64, content: content_digest(&src) },
        cost_hint: src.len() as u64, origins: Vec::new(),
    };
    let ownership = Ownership {
        owned: vec![b"/build/slip-helper/corpus/llvm/src/llvm".to_vec()],
        readonly: vec![b"/usr".to_vec()],
        rebuilt: Vec::new(),
    };
    let mut log = String::new();
    for round in 0..3 {
        for pp in [false, true] {
            let mut p = ParseOptions::default();
            p.written = true;
            p.pp_record = pp;
            let t0 = std::time::Instant::now();
            let (_s, res) = parse_observer_with(&obs, Phase::Map, 1, p, |unit| {
                let tp = t0.elapsed();
                let t1 = std::time::Instant::now();
                let subject = |p: &[u8]| p.to_vec();
                let out = slip_digest::map::map_unit_owned(unit, &ownership, &subject);
                let lists = out.map(|o| o.map(|o| (o.owned_lists.len(), o.owned_lists.iter().map(|l| l.spaces.len()).sum::<usize>())));
                (tp, t1.elapsed(), unit.errors(), format!("{lists:?}"), unit.inclusions().map(|i| (i.rows.len(), i.stream.events.len())))
            }).unwrap();
            let (tp, tw, errs, lists, inc) = res.unwrap();
            log += &format!("ZZROW round={round} pp_record={pp}: parse {tp:?} owned-walk {tw:?} errors {errs} lists {lists} inc {inc:?} total {:?}\n", t0.elapsed());
        }
    }
    eprintln!("{log}");
}
