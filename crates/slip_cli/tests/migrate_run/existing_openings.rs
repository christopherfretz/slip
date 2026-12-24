//! Owned code that already opens the destination namespace (WP-660,
//! `spec/migrate.md` §8). The declaration that the gate verifies with names
//! the openings that no listed entity keeps; without them verify reports the
//! namespace as removed, and nothing of the reader is published.

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use slip_model::declared::Declared;
use slip_model::keys::Parent;
use slip_model::migrate::namespace_parent;

use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];

struct Program<'a> {
    name: &'a str,
    oldest: &'a str,
    /// As `<namespace below acme>@<file>`, the first part empty for `acme`.
    openings: Vec<String>,
    policy: String,
    /// By path from the owned tree.
    files: Vec<(String, String)>,
}

fn programs() -> Vec<Program<'static>> {
    let mut out: Vec<Program<'_>> = Vec::new();
    for line in include_str!("existing_openings.txt").lines() {
        if let Some(head) = line.strip_prefix("//== ") {
            let head: Vec<_> = head.split(' ').collect();
            let openings = head[2..].iter().filter(|o| **o != "-");
            out.push(Program {
                name: head[0],
                oldest: head[1],
                openings: openings
                    .map(|o| if o.contains('@') { (*o).to_owned() } else { format!("@{o}") })
                    .collect(),
                policy: String::new(),
                files: vec![(format!("{}.cpp", head[0]), String::new())],
            });
            continue;
        }
        let Some(program) = out.last_mut() else { continue };
        if line.starts_with("//stay ") {
            program.policy += &line[2..];
            program.policy += "\n";
        } else if let Some(file) = line.strip_prefix("//-- ") {
            let (dir, file) = file.strip_prefix("../").map_or(("", file), |f| ("../", f));
            program.files.push((format!("{dir}{}_{file}", program.name), String::new()));
        } else {
            let text = &mut program.files.last_mut().unwrap().1;
            text.push_str(line);
            text.push('\n');
        }
    }
    out
}

fn sources<'a>(program: &'a Program<'_>) -> impl Iterator<Item = &'a str> {
    program
        .files
        .iter()
        .map(|(file, _)| file.as_str())
        .filter(|file| Path::new(file).extension().is_some_and(|e| e == "cpp"))
}

/// Links the program with `compiler` and runs it.
fn value(mut compiler: Command, src: &Path, program: &Program<'_>, standard: &str) -> i32 {
    let executable = src.with_file_name(format!("run-{}", program.name));
    compiler.arg(format!("-std={standard}")).arg("-w");
    compiler.args(sources(program).map(|file| src.join(file)));
    let output = compiler.arg("-o").arg(&executable).output().unwrap();
    assert!(output.status.success(), "{}: {output:?}", program.name);
    proc::program(&executable).status().unwrap().code().expect("the program crashed")
}

/// The declared openings, as [`Program::openings`] writes them.
fn declared_openings(declared: &Path, src: &Path) -> BTreeSet<String> {
    let key = |path: &[&str]| {
        let path: Vec<_> = path.iter().map(|name| name.as_bytes().to_vec()).collect();
        let Parent::Unit(key) = namespace_parent(&path) else { panic!("no namespace") };
        key
    };
    let names: BTreeMap<_, _> = [("", key(&["acme"]))]
        .into_iter()
        .chain(["n", "v1", "x", "y"].map(|below| (below, key(&["acme", below]))))
        .map(|(name, key)| (key, name))
        .collect();
    let declared = Declared::from_bytes(&fs::read(declared).unwrap()).unwrap();
    let opening = |o: &slip_model::declared::ExistingOpening| {
        let file = std::str::from_utf8(&o.file).unwrap();
        let file = file.strip_prefix(&format!("{}/", src.display())).unwrap_or(file);
        format!("{}@{file}", names[&o.key])
    };
    declared.existing_openings().iter().map(opening).collect()
}

/// The programs of one standard are the readers of two migrations, each with
/// names of its own. The `pair_` ones need a using-directive for each half of
/// `legacy`, and the run writes the pair only where the destination has no
/// entity (WP-647): the entities of the others would keep them back.
fn check(standard: &str) {
    let all = programs().into_iter().filter(|p| p.oldest <= standard);
    let (pairs, others): (Vec<_>, Vec<_>) = all.partition(|p| p.name.starts_with("pair_"));
    for (tag, programs) in [("pairs", pairs), ("others", others)] {
        if !programs.is_empty() {
            migrate(standard, tag, &programs);
        }
    }
}

