mod common;
use std::hash::{Hash, Hasher};
use common::Side;
use slip_digest::{Detail, Input, Options, ReadOnly};
use slip_model::keys::RuleTable;
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

fn opts(rules: &RuleTable) -> Options<'_> {
    Options { rules, read_only: ReadOnly::NO_FILE, existing: &[], existing_local: &[],
        detail: Detail::All, names: true, rule_use: false,
        reach_net: false, //ZZNET
    }
}
fn h(o: &slip_digest::Output) -> u64 {
    let mut s = std::collections::hash_map::DefaultHasher::new();
    format!("{o:?}").hash(&mut s);
    s.finish()
}
// Per-unit listing: name digest flags cause, for diffing.
fn units(o: &slip_digest::Output) -> Vec<String> {
    let mut v = Vec::new();
    for g in &o.digests.groups { for u in g.units.iter().flatten() {
        let n = o.names.iter().find(|(k, _)| *k == u.key).map(|(_, n)| n.clone()).unwrap_or_default();
        let c = o.causes.iter().find(|(k, _)| *k == u.key).map(|(_, c)| format!("{c:?}")).unwrap_or_default();
        v.push(format!("{n} | {:?} {} {c}", u.digest, u.flags));
    }}
    v.sort();
    v
}

#[test]
fn zz_dump() {
    let out = std::env::var("ZZ_DUMP").expect("ZZ_DUMP");
    let mut dirs = Vec::new();
    for root in ["equal", "differ", "demand", "indeterminate", "resolved", "rules"] { dirs.extend(common::dirs(root)); }
    let threads = common::pool_size().unwrap();
    if std::env::var_os("ZZ_STDONLY").is_some() { dirs.clear(); }
    let res = common::pool_map(&dirs, threads, |d| {
        let mut lines = Vec::new();
        if common::is_pending(d) { return lines; }
        for side in [Side::A, Side::B] {
            for tables in [false, true] {
                let f = |input: &Input<'_>| { let rules = RuleTable::empty(); let o = slip_digest::digest(input, &opts(&rules)); (h(&o), units(&o)) };
                let r = if tables { common::with_side_tables(d, side, f) } else { common::with_side(d, side, f) };
                match r {
                    Ok((hh, us)) => { lines.push(format!("{} {side:?} t={tables} {hh:016x}", common::rel(d)));
                        for u in us { lines.push(format!("  {} {side:?} t={tables} {u}", common::rel(d))); } }
                    Err(e) => lines.push(format!("{} {side:?} t={tables} ERR {}", common::rel(d), e.lines().next().unwrap_or(""))),
                }
            }
        }
        lines
    });
    let mut all = Vec::new();
    for r in res { match r { Ok(l) => all.extend(l), Err(e) => all.push(format!("PANIC {e}")) } }
    for sub in ["probes"] {
        let dir = std::path::PathBuf::from(std::env::var("ZZ_PROBES").expect("ZZ_PROBES"));
        let mut fs: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "cpp")).collect();
        fs.sort();
        for f in fs {
            let src = std::fs::read_to_string(&f).unwrap();
            for b in [false, true] { for tables in [false, true] {
                let mut text = String::new();
                if b { text.push_str("#define B 1\n"); } else { text.push('\n'); }
                text.push_str(&src);
                let files = [("main.cpp", text.as_str())];
                let snippet = slip_kiln::snippet::Snippet { files: &files, main: "main.cpp", include: &[""], std: "c++20" };
                let extra = slip_kiln::snippet::Extra { args: &[], target: None };
                let body = |p: &slip_kiln::snippet::Parsed<'_>| {
                    let paths: Vec<Vec<u8>> = p.sm.file_ids().map(|f| p.path(f).map(|s: &str| s.as_bytes().to_vec()).unwrap_or_default()).collect();
                    let (ast, sm) = (p.ast, p.sm);
                    common::on_walk_stack(|| {
                        let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
                        let input = Input { ast, sm, subject_path: &path };
                        let rules = RuleTable::empty();
                        let o = slip_digest::digest(&input, &opts(&rules));
                        (h(&o), units(&o))
                    })
                };
                let r = if tables { slip_kiln::snippet::parse_with_tables(&snippet, &extra, body) } else { slip_kiln::snippet::parse_with(&snippet, &extra, body) };
                let tag = format!("{sub}/{} b={b} t={tables}", f.file_name().unwrap().to_string_lossy());
                match r { Ok((hh, us)) => { all.push(format!("{tag} {hh:016x}")); for u in us { all.push(format!("  {tag} {u}")); } }
                    Err(e) => all.push(format!("{tag} ERR {e:?}")) }
            }}
        }
    }
    for (tag, src) in [("small", SMALL), ("broad", BROAD)] {
        let (hh, us) = stdlib(tag, src);
        all.push(format!("stdlib-{tag} {hh:016x}"));
        for u in us { all.push(format!("  stdlib-{tag} {u}")); }
    }
    std::fs::write(&out, all.join("\n") + "\n").unwrap();
}

const SMALL: &str = "#include \"h.h\"\n#include <vector>\n#include <string>\nnamespace n { struct S { int a; }; void f(S); }\ntemplate <class T> void g(T x) { f(x); }\nint main() { B<int> b; b.m(); B<long> c(1); n::S s{1}; g(s); std::vector<std::string> v; v.push_back(\"x\"); Der d(1); return M(b.t); }\n";
const HEADER: &str = "#pragma once\n#define M(x) x + 1\ntemplate <class T> struct B { T t; int dm = 3; B() {} B(int) {} void m(int y = 2) {} };\nstruct Base { Base(int); };\nstruct Der : Base { using Base::Base; int k = M(2); };\n";
const BROAD: &str = "#include <vector>\n#include <string>\n#include <algorithm>\n#include <memory>\n#include <map>\n#include <functional>\nint main() {\n std::vector<std::string> v;\n v.push_back(\"hello\");\n std::sort(v.begin(), v.end());\n auto p = std::make_unique<int>(42);\n std::map<std::string, int> m;\n m[\"a\"] = *p;\n std::function<int(int)> fn = [](int x) { return x + 1; };\n return fn(m[\"a\"]);\n}\n";

fn stdlib(tag: &str, src: &str) -> (u64, Vec<String>) {
    let dir = common::work_root().join(format!("zz-dump-{tag}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    std::fs::write(dir.join("h.h"), HEADER).unwrap();
    std::fs::write(dir.join("main.cpp"), src).unwrap();
    let argv = ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| s.as_bytes().to_vec()).collect();
    let observer = Observer { id: Digest([9; 32]), command: Command { directory: dir.to_str().unwrap().as_bytes().to_vec(), argv, env: Vec::new() },
        language: Language::Cxx, main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) }, cost_hint: 1, origins: vec![Origin { configuration: 0, entry: 0 }] };
    let mut popts = ParseOptions::default();
    popts.written = true;
    let (_shard, res) = parse_observer_with(&observer, Phase::Map, 1, popts, |unit| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let paths: Vec<Vec<u8>> = sm.file_ids().map(|f| sm.file_name(f).as_bytes().to_vec()).collect();
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| paths.get(f.index()).cloned().unwrap_or_default();
            let rules = RuleTable::empty();
            let input = Input { ast, sm, subject_path: &path };
            let o = slip_digest::digest(&input, &opts(&rules));
            if let Ok(dd) = std::env::var("ZZ_STDDBG") { std::fs::write(format!("{dd}-{tag}.txt"), format!("{o:#?}")).unwrap(); }
            (h(&o), units(&o))
        })
    }).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    res.expect("parse ran")
}
