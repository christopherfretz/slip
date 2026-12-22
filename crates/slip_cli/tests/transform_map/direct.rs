//! Compile the transform once for each family with the same CLI verdict.
//! Each case still has a private header, reader, in-force declaration and
//! verify shard. Only immutable results are shared between named tests.
use super::{
    Out, SetState, Tree, assert_observer_sites, change_h, counter, example, site_header,
    site_observer, site_run, verify_shards,
};
use slip_model::Shard;
use slip_model::verdict::{FindingKind, VerdictKind};
use std::collections::BTreeMap;
use std::sync::OnceLock;

struct Batch {
    check: Out,
    readers: BTreeMap<&'static str, Shard>,
}

/// Case name, declarations, definition and its reader.
type Case = (&'static str, &'static str, &'static str, &'static str);

impl Batch {
    fn run(name: &str, cases: &[Case], transform: fn(&Tree) -> std::path::PathBuf) -> Self {
        let t = Tree::new(name);
        let mut units = Vec::new();
        for (case, declarations, lib, reader) in cases {
            t.write(&format!("src/{case}/lib.h"), &site_header(&format!("{declarations}{lib}\n")));
            let unit = format!("src/{case}/a.cpp");
            t.write(&unit, &format!("#include \"lib.h\"\n{reader}"));
            units.push(unit);
        }
        t.db(&units.iter().map(|u| (u.as_str(), "-std=c++17")).collect::<Vec<_>>());
        let s = site_run(&t, &transform(&t));
        assert_eq!(s.set.state, SetState::Accepted, "{s:?}");
        let shards = verify_shards(&t);
        assert_eq!(shards.len(), cases.len(), "{}", s.check.stdout);
        let mut readers = BTreeMap::new();
        for (case, declarations, _, _) in cases {
            let file = format!("src/{case}/lib.h");
            let path = t.path(&file);
            assert!(
                s.set.changed.iter().any(|c| c.in_force
                    && s.set.files[c.place.file as usize].path
                        == path.as_os_str().as_encoded_bytes()),
                "{file}"
            );
            if *declarations == OVERLOADS {
                let at = t.read(&file).find("h(1)").unwrap() as u64;
                assert!(s.set.edits.iter().any(|e| {
                    s.set.files[e.file as usize].path == path.as_os_str().as_encoded_bytes()
                        && (e.lo, e.hi) == (at, at + 4)
                        && matches!(&e.pieces[..], [slip_model::edits::Piece::Literal(bytes)] if bytes == b"h(1L)")
                }), "missing undeclared edit in {file}");
            }
            let shard = site_observer(&shards, &t, &file);
            assert!(readers.insert(*case, shard.clone()).is_none(), "{file}");
        }
        Self { check: s.check, readers }
    }

    fn refused(&self, case: &str) -> &Shard {
        assert!(self.check.has_line("state not_verified"), "{}", self.check.stdout);
        assert_eq!(self.check.code(), Some(1));
        assert!(self.check.has_line("finding "), "{}", self.check.stdout);
        let shard = &self.readers[case];
        assert!(shard.by_outcome.is_none(), "{case}");
        let v = shard.verdict.as_ref().unwrap();
        assert_eq!(v.kind, VerdictKind::Mismatch, "{case}");
        assert!(!v.findings.is_empty(), "{case}");
        let rejected = format!(
            "tier not_accepted: strict 0, by_outcome 0, not_accepted {}",
            self.readers.len()
        );
        assert!(self.check.has_line(&rejected), "{case} {}", self.check.stdout);
        shard
    }

    fn changed(&self, case: &str, name: &str) -> &Shard {
        let shard = self.refused(case);
        assert!(
            self.check.has_line(&format!("finding changed {name}")),
            "{case} {}",
            self.check.stdout
        );
        let v = shard.verdict.as_ref().unwrap();
        assert!(
            v.findings.iter().any(|f| f.kind == FindingKind::Changed && f.name.starts_with(name)),
            "{case} {v:?}"
        );
        shard
    }
}

const OVERLOADS: &str = "int h(int); int h(long);\n";
const LONG_RESULT: &str = "int foo(int, int); long bar(int, int);\n";
const CONVERSIONS: &str = "int foo(int, int); long bar(int, int); int h(int); int h(long);\n";
const UNUSED: &str = "int ua() { return 0; }\n";
const MEMBER: &str = "int ua() { return lib::C().x; }\n";
const WRONG_FOLD: &str =
    "template <class... T> int query(T... ts) { return foo(1, 2) + (int(ts) + ... + h(1)); }";