fn migrate(standard: &str, tag: &str, programs: &[Program<'_>]) {
    let root = test_root(&format!("existing-openings-{tag}-{standard}"));
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    for (file, text) in programs.iter().flat_map(|p| &p.files) {
        fs::write(src.join(file), text).unwrap();
    }
    let gcc = proc::tool("g++-14").arg("--version").output().is_ok_and(|o| o.status.success());
    if !gcc {
        eprintln!("existing openings, {standard}: no g++-14, the g++ half is SKIPPED");
    }
    for p in programs {
        assert_eq!(value(oracle::oracle().link(), &src, p, standard), 7, "{} before", p.name);
        if gcc {
            assert_eq!(value(proc::tool("g++-14"), &src, p, standard), 7, "{} before", p.name);
        }
    }
    let files: Vec<_> = programs.iter().flat_map(sources).collect();
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &files, standard);
    let policy: String = programs.iter().map(|p| p.policy.as_str()).collect();
    fs::write(root.join("policy"), policy).unwrap();
    let openings: BTreeSet<_> = programs.iter().flat_map(|p| p.openings.iter().cloned()).collect();

    // The maps that the openings come from are others with several passes: once, at C++20.
    let ladders = ["--site-ladders", "--judge-rounds", "20", "--passes", "2"];
    let engine = ["--judged-control", "--judge-rounds", "40", "--closed-world"];
    let modes = [
        ("ordinary", &[][..]),
        ("ladders", &ladders[..3]),
        ("engine", &engine[..]),
        ("passes", &ladders[..]),
    ];
    for (mode, options) in modes.into_iter().take(if standard == "c++20" { 4 } else { 3 }) {
        let at = |name: &str| root.join(format!("{mode}-{name}"));
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "4"]);
        args.extend(os(options));
        for (flag, path) in [
            ("--db", cdb.clone()),
            ("--policy", root.join("policy")),
            ("--owned", src.clone()),
            ("--store", at("store")),
            ("--patch", at("patch")),
            ("--vfs", at("vfs.json")),
            ("--declared", at("declared")),
            ("--summary", at("summary.json")),
            ("--relative-to", src.clone()),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let read_only =
            programs.iter().flat_map(|p| &p.files).filter(|(f, _)| f.starts_with("../"));
        for (file, _) in read_only.clone() {
            args.extend(["--readonly".into(), src.join(file).into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{mode}: {out}\n{err}");

        let summary = json::parse(&fs::read(at("summary.json")).unwrap()).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{mode}");
        assert!(
            summary.get("frozen_observers").unwrap().as_array().unwrap().is_empty(),
            "{mode} {tag}"
        );
        let rounds = summary.get("rounds").unwrap().as_array().unwrap();
        for gate in rounds.iter().filter_map(|round| round.get("publication")) {
            assert_eq!(gate.get("checked"), Some(&Value::Bool(true)), "{mode}");
            assert_eq!(get_u64(gate, "unverified"), Some(0), "{mode}");
            assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty(), "{gate:?}");
        }
        assert_eq!(declared_openings(&at("declared"), &src), openings, "{mode}");

        let after = root.join(format!("{mode}-image"));
        fs::create_dir(&after).unwrap();
        for entry in fs::read_dir(&src).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), after.join(entry.file_name())).unwrap();
        }
        let patched = proc::tool("patch")
            .args(["-p0", "-s", "-i"])
            .arg(at("patch"))
            .current_dir(&after)
            .status()
            .unwrap();
        assert!(patched.success());
        for (file, text) in read_only {
            assert_eq!(&fs::read_to_string(src.join(file)).unwrap(), text, "{mode}: {file}");
        }
        for p in programs {
            // The type or the operator of `legacy` is in `acme` now.
            let image: String =
                p.files.iter().map(|(f, _)| fs::read_to_string(after.join(f)).unwrap()).collect();
            let moved = image.matches("namespace acme").count();
            let was: usize = p.files.iter().map(|(_, t)| t.matches("namespace acme").count()).sum();
            assert!(moved > was, "{} {mode}: {image}", p.name);
            let mut clang = oracle::oracle().link();
            clang.arg("-ivfsoverlay").arg(at("vfs.json"));
            assert_eq!(value(clang, &src, p, standard), 7, "{} {mode}", p.name);
            if gcc {
                let gcc = proc::tool("g++-14");
                assert_eq!(value(gcc, &after, p, standard), 7, "{} {mode} g++", p.name);
            }
        }
    }
}

#[test]
fn a_destination_that_owned_code_opens_already_cxx17() {
    check(STANDARDS[0]);
}

#[test]
fn a_destination_that_owned_code_opens_already_cxx20() {
    check(STANDARDS[1]);
}

#[test]
fn a_destination_that_owned_code_opens_already_cxx23() {
    check(STANDARDS[2]);
}
