//! WP-218 (Kiln WP-3794, K6 and K-e1 fixed): the whole-TU refusal for
//! Kiln K6 and K-e1 (`walk::refuse_k6_tu`, WP-191 fix round 5 ruling 1)
//! is gone with the pin `76435783a`. libc++ 19 and libstdc++ give
//! `std::pair` and `std::tuple` converting constructors with a
//! value-dependent `explicit(expr)` (libc++ at every standard, libstdc++
//! from C++20). One copy-initialization with class template argument
//! deduction (`std::pair z = {1, 2.0};`) refused the TU whole until then;
//! now Kiln deduces clang's type (the `static_assert` in `SITE`, which
//! clang 19 accepts at both standards with both libraries) and no unit
//! names a K6 cause.
//!
//! The parse is the production one (`parse_observer_with`), in a tree
//! under the work root (`common::work_root()`). The libc++ cases run where
//! libc++'s headers are installed (`/usr/include/c++/v1`, as
//! `scripts/provision.sh --full` gives) and say so on stderr where they
//! are not.
//!
//! The same parse holds WP-354's libstdc++ case: a substitution key that
//! names a structured binding of `std::map::emplace`.

mod common;

use slip_digest::{Detail, Input, Options};
use slip_kiln::{ParseOptions, parse_observer_with};
use slip_model::keys::RuleTable;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Status};

/// The copy-initialization CTAD site, with clang 19's answer.
const SITE: &str = "std::pair z = {1, 2.0};\n\
static_assert(std::is_same<decltype(z), std::pair<int, double>>::value);\n";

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
/// with a cause that names K6).
fn run(
    name: &str,
    std: &str,
    libcxx: bool,
    extra: &str,
) -> (case_scratch::Scratch, (usize, usize, usize)) {
    let (dir, out) = digest_main(&format!("k6-tu-{name}"), std, libcxx, &format!("{PLAIN}{extra}"));
    let units = out.digests.groups.iter().flat_map(|g| g.units.iter().flatten()).count();
    let keys = |k6: bool| {
        let mut v: Vec<[u8; 32]> = out
            .causes
            .iter()
            .filter(|(_, c)| !k6 || format!("{c:?}").contains("k6"))
            .map(|(k, _)| k.0)
            .collect();
        v.sort_unstable();
        v.dedup();
        v.len()
    };
    (dir, (units, keys(false), keys(true)))
}

/// Digests `main` as `main.cpp` under `std` and `stdlib`, with names, by
/// the production parse; the scratch directory and the output.
fn digest_main(
    name: &str,
    std: &str,
    libcxx: bool,
    main: &str,
) -> (case_scratch::Scratch, slip_digest::Output) {
    let dir =
        case_scratch::Scratch::from_root(common::work_root, name).unwrap().canonicalized().unwrap();
    std::fs::write(dir.join("main.cpp"), main).unwrap();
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
    // The written-reference table, as `slip parse` reads it: it holds the
    // substitution keys (digest §2.5).
    let mut options = ParseOptions::default();
    options.written_refs = true;
    let (shard, out) = parse_observer_with(&observer, Phase::Map, 1, options, |unit| {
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
                        existing_openings: &[],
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
    (dir, out.expect("a parse happened"))
}

#[test]
fn wp218_k6_tu_standard_headers_not_refused() {
    assert!(
        std::path::Path::new("/usr/include/c++/v1/utility").is_file(),
        "k6_tu: libc++ headers missing at /usr/include/c++/v1/utility; install libc++-19-dev libc++abi-19-dev"
    );
    for (std, lib) in [("c++17", false), ("c++20", false), ("c++17", true), ("c++20", true)] {
        let tag = format!("{std}-{}", if lib { "libcxx" } else { "libstdcxx" });
        let (_plain_scratch, (units, plain_any, k6)) = run(&format!("{tag}-plain"), std, lib, "");
        assert!(units > 1000, "{tag}: the standard headers were digested: {units}");
        assert_eq!(k6, 0, "{tag}: no K6 cause");
        let (_site_scratch, (units, any, k6)) = run(&format!("{tag}-site"), std, lib, SITE);
        assert_eq!(k6, 0, "{tag}: a copy-initialization CTAD site names no K6 cause");
        assert!(any < units, "{tag}: the site does not refuse the TU whole: {any} of {units}");
        eprintln!(
            "k6_tu: {tag}: {units} units, {any} indeterminate ({plain_any} without the site)"
        );
    }
}

// spec/harness.md §11.5: this crate's work directories follow the rule.
#[test]
fn s11_5_work_root() {
    common::work_root::assert_work_root();
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

// `spec/landed/digest/WP-354.md` "The form." (WP-354): libstdc++ 14's
// `std::map::emplace` declares `auto&& [__a, __v] = ...` and asks
// `__usable_key<decltype(__a)>`, whose default argument is a substitution
// unit keyed by `decltype(__a)`. The key names the structured binding by
// `Ref::outer`, the owner's key and Kiln's local index of its
// decomposition, and is no longer `key/local-ref`.
#[test]
fn wp354_emplace_binding_in_a_substitution_key() {
    let stl_map = std::path::Path::new("/usr/include/c++/14/bits/stl_map.h");
    let header = std::fs::read_to_string(stl_map)
        .expect("libstdc++ 14 headers missing at /usr/include/c++/14");
    assert!(header.contains("__usable_key<decltype(__a)>"), "the shape this test needs");
    let src = "#include <map>\nstd::map<int, int> m;\nvoid f() { m.emplace(1, 2); }\n";
    let (_scratch, out) = digest_main("wp354-emplace", "c++20", false, src);
    let name = "bindings in default argument 2 of std::map::__usable_key for <decltype(__a)>";
    let keys: Vec<Digest> = out.names.iter().filter(|(_, n)| n == name).map(|(k, _)| *k).collect();
    assert_eq!(keys.len(), 1, "one unit named {name:?}");
    let causes: Vec<String> =
        out.causes.iter().filter(|(k, _)| keys.contains(k)).map(|(_, c)| format!("{c}")).collect();
    let wp354 = |c: &str| c.ends_with("key/local-ref") || c.ends_with("key/local-shared");
    assert!(causes.iter().all(|c| !wp354(c)), "{causes:?}");
    let local_ref: Vec<(String, &str)> = out
        .causes
        .iter()
        .filter(|(_, c)| wp354(&format!("{c}")))
        .filter_map(|(k, c)| {
            out.names.iter().find(|(n, _)| n == k).map(|(_, n)| (format!("{c}"), n.as_str()))
        })
        .collect();
    assert!(local_ref.is_empty(), "no key of the TU is key/local-ref: {local_ref:?}");
}