fn neighbours() -> &'static Batch {
    static RUN: OnceLock<Batch> = OnceLock::new();
    RUN.get_or_init(|| {
        let cases = [
            ("body", OVERLOADS, "int k() { int x = foo(1, 2); return x + h(1); }", USER),
            ("between", OVERLOADS, "int k() { return foo(1, 2) + h(1) + foo(3, 4); }", USER),
            (
                "member",
                OVERLOADS,
                "struct C { int k() { return foo(1, 2); } int n() { return h(1); } };",
                "int ua() { return lib::C().k() + lib::C().n(); }\n",
            ),
            ("default", OVERLOADS, "int k(int x = foo(1, 2)) { return h(1) + x; }", USER),
            ("init", OVERLOADS, "struct C { int x = foo(1, 2); int y = h(1); };", MEMBER),
            ("lambda", OVERLOADS, "int k() { return [] { return foo(1, 2) + h(1); }(); }", USER),
            ("init-same", OVERLOADS, "struct C { int x = foo(1, 2) + h(1); };", MEMBER),
            (
                "query",
                OVERLOADS,
                "template <class... T> int query(T... ts) { return foo(1, 2) + h(1) + int(sizeof...(ts)); }",
                UNUSED,
            ),
            ("instantiated", OVERLOADS, WRONG_FOLD, "int ua() { return lib::query(1, 2); }\n"),
            ("pattern", OVERLOADS, WRONG_FOLD, UNUSED),
            (
                "inside",
                OVERLOADS,
                "template <class... T> int query(T... ts) {\n  return [](int a, int b) { return foo(a, b) + h(1); }(1, 2) + int(sizeof...(ts));\n}",
                UNUSED,
            ),
            (
                "outside",
                OVERLOADS,
                "template <class... T> int query(T... ts) {\n  return [](int a, int b) { return foo(a, b); }(1, 2) + int(sizeof...(ts)) + h(1);\n}",
                UNUSED,
            ),
        ];
        Batch::run("wp470-neighbours", &cases, change_h)
    })
}

#[test]
fn wp470_undeclared_neighbours() {
    for case in ["body", "between", "member", "default", "init", "lambda"] {
        neighbours().refused(case);
    }
}

#[test]
fn wp470_undeclared_change_in_the_same_member_initialiser() {
    let shard = neighbours().changed("init-same", "lib::C::x");
    assert_eq!(counter(shard, "verify.sites.accepted"), 0);
}

#[test]
fn wp470_undeclared_neighbours_in_pack_patterns() {
    for case in ["query", "instantiated", "pattern", "inside", "outside"] {
        neighbours().refused(case);
    }
}

const CONSTEXPR_FUNCS: &str = "constexpr int foo(int a, int b) { return a + 2*b; }\nconstexpr int bar(int a, int b) { return a + 2*b; }\n";
const READER: &str = "auto ua() { return lib::k(); }\n";
const USER: &str = "int ua() { return lib::k(); }\n";

fn refusals() -> &'static Batch {
    static RUN: OnceLock<Batch> = OnceLock::new();
    RUN.get_or_init(|| {
        let cases = [
            ("conversion", CONVERSIONS, "int k() { return foo(1, 2); }", USER),
            ("enclosing", CONVERSIONS, "int k() { return h(foo(1, 2)); }", USER),
            (
                "sizeof",
                LONG_RESULT,
                "inline unsigned long k() { return sizeof(foo(1, 2)); }",
                READER,
            ),
            ("void-cast", LONG_RESULT, "inline int k() { (void)foo(1, 2); return 0; }", READER),
            (
                "pack",
                "",
                "inline int k() { return [](auto... xs) { return (xs + ... + 0); }(1, 2) + foo(1, 2); }",
                USER,
            ),
            (
                "bound",
                CONSTEXPR_FUNCS,
                "unsigned long k() { int a[foo(1, 2)] = {}; return sizeof(a); }",
                READER,
            ),
            (
                "local",
                CONSTEXPR_FUNCS,
                "unsigned long k() { constexpr int v = foo(1, 2); int a[v] = {}; return sizeof(a); }",
                READER,
            ),
            (
                "argument",
                CONSTEXPR_FUNCS,
                "template<int N> int get() { return N; } int k() { return get<foo(1, 2)>(); }",
                READER,
            ),
            (
                "branch",
                CONSTEXPR_FUNCS,
                "int k() { if constexpr (foo(1, 2) > 4) return 1; else return 0; }",
                READER,
            ),
            (
                "template-reader",
                CONSTEXPR_FUNCS,
                "constexpr int k() { return foo(1, 2); }",
                "template<int N> struct A { static int v() { return N; } };\nint ua() { return A<lib::k()>::v(); }\n",
            ),
            (
                "reader",
                CONSTEXPR_FUNCS,
                "constexpr int k() { return foo(1, 2); }",
                "int arr[lib::k()];\n",
            ),
        ];
        Batch::run("wp470-refused", &cases, |_| example("swap_arguments.cpp"))
    })
}

