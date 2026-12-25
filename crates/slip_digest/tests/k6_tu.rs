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
use slip_kiln::kiln::ast::Ast;
use slip_kiln::kiln::ast::written_refs::SubstKind;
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
    digest_main_with(name, std, libcxx, main, None)
}

/// [`digest_main`], digesting the AST `edit` changed (a copy of the parse's).
fn digest_main_with(
    name: &str,
    std: &str,
    libcxx: bool,
    main: &str,
    edit: Option<&(dyn Fn(&mut Ast) + Sync)>,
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
        let edited = edit.map(|edit| {
            let bytes = slip_kiln::kiln::snap::to_bytes(unit.ast());
            let mut ast: Ast = slip_kiln::kiln::snap::from_bytes(&bytes).expect("decode AST");
            ast.written_refs = unit.ast().written_refs.clone();
            edit(&mut ast);
            ast
        });
        let (ast, sm) = (edited.as_ref().unwrap_or(unit.ast()), unit.sm());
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
                        tokens: &[],
                        owned_lists: false,
                        symbols: false,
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

/// Every body the front end holds is in exactly one unit, over the common
/// standard headers and what a program makes of them (`spec/digest.md` §2.2
/// "Every body is in at least one unit", §13): the fixtures count 0 too, but have
/// few of the library's templates.
#[test]
fn wp611_every_body_of_the_standard_headers_is_in_one_unit() {
    const USES: &str = "\
struct S { std::string s; std::vector<int> v; bool operator<(const S& o) const { return s < o.s; } };
int use() {
    struct L { S s; L() = default; L(const L&) = default; L& operator=(L&&) = default; };
    std::vector<L> all(2);
    all.push_back(L());
    std::map<S, int> m;
    m[S()] = 1;
    std::unordered_map<std::string, std::unique_ptr<L>> u;
    u.emplace(\"a\", std::make_unique<L>());
    std::sort(all.begin(), all.end(), [](const L& a, const L& b) { return a.s < b.s; });
    std::function<int(int)> f = [&m](int i) { return i + int(m.size()); };
    std::variant<int, std::string> w = std::string(\"b\");
    std::optional<L> o = all.front();
    std::ostringstream out;
    out << f(1) << std::visit([](const auto& x) { return sizeof(x); }, w) << o->s.s;
    std::thread([] {}).join();
    std::array a{1, 2, 3};
    return std::accumulate(a.begin(), a.end(), std::get<0>(std::tuple(1, 2L)));
}
";
    let headers: String = [
        "algorithm",
        "any",
        "array",
        "atomic",
        "bitset",
        "chrono",
        "deque",
        "functional",
        "iostream",
        "list",
        "map",
        "memory",
        "numeric",
        "optional",
        "set",
        "sstream",
        "string",
        "thread",
        "tuple",
        "unordered_map",
        "variant",
        "vector",
    ]
    .iter()
    .flat_map(|h| ["#include <", h, ">\n"])
    .collect();
    for std in ["c++17", "c++20", "c++23"] {
        let (_scratch, out) =
            digest_main(&format!("wp611-{std}"), std, false, &format!("{headers}{USES}"));
        let units = out.digests.groups.iter().flat_map(|g| g.units.iter().flatten()).count();
        assert!(units > 5000, "{std}: the standard headers were digested: {units}");
        for name in ["digest.bodies.unheld", "digest.bodies.twice"] {
            let counter = out.counters.iter().find(|c| c.name == name).expect("always present");
            assert_eq!(counter.value, 0, "{std}: {name}");
        }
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

/// `spec/digest-kinds.md` §4.4 "Spellings", rule 3 (d): a substitution
/// key's single type root is read for its left-out facts as the run built
/// it (Kiln §18.14.13, `KeySpelling::root`). libstdc++ 14's `std::visit`
/// forms the alias key `__visit_result_t`, whose canonical root holds
/// `variant_alternative<0, ...>` (a converted value) and an operand-less
/// `decltype`; the built root spells both through `__get_t<0, _Variants>`.
/// Without a built root (none recorded, or the record order-dependent)
/// the unit keeps today's first cause, `spelling/converted-argument`; so it
/// does when the recorded root is the canonical slot type itself, which
/// shows the facts are read from the record's root.
#[test]
fn visit_result_alias_reads_the_built_root() {
    let variant = std::fs::read_to_string("/usr/include/c++/14/variant")
        .expect("libstdc++ 14 headers missing at /usr/include/c++/14");
    assert!(variant.contains("using __visit_result_t"), "the shape this test needs");
    let src = "#include <variant>\n\
        struct Vis { int operator()(int) const { return 0; } };\n\
        int use() { std::variant<int> v; return std::visit(Vis{}, v); }\n";
    // Every unit of the alias (more than one key names it).
    let name = "bindings in alias std::__detail::__variant::__visit_result_t";
    let causes = |tag: &str, edit: Option<&(dyn Fn(&mut Ast) + Sync)>| {
        let (_scratch, out) =
            digest_main_with(&format!("visit-root-{tag}"), "c++17", false, src, edit);
        let keys: Vec<Digest> =
            out.names.iter().filter(|(_, n)| n.starts_with(name)).map(|(k, _)| *k).collect();
        assert!(!keys.is_empty(), "{tag}: a unit named {name:?}");
        let mut causes: Vec<String> = out
            .causes
            .iter()
            .filter(|(k, _)| keys.contains(k))
            .map(|(_, c)| format!("{c}"))
            .collect();
        causes.sort_unstable();
        causes.dedup();
        causes
    };
    let spelling = |c: &Vec<String>| -> Vec<String> {
        c.iter().filter(|c| c.contains("spelling/")).cloned().collect()
    };
    // The alias keys the run built a root for.
    let built = |ast: &Ast| -> Vec<_> {
        let refs = &ast.written_refs;
        refs.subst_keys()
            .filter(|(id, k)| {
                k.kind == SubstKind::Alias
                    && refs.subst_spelling(*id).is_some_and(|r| r.root.is_some())
            })
            .map(|(id, _)| id)
            .collect()
    };

    let read = causes("built", None);
    assert!(spelling(&read).is_empty(), "the built root spells every position: {read:?}");

    let no_root = |ast: &mut Ast| {
        let ids = built(ast);
        assert!(!ids.is_empty(), "the run built alias roots");
        for id in ids {
            let mut r = *ast.written_refs.subst_spelling(id).unwrap();
            r.root = None;
            ast.written_refs.set_subst_spelling(id, r);
        }
    };
    let order_dependent = |ast: &mut Ast| {
        for id in built(ast) {
            ast.written_refs.mark_subst_spelling_order_dependent(id);
        }
    };
    // The facts are read from the record's root, not merely the canonical walk
    // skipped: with each built root replaced by the key's canonical slot type (a
    // root still recorded and not order-dependent), the unit reads that type and
    // shows the canonical root's cause again. A reader that skipped the built
    // root's left-out facts instead of reading them would show none.
    let canonical_as_built = |ast: &mut Ast| {
        let ids = built(ast);
        assert!(!ids.is_empty(), "the run built alias roots");
        for id in ids {
            let slots = ast.written_refs.subst_root(id).to_vec();
            let [slot] = slots.as_slice() else { panic!("one slot") };
            let mut r = *ast.written_refs.subst_spelling(id).unwrap();
            r.root = Some(slot.as_type().expect("a type slot"));
            ast.written_refs.set_subst_spelling(id, r);
        }
    };
    for (tag, edit) in [
        ("no-root", &no_root as &(dyn Fn(&mut Ast) + Sync)),
        ("order", &order_dependent),
        ("canonical-as-built", &canonical_as_built),
    ] {
        let canonical = causes(tag, Some(edit));
        let spelled = spelling(&canonical);
        assert!(
            spelled.iter().any(|c| c.contains("spelling/converted-argument")),
            "{tag}: the canonical root keeps today's cause: {canonical:?}"
        );
    }
}
