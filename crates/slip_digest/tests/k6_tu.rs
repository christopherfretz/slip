//! WP-191 fix round 5 (ruling 1): the whole-TU refusal for Kiln K6 and
//! K-e1 (`walk::refuse_k6_tu`) over the real standard headers. libc++ 19
//! and libstdc++ give `std::pair` and `std::tuple` converting
//! constructors with a value-dependent `explicit(expr)` (libc++ at every
//! standard, libstdc++ from C++20; before it, libstdc++ constrains
//! `explicit` by overloads and the site refuses nothing); that alone
//! refuses nothing, so a TU
//! that uses them by direct-initialization, `auto` or written arguments
//! keeps every unit determinate. One copy-initialization with class
//! template argument deduction (`std::pair z = {1, 2.0};`) refuses the
//! TU whole: every unit carries the K6 cause.
//!
//! The parse is the production one (`parse_observer_with`), in a tree
//! under the work root (`common::work_root()`). The libc++ cases run where
//! libc++'s headers are installed (`/usr/include/c++/v1`, as
//! `scripts/provision.sh --full` gives) and say so on stderr where they
//! are not.

mod common;

use slip_digest::{Detail, Input, Options};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

const K6_TU: slip_digest::Cause =
    slip_digest::Cause::Unaccounted("TypeView/DeducedTemplateSpecialization.k6-tu");

const PLAIN: &str = "\
#include <utility>
#include <tuple>
#include <vector>
#include <optional>
std::pair<int, double> p1(1, 2.0);
std::pair<long, double> p2 = p1;
std::pair p3(1, 2.0);
auto p4 = std::make_pair(1, 2.0);
std::tuple<int, long> t1(1, 2L);
std::tuple t2(1, 2L);
auto t3 = std::tuple(1, 2L);
std::vector<std::pair<int, int>> v{{1, 2}};
std::optional<std::pair<int, int>> o(std::in_place, 1, 2);
int use() { return p3.first + std::get<0>(t2) + v[0].second + o->first; }
";

/// Digests `PLAIN` (with `extra` appended) under `std` and `stdlib`, and
/// returns (the number of units, the number with any cause, the number
/// with the K6 cause). A unit keeps its first cause, so a unit
/// indeterminate before `walk::refuse_k6_tu` names its own.
fn run(name: &str, std: &str, libcxx: bool, extra: &str) -> (usize, usize, usize) {
    let dir = common::work_root().join("k6-tu").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    std::fs::write(dir.join("main.cpp"), format!("{PLAIN}{extra}")).unwrap();
    let mut argv = vec!["clang++".to_owned(), format!("-std={std}")];
    if libcxx {
        argv.push("-stdlib=libc++".to_owned());
    }
    argv.push("main.cpp".to_owned());
    let observer = Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|s| s.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let (shard, out) =
        parse_observer_with(&observer, Phase::Map, 1, ParseOptions::default(), |unit| {
            let (ast, sm) = (unit.ast(), unit.sm());
            let rules = RuleTable::empty();
            let path = |_: slip_kiln::kiln::source::FileId| Vec::new();
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(slip_digest::STACK_SIZE)
                    .spawn_scoped(scope, || {
                        let input = Input { ast, sm, subject_path: &path, inclusions: None };
                        let options = Options {
                            rules: &rules,
                            read_only: slip_digest::ReadOnly::NO_FILE,
                            existing: &[],
                            existing_local: &[],
                            detail: Detail::All,
                            names: true,
                            rule_use: false,
                            reach_net: false,
                            owned_lists: false,
                        };
                        slip_digest::digest(&input, &options)
                    })
                    .unwrap()
                    .join()
                    .unwrap()
            })
        })
        .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{name}: {:?}", shard.outcome);
    let out = out.expect("a parse happened");
    let units = out.digests.groups.iter().flat_map(|g| g.units.iter().flatten()).count();
    let keys = |k6: bool| {
        let mut v: Vec<[u8; 32]> =
            out.causes.iter().filter(|(_, c)| !k6 || *c == K6_TU).map(|(k, _)| k.0).collect();
        v.sort_unstable();
        v.dedup();
        v.len()
    };
    let _ = std::fs::remove_dir_all(&dir);
    (units, keys(false), keys(true))
}

#[test]
fn wp191_fr5_k6_tu_standard_headers() {
    let libcxx = std::path::Path::new("/usr/include/c++/v1/utility").is_file();
    if !libcxx {
        assert!(
            std::env::var_os("SLIP_CI").is_none_or(|v| v != "1"),
            "SLIP_CI=1 and no libc++ headers at /usr/include/c++/v1"
        );
        eprintln!("k6_tu: no libc++ headers at /usr/include/c++/v1; libc++ cases not run");
    }
    for (std, lib) in [("c++17", false), ("c++20", false), ("c++17", true), ("c++20", true)] {
        if lib && !libcxx {
            continue;
        }
        let tag = format!("{std}-{}", if lib { "libcxx" } else { "libstdcxx" });
        let (units, _, k6) = run(&format!("{tag}-plain"), std, lib, "");
        assert!(units > 1000, "{tag}: the standard headers were digested: {units}");
        assert_eq!(k6, 0, "{tag}: no copy-initialization CTAD site, no refusal");
        let (units, any, k6) = run(&format!("{tag}-site"), std, lib, "std::pair z = {1, 2.0};\n");
        if std == "c++17" && !lib {
            // libstdc++ before C++20 constrains `explicit` by overloads,
            // with no explicit-specifier expression: no K6 site.
            assert_eq!(k6, 0, "{tag}: no dependent explicit-specifier, no refusal");
        } else {
            assert_eq!(any, units, "{tag}: a copy-initialization CTAD site refuses every unit");
            assert!(k6 > units / 2, "{tag}: {k6} of {units} units name the K6 cause");
        }
        eprintln!("k6_tu: {tag}: {units} units, {any} indeterminate, {k6} with the K6 cause");
    }
}

// spec/harness.md §11.5: this crate's work directories follow the rule.
#[test]
fn s11_5_work_root() {
    common::work_root::self_test(env!("CARGO_TARGET_TMPDIR"));
}