fn hole_type(case: &str) {
    let shard = refusals().changed(case, "lib::k()");
    assert_eq!(counter(shard, "verify.sites.accepted"), 0, "{case}");
    assert_eq!(counter(shard, "verify.sites.refused.holed_differs"), 1, "{case}");
}

#[test]
fn wp470_conversion_and_enclosing_callee_are_outside_the_site() {
    hole_type("conversion");
    hole_type("enclosing");
}

#[test]
fn wp470_hole_type_under_sizeof() {
    hole_type("sizeof");
}

#[test]
fn wp470_hole_type_under_void_cast() {
    hole_type("void-cast");
}

#[test]
fn wp470_constexpr_readers_outside_the_site() {
    for name in ["bound", "local", "argument", "branch"] {
        refusals().changed(name, "lib::k()");
    }
}

#[test]
fn wp470_constexpr_template_argument_in_the_reader() {
    refusals().changed("template-reader", "lib::k()");
    refusals().changed("template-reader", "ua()");
}

#[test]
fn wp470_direct_function_with_a_pack_lambda_refuses_the_site() {
    let shard = refusals().changed("pack", "lib::k()");
    assert_eq!(counter(shard, "verify.sites.accepted"), 0);
    assert_eq!(counter(shard, "verify.sites.refused.pack"), 1);
}

fn controls() -> &'static Batch {
    static RUN: OnceLock<Batch> = OnceLock::new();
    RUN.get_or_init(|| {
        let cases = [
            ("two", CONSTEXPR_FUNCS, "int k() { return foo(1, 2) + foo(3, 4); }", USER),
            (
                "class",
                CONSTEXPR_FUNCS,
                "struct C { int k() { return foo(1, 2); } };",
                "int ua() { return lib::C().k(); }\n",
            ),
            ("constexpr", CONSTEXPR_FUNCS, "constexpr int k() { return foo(1, 2); }", USER),
            ("lambda", CONSTEXPR_FUNCS, "int k() { return [] { return foo(1, 2); }(); }", USER),
            (
                "query",
                "",
                "template <class... T> int query(T... ts) {\n  return [](int a, int b) { return foo(a, b); }(1, 2) + int(sizeof...(ts));\n}",
                UNUSED,
            ),
            (
                "fold",
                "",
                "template <class... T> int q(T... ts) {\n  return [](int a, int b) { return foo(a, b); }(1, 2) + (int(ts) + ... + 0);\n}",
                UNUSED,
            ),
        ];
        let b = Batch::run("wp470-controls", &cases, |_| example("swap_arguments.cpp"));
        assert!(b.check.has_line("state verified_by_outcome"), "{}", b.check.stdout);
        assert_eq!(b.check.code(), Some(0));
        assert!(b.check.has_line("tier by_outcome: strict 0, by_outcome 6, not_accepted 0"), "{}", b.check.stdout);
        b
    })
}

#[test]
fn wp470_controls_and_constexpr_reader() {
    for (name, sites) in [("two", 2), ("class", 1), ("constexpr", 1), ("lambda", 1)] {
        let section = controls().readers[name].by_outcome.as_ref().unwrap();
        let path = format!("/src/{name}/lib.h:");
        assert_eq!(
            section
                .waived
                .iter()
                .filter(|w| w.cause == "declared_site" && w.kind.contains(&path))
                .count(),
            sites,
            "{name} {section:?}"
        );
    }
    let b = refusals();
    let shard = b.refused("reader");
    assert!(b.check.stdout.contains("arr"), "{}", b.check.stdout);
    assert!(shard.verdict.as_ref().unwrap().findings.iter().any(|f| f.name.contains("arr")));
}

#[test]
fn wp470_uninstantiated_pack_query_and_fold_list_the_direct_site() {
    for (case, template) in [("query", "lib::query"), ("fold", "lib::q")] {
        let site = format!("src/{case}/lib.h:6:36");
        assert_observer_sites(&controls().readers[case], 1, &[(&site, 1)], template);
    }
}
