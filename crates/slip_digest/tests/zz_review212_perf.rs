//! Review of WP-212: the cost of name printing (reviewer probe, not product).
//! Reads `$SLIP_CORPUS_DIR/llvm`; skips without it.

mod common;

use std::time::{Duration, Instant};

use slip_digest::{Detail, Input, Options, ReadOnly, display_name};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

fn opts(rules: &RuleTable, names: bool) -> Options<'_> {
    Options {
        rules,
        read_only: ReadOnly::NO_FILE,
        existing: &[],
        existing_local: &[],
        detail: Detail::All,
        names,
        rule_use: false,
        reach_net: false,
        owned_lists: false,
    }
}

fn measure(tag: &str, dir: &str, argv: &[String]) {
    let observer = Observer {
        id: Digest([9; 32]),
        command: Command {
            directory: dir.as_bytes().to_vec(),
            argv: argv.iter().map(|s| s.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let (_shard, res) = parse_observer_with(&observer, Phase::Map, 1, ParseOptions::default(), |unit| {
        let (ast, sm) = (unit.ast(), unit.sm());
        let paths: Vec<Vec<u8>> =
            sm.file_ids().map(|f| sm.file_name(f).as_bytes().to_vec()).collect();
        common::on_walk_stack(|| {
            let path = |f: slip_kiln::kiln::source::FileId| {
                paths.get(f.index()).cloned().unwrap_or_default()
            };
            let rules = RuleTable::empty();
            let input = Input { ast, sm, subject_path: &path, inclusions: None };
            let mut off = Duration::MAX;
            let mut on = Duration::MAX;
            let mut bytes = 0usize;
            let mut count = 0usize;
            let mut maxlen = 0usize;
            for _ in 0..3 {
                let t = Instant::now();
                let o = slip_digest::digest(&input, &opts(&rules, false));
                off = off.min(t.elapsed());
                drop(o);
                let t = Instant::now();
                let o = slip_digest::digest(&input, &opts(&rules, true));
                on = on.min(t.elapsed());
                bytes = o.names.iter().map(|(_, n)| n.len()).sum();
                count = o.names.len();
                maxlen = o.names.iter().map(|(_, n)| n.len()).max().unwrap_or(0);
            }
            let mut disp = Duration::MAX;
            let mut dbytes = 0usize;
            let mut dmax = 0usize;
            let n = ast.decls.ids().count();
            for _ in 0..3 {
                let t = Instant::now();
                dbytes = 0;
                dmax = 0;
                for d in ast.decls.ids() {
                    let s = display_name(ast, d);
                    dbytes += s.len();
                    dmax = dmax.max(s.len());
                }
                disp = disp.min(t.elapsed());
            }
            if let Some(out) = std::env::var_os("ZZ_DUMP") {
                let mut all: Vec<String> = ast.decls.ids().map(|d| display_name(ast, d)).collect();
                all.sort();
                all.dedup();
                let file = std::path::PathBuf::from(out).join(tag.replace('/', "_"));
                std::fs::write(file, all.join("\n")).unwrap();
            }
            format!(
                "{tag}: digest names=off {off:?} names=on {on:?} (names {count}, {bytes} B, max {maxlen}); \
                 display_name x{n} decls {disp:?} ({dbytes} B, max {dmax})"
            )
        })
    })
    .expect("parse");
    eprintln!("PERF {}", res.expect("result"));
}

#[test]
fn perf_names_corpus() {
    let Some(root) = std::env::var_os("SLIP_CORPUS_DIR") else {
        eprintln!("SKIP: SLIP_CORPUS_DIR");
        return;
    };
    let llvm = std::path::PathBuf::from(root).join("llvm");
    let db = std::fs::read_to_string(llvm.join("build/compile_commands.json")).expect("cdb");
    let want = ["lib/Support/StringRef.cpp", "lib/IR/Instructions.cpp", "lib/Support/APInt.cpp"];
    // A crude scan of the database: each entry's directory and command.
    for w in want {
        let at = db.find(&format!("src/llvm/{w}\"")).expect("entry");
        let start = db[..at].rfind('{').unwrap();
        let entry = &db[start..at + w.len() + 20];
        let field = |k: &str| -> String {
            let i = entry.find(&format!("\"{k}\": \"")).unwrap() + k.len() + 5;
            let j = entry[i..].find('"').unwrap();
            entry[i..i + j].to_string()
        };
        let dir = field("directory");
        let cmd = field("command");
        let argv: Vec<String> = cmd.split_whitespace().map(str::to_owned).collect();
        measure(w, &dir, &argv);
    }
}

#[test]
fn perf_names_nttp_heavy() {
    let dir = common::work_root().join("zz-review212-perf");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut src = String::from(
        "#include <vector>\n#include <map>\n#include <string>\n#include <functional>\n#include <tuple>\n\
         template <class U> void f(U) {}\nvoid f(int) {}\n\
         template <void (*p)(int)> struct H { static void k(int) {} template <class T> static void t(T) {} };\n\
         struct C { template <class U> void m(U) {} void m(int) {} };\n\
         template <auto... Ps> struct P {};\n",
    );
    for i in 0..300 {
        let mut arg = String::from("&f<int>");
        for _ in 0..(i % 12) {
            arg = format!("&H<{arg}>::k");
        }
        src.push_str(&format!(
            "void use{i}(H<{arg}>, P<{arg}, &C::m<int>, static_cast<void(C::*)(int)>(&C::m), {i}>, std::map<int, std::vector<std::string>>) {{}}\n"
        ));
    }
    std::fs::write(dir.join("main.cpp"), &src).unwrap();
    let argv: Vec<String> =
        ["clang++", "-std=c++20", "main.cpp"].iter().map(|s| (*s).to_owned()).collect();
    measure("nttp-heavy", dir.to_str().unwrap(), &argv);
}
