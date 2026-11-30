//! Independent review probes for WP-195 (M4-R1a requalification engine).
//! Not product tests: each probe runs one inline case through the in-process
//! migrate driver and dumps pre-image, post-image and rendered refusals under
//! `$ZZ195_DUMP/<probe>/` so the reviewer can compile both images with
//! `clang++-19 -std=c++20` and compare bindings.

mod common;

use std::fmt::Write as _;
use std::path::PathBuf;

use common::migrate_driver::run_inline_case;
use slip_model::migrate::MigrateRule;

struct Probe {
    name: &'static str,
    from: &'static str,
    to: &'static str,
    policy: &'static str,
    files: &'static [(&'static str, &'static str)],
    observers: Option<&'static [(&'static str, &'static [&'static str])]>,
}

fn dump_root() -> PathBuf {
    std::env::var_os("ZZ195_DUMP").map_or_else(
        || PathBuf::from("/Volumes/AgentWork/slip-helper/.build/review-195/probes"),
        PathBuf::from,
    )
}

fn run_probe(p: &Probe) -> String {
    let rule = MigrateRule::parse(p.from, p.to).unwrap();
    let res = run_inline_case(p.name, rule, p.policy, p.files, &[], "verified", &[], p.observers);
    let dir = dump_root().join(p.name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pre")).unwrap();
    std::fs::create_dir_all(dir.join("post")).unwrap();
    for (k, v) in p.files {
        let f = dir.join("pre").join(k);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(f, v).unwrap();
    }
    let mut summary = String::new();
    match res {
        Err(e) => {
            let _ = writeln!(summary, "{}: driver error: {e}", p.name);
        }
        Ok(r) => {
            for (k, v) in &r.actual_post {
                let f = dir.join("post").join(k);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, v).unwrap();
            }
            let state = r.edit_set.as_ref().map(|s| format!("{:?}", s.state));
            let _ = writeln!(summary, "{}: state={state:?} fold_error={:?}", p.name, r.fold_error);
            for rf in &r.rendered_refusals {
                let _ = writeln!(summary, "  {rf}");
            }
            if let Some(es) = &r.edit_set {
                let _ = writeln!(summary, "  edits={} kept={}", es.edits.len(), es.kept.len());
            }
        }
    }
    std::fs::write(dir.join("result.txt"), &summary).unwrap();
    summary
}

const PROBES: &[Probe] = &[
    // P01: nested rule root; R2(b) keeps a name found in `outer` because
    // `E is not under the rule root`, but `outer` leaves ctx's chain.
    Probe {
        name: "p01-nested-from",
        from: "outer::legacy",
        to: "acme",
        policy: "",
        files: &[(
            "a.cpp",
            "constexpr int helper() { return 9; }\n\
             namespace outer {\n\
             constexpr int helper() { return 5; }\n\
             namespace legacy {\n\
             constexpr int f() { return helper(); }\n\
             }\n\
             }\n\
             static_assert(outer::legacy::f() == 5);\n",
        )],
        observers: None,
    },
    // P02: two views: `legacy` from one dependency, `acme` from another.
    Probe {
        name: "p02-two-view-deps",
        from: "legacy",
        to: "acme",
        policy: "",
        files: &[
            (
                "dep/l.h",
                "#pragma once\n\
                 namespace legacy {\n\
                 struct Dep { static constexpr int id = 1; };\n\
                 constexpr int dep_f(int) { return 10; }\n\
                 namespace x { constexpr int dv = 100; }\n\
                 }\n",
            ),
            (
                "dep/a.h",
                "#pragma once\n\
                 namespace acme {\n\
                 struct Other { static constexpr int id = 2; };\n\
                 constexpr int dep_f(long) { return 20; }\n\
                 namespace x { constexpr int av = 200; }\n\
                 }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/l.h\"\n\
                 #include \"dep/a.h\"\n\
                 namespace legacy {\n\
                 namespace x { constexpr int mv = 7; }\n\
                 constexpr int use1() { return Dep::id + dep_f(0) + x::dv + x::mv + legacy::x::dv + ::legacy::Dep::id; }\n\
                 }\n\
                 static_assert(legacy::use1() == 1 + 10 + 100 + 7 + 100 + 1);\n\
                 static_assert(legacy::x::mv == 7);\n",
            ),
        ],
        observers: None,
    },
    // P03: namespace aliases to the old root.
    Probe {
        name: "p03-alias-old-root",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::Stay",
        files: &[(
            "a.cpp",
            "namespace legacy { struct Stay { static constexpr int v = 1; }; }\n\
             namespace legacy { struct Mine { static constexpr int v = 2; }; }\n\
             namespace L = legacy;\n\
             namespace LL = ::legacy;\n\
             namespace legacy {\n\
             namespace L2 = legacy;\n\
             constexpr int user() { return L::Stay::v + L::Mine::v * 10 + LL::Mine::v * 100 + L2::Stay::v * 1000 + L2::Mine::v * 10000; }\n\
             }\n\
             constexpr int g() { return L::Stay::v + L::Mine::v * 10 + LL::Stay::v * 100; }\n\
             static_assert(legacy::user() == 1 + 20 + 200 + 1000 + 20000);\n\
             static_assert(g() == 1 + 20 + 100);\n",
        )],
        observers: None,
    },
    // P04: an inline namespace inside the old root.
    Probe {
        name: "p04-inline-ns",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::S",
        files: &[(
            "a.cpp",
            "namespace legacy { inline namespace v1 { struct S { static constexpr int v = 1; }; } }\n\
             namespace legacy { inline namespace v1 { struct T { static constexpr int v = 2; }; } }\n\
             namespace legacy {\n\
             constexpr int u() { return S::v + v1::T::v * 10 + legacy::v1::S::v * 100 + legacy::T::v * 1000 + v1::S::v * 10000 + T::v * 100000; }\n\
             }\n\
             constexpr int w() { return legacy::S::v + legacy::v1::T::v * 10; }\n\
             static_assert(legacy::u() == 1 + 20 + 100 + 2000 + 10000 + 200000);\n\
             static_assert(w() == 21);\n",
        )],
        observers: None,
    },
    // P05: elaborated specifiers (unqualified and qualified) naming a stayer from moved code.
    Probe {
        name: "p05-elaborated",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::X",
        files: &[(
            "a.cpp",
            "namespace legacy { struct X { int a; }; }\n\
             namespace legacy { struct Y { int b; }; }\n\
             namespace legacy {\n\
             constexpr bool el() { struct X* p = nullptr; struct legacy::Y* q = nullptr; return __is_same(decltype(p), ::legacy::X*) && __is_same(decltype(q), ::legacy::Y*); }\n\
             }\n\
             static_assert(legacy::el());\n",
        )],
        observers: None,
    },
    // P06: unqualified friend redeclaring a staying function from a moving class.
    Probe {
        name: "p06-friend",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::peek()",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int peek(); }\n\
             namespace legacy { class C { static constexpr int v = 4; friend constexpr int peek(); }; }\n\
             namespace legacy { constexpr int peek() { return C::v; } }\n\
             static_assert(legacy::peek() == 4);\n",
        )],
        observers: None,
    },
    // P07: dependent names (Q2): this->g, unqualified call with dependent
    // argument, qualified dependent call, T::template, dependent base.
    Probe {
        name: "p07-dependent",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::f(int)\nstay legacy::K",
        files: &[(
            "a.cpp",
            "namespace legacy {\n\
             constexpr int f(int) { return 1; }\n\
             struct K { template <class U> static constexpr int k() { return 3; } constexpr operator int() const { return 0; } };\n\
             }\n\
             namespace legacy {\n\
             template <class T> struct B { constexpr int g() const { return 5; } };\n\
             template <class T> struct D : B<T> {\n\
               constexpr int h(T t) const { return this->g() + legacy::f(t) + T::template k<int>(); }\n\
               constexpr int i(T t) const { return f(t); }\n\
             };\n\
             }\n\
             static_assert(legacy::D<legacy::K>{}.h(legacy::K{}) == 9);\n",
        )],
        observers: None,
    },
    // P08: keep vote over a template-id must not cover its arguments.
    Probe {
        name: "p08-template-args",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::Box",
        files: &[(
            "a.cpp",
            "namespace legacy { template <class T> struct Box { static constexpr int v = T::v; }; }\n\
             namespace legacy { struct Mine { static constexpr int v = 7; }; }\n\
             namespace stays {\n\
             constexpr int a() { return legacy::Box<legacy::Mine>::v; }\n\
             }\n\
             namespace legacy { constexpr int b() { return Box<Mine>::v; } }\n\
             static_assert(stays::a() == 7);\n\
             static_assert(legacy::b() == 7);\n",
        )],
        observers: None,
    },
    // P09: tier-2 macro body: one expansion needs an edit (moved ctx, staying
    // callee), another binds a global of the same name and is "not of
    // interest" (no keep vote).
    Probe {
        name: "p09-tier2-silent-expansion",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::helper()",
        files: &[
            ("m.h", "#pragma once\n#define CALL_H helper()\n"),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 namespace legacy { constexpr int helper() { return 1; } }\n\
                 constexpr int helper() { return 2; }\n\
                 namespace legacy { constexpr int f() { return CALL_H; } }\n\
                 constexpr int k() { return CALL_H; }\n\
                 static_assert(legacy::f() == 1);\n\
                 static_assert(k() == 2);\n",
            ),
        ],
        observers: None,
    },
    // P10: tier-1 macro argument substituted into two scopes.
    Probe {
        name: "p10-tier1-two-scopes",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::helper()",
        files: &[(
            "a.cpp",
            "namespace legacy { constexpr int helper() { return 1; } }\n\
             constexpr int helper() { return 2; }\n\
             #define DEF(x) namespace legacy { constexpr int f() { return x; } } constexpr int g() { return x; }\n\
             DEF(helper())\n\
             static_assert(legacy::f() == 1);\n\
             static_assert(g() == 2);\n",
        )],
        observers: None,
    },
    // P11: tier-2 macro expanded in a read-only file binding a different entity.
    Probe {
        name: "p11-tier2-readonly-expansion",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::helper()",
        files: &[
            ("m.h", "#pragma once\n#define CALL_H helper()\n"),
            (
                "dep/r.h",
                "#pragma once\n#include \"m.h\"\n\
                 namespace other { constexpr int helper() { return 3; } constexpr int g() { return CALL_H; } }\n",
            ),
            (
                "a.cpp",
                "#include \"m.h\"\n\
                 namespace legacy { constexpr int helper() { return 1; } }\n\
                 #include \"dep/r.h\"\n\
                 namespace legacy { constexpr int f() { return CALL_H; } }\n\
                 static_assert(legacy::f() == 1);\n\
                 static_assert(other::g() == 3);\n",
            ),
        ],
        observers: None,
    },
    // P12: two configurations: the same header bytes are a class member in
    // one and a namespace-scope mover in the other (keep vote of R2(0)).
    Probe {
        name: "p12-two-config-local",
        from: "legacy",
        to: "acme",
        policy: "",
        files: &[
            (
                "h.h",
                "#pragma once\n\
                 namespace legacy { struct Mine { static constexpr int v = 1; }; }\n\
                 struct Host {\n\
                 #ifdef CFG_A\n\
                   struct Mine { static constexpr int v = 2; };\n\
                 #endif\n\
                   static constexpr int get() { using namespace legacy; return Mine::v; }\n\
                 };\n",
            ),
            ("a.cpp", "#define CFG_A 1\n#include \"h.h\"\nstatic_assert(Host::get() == 2);\n"),
            ("b.cpp", "#include \"h.h\"\nstatic_assert(Host::get() == 1);\n"),
        ],
        observers: Some(&[("a.cpp", &[]), ("b.cpp", &[])]),
    },
    // P13: using-declaration in a moved block naming a dependency's entity, and
    // an alias in a moved block written relative to the old root.
    Probe {
        name: "p13-using-and-relative-alias",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::sub::y",
        files: &[
            (
                "dep/d.h",
                "#pragma once\nnamespace dep { struct Thing { static constexpr int v = 5; }; }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/d.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { namespace sub { constexpr int z = 7; } }\n\
                 namespace legacy {\n\
                 using dep::Thing;\n\
                 namespace S = sub;\n\
                 constexpr int f() { return Thing::v + S::y * 10 + S::z * 100; }\n\
                 }\n\
                 static_assert(legacy::f() == 5 + 60 + 700);\n",
            ),
        ],
        observers: None,
    },
    // P14: name found through a using-directive at global scope and in a moved block.
    Probe {
        name: "p14-directives",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::det::s",
        files: &[(
            "a.cpp",
            "namespace legacy { namespace det { constexpr int s = 1; } }\n\
             namespace legacy { namespace det { constexpr int m = 2; } }\n\
             namespace legacy {\n\
             using namespace det;\n\
             constexpr int f() { return s + m * 10; }\n\
             }\n\
             namespace user { using namespace legacy::det; constexpr int g() { return s + m * 10; } }\n\
             static_assert(legacy::f() == 21);\n\
             static_assert(user::g() == 21);\n",
        )],
        observers: None,
    },
    // P15: base specifier, injected-class-name and designator.
    Probe {
        name: "p15-r7-roles",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::Base",
        files: &[(
            "a.cpp",
            "namespace legacy { struct Base { int k; static constexpr int id = 3; }; }\n\
             namespace legacy {\n\
             struct D : Base { static constexpr int get() { return Base::id + D::id2; } static constexpr int id2 = 4; };\n\
             struct P { int a; int b; };\n\
             constexpr int des() { P p{.a = 1, .b = 2}; Base bb{.k = 5}; return p.a + p.b + bb.k; }\n\
             }\n\
             static_assert(legacy::D::get() == 7);\n\
             static_assert(legacy::des() == 8);\n",
        )],
        observers: None,
    },
    // P16: out-of-line definition at global scope of a moving member; body
    // uses a staying function and a global.
    Probe {
        name: "p16-out-of-line",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::st()",
        files: &[(
            "a.cpp",
            "constexpr int gl() { return 100; }\n\
             namespace legacy { constexpr int st() { return 1; } }\n\
             namespace legacy { constexpr int mv() { return 10; } struct C { static int f(); }; }\n\
             int legacy::C::f() { return st() + mv() + gl(); }\n\
             int main() { return legacy::C::f() == 111 ? 0 : 1; }\n",
        )],
        observers: None,
    },
    // P17: alias in a moved block written relative to the old root, with a
    // dependency that already declares the destination's view of it.
    Probe {
        name: "p17-relative-alias-moved",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::sub::y",
        files: &[
            (
                "dep/a.h",
                "#pragma once\nnamespace acme { namespace sub { constexpr int y = 99; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/a.h\"\n\
                 namespace legacy { namespace sub { constexpr int y = 6; } }\n\
                 namespace legacy { namespace sub { constexpr int z = 7; } }\n\
                 namespace legacy {\n\
                 namespace S = sub;\n\
                 constexpr int f() { return S::y + S::z * 10; }\n\
                 }\n\
                 static_assert(legacy::f() == 6 + 70);\n",
            ),
        ],
        observers: None,
    },
    // P18: two configurations: same header bytes found by ordinary lookup of a
    // global in one (not of interest) and through a directive to a mover in
    // the other.
    Probe {
        name: "p18-two-config-global",
        from: "legacy",
        to: "acme",
        policy: "",
        files: &[
            (
                "h.h",
                "#pragma once\n\
                 namespace legacy { constexpr int val() { return 1; } }\n\
                 #ifdef CFG_A\n\
                 constexpr int val() { return 2; }\n\
                 #else\n\
                 using namespace legacy;\n\
                 #endif\n\
                 constexpr int get() { return val(); }\n",
            ),
            ("a.cpp", "#define CFG_A 1\n#include \"h.h\"\nstatic_assert(get() == 2);\n"),
            ("b.cpp", "#include \"h.h\"\nstatic_assert(get() == 1);\n"),
        ],
        observers: Some(&[("a.cpp", &[]), ("b.cpp", &[])]),
    },
    // P19: conversion-function and destructor names that contain a type
    // reference to a mover (keep vote over the whole member name).
    Probe {
        name: "p19-conversion-name",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::H\nstay legacy::g()",
        files: &[(
            "a.cpp",
            "namespace legacy { struct Mine { int v = 3; }; }\n\
             namespace legacy { struct H { constexpr operator Mine() const { return {}; } }; }\n\
             namespace legacy { constexpr int g() { return H{}.operator Mine().v; } }\n\
             static_assert(legacy::g() == 3);\n",
        )],
        observers: None,
    },
    // P20: macro body naming a local variable in one expansion and a
    // namespace-scope mover in another.
    Probe {
        name: "p20-tier2-local-vs-mover",
        from: "legacy",
        to: "acme",
        policy: "stay legacy::s()",
        files: &[(
            "a.cpp",
            "#define GETX x\n\
             namespace legacy { constexpr int x = 1; }\n\
             namespace legacy { constexpr int s() { return GETX; } }\n\
             constexpr int f() { int x = 2; return GETX; }\n\
             static_assert(legacy::s() == 1);\n\
             static_assert(f() == 2);\n",
        )],
        observers: None,
    },
];

#[test]
fn zz_review195_dump_probes() {
    let mut all = String::new();
    for p in PROBES {
        all.push_str(&run_probe(p));
    }
    std::fs::create_dir_all(dump_root()).unwrap();
    std::fs::write(dump_root().join("summary.txt"), &all).unwrap();
    eprintln!("{all}");
}

// ---------------------------------------------------------------------------
// Q5: a real slice. One LLVM `lib/Support` TU under `llvm => acme`, with
// `lib/Support` and `include/llvm/Support` owned and everything else
// read-only. Counts decisions by kind and reason, and times `plan_requalify`.
// Run with `ZZ195_LLVM_TU=<abs path of .cpp>` and `--ignored`.

mod llvm_slice {
    use std::collections::BTreeMap;
    use std::time::Instant;

    use slip_digest::query::Keys;
    use slip_kiln::ParseOptions;
    use slip_kiln::kiln::source::FileId;
    use slip_kiln::sites::Sites;
    use slip_model::edits::Stance;
    use slip_model::hash::content_digest;
    use slip_model::migrate::{
        BasisLookup, BasisPartLoader, FACT_KIND_OWNERSHIP, MigrateRule, OwnershipFact, StayEntry,
        StayReason, StaySetPart,
    };
    use slip_model::transform::Ownership;
    use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};
    use slip_reduce::Shards;
    use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold};
    use slip_refactor::relocate::{BlobSink, MigrateClaimBuilder, extract_facts, publish_facts};
    use slip_refactor::requalify::{
        CaptureSource, CaptureStatus, UntouchedAliases, UntouchedDirectives, plan_requalify,
    };

    #[derive(Default)]
    struct Store(BTreeMap<Digest, Vec<u8>>);
    impl BlobSink for Store {
        fn has_blob(&self, id: &Digest) -> Result<bool, String> {
            Ok(self.0.contains_key(id))
        }
        fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
            self.0.insert(*id, bytes.to_vec());
            Ok(())
        }
    }
    impl BlobStore for Store {
        fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
            Ok(self.0.get(id).cloned())
        }
    }
    impl BasisPartLoader for Store {
        fn load_part(&self, d: &Digest) -> Result<Vec<u8>, String> {
            self.0.get(d).cloned().ok_or_else(|| format!("missing {d}"))
        }
    }
    struct Disk;
    impl FileSource for Disk {
        fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
            Ok(std::fs::read(std::str::from_utf8(path).unwrap()).ok())
        }
    }
    struct OneShard(Digest, Vec<u8>);
    impl Shards for OneShard {
        fn open(&self, _i: usize) -> Result<Option<Vec<u8>>, String> {
            Ok(Some(self.1.clone()))
        }
        fn len(&self) -> usize {
            1
        }
        fn observer(&self, _i: usize) -> Digest {
            self.0
        }
    }
    struct Empty;
    impl CaptureSource for Empty {
        fn capture_status(&mut self, _f: &[u8], _i: &[u8]) -> Result<CaptureStatus, String> {
            Ok(CaptureStatus::Free)
        }
        fn root_shadowed(&mut self, _f: &[u8], _r: &[u8]) -> Result<bool, String> {
            Ok(false)
        }
    }

    fn vm_hwm_kb() -> u64 {
        let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        s.lines()
            .find(|l| l.starts_with("VmHWM:"))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    #[test]
    #[ignore = "needs the LLVM corpus; set ZZ195_LLVM_TU"]
    #[allow(clippy::too_many_lines)]
    fn zz_review195_llvm_support_slice() {
        let Some(tu) = std::env::var_os("ZZ195_LLVM_TU") else { return };
        let tu = tu.to_string_lossy().into_owned();
        let src = "/build/slip-helper/corpus/llvm/src/llvm";
        let bld = "/build/slip-helper/corpus/llvm/build";
        let argv_s = format!(
            "/usr/bin/clang++-19 -DGTEST_HAS_RTTI=0 -D_GNU_SOURCE -D__STDC_CONSTANT_MACROS \
             -D__STDC_FORMAT_MACROS -D__STDC_LIMIT_MACROS -I{bld}/lib/Support \
             -I{src}/lib/Support -I{bld}/include -I{src}/include -DNDEBUG -std=c++17 \
             -fno-exceptions -fno-rtti -c {tu}"
        );
        let argv: Vec<Vec<u8>> = argv_s.split_whitespace().map(|s| s.as_bytes().to_vec()).collect();
        let main_bytes = std::fs::read(&tu).unwrap();
        let command =
            Command { directory: format!("{bld}/lib/Support").into_bytes(), argv, env: Vec::new() };
        let obs = Observer {
            id: command.observer_id(),
            command,
            language: Language::Cxx,
            main: FileRef {
                path: tu.clone().into_bytes(),
                size: main_bytes.len() as u64,
                content: content_digest(&main_bytes),
            },
            cost_hint: main_bytes.len() as u64,
            origins: vec![Origin { configuration: 0, entry: 0 }],
        };
        let ownership = Ownership {
            owned: match std::env::var("ZZ195_OWN_ALL") {
                Ok(_) => vec![src.as_bytes().to_vec(), bld.as_bytes().to_vec()],
                Err(_) => vec![
                    format!("{src}/lib/Support").into_bytes(),
                    format!("{src}/include/llvm/Support").into_bytes(),
                ],
            },
            readonly: vec![b"/".to_vec()],
            rebuilt: Vec::new(),
        };
        let rule = MigrateRule::parse("llvm", "acme").unwrap();

        let mut store = Store::default();
        let (o, r, own) = (obs.clone(), rule.clone(), ownership.clone());
        let t_map0 = Instant::now();
        let (mut shard0, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&o, Phase::Map, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    extract_facts(unit, &r, &own, &sp)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        eprintln!("round0 parse+facts: {:?}", t_map0.elapsed());
        let facts = facts.unwrap().unwrap();
        // The fold of this one observer fails at this base (`unit_unknown`,
        // outside WP-195), so fold a stand-in tree for a valid basis and put
        // every S1 dependency unit of the real observer into its stay set.
        let mut stays: Vec<Digest> = Vec::new();
        for (blob, _) in facts.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                let own = OwnershipFact::from_bytes(pl).unwrap();
                for e in own.entities {
                    if e.dependency {
                        stays.push(if e.is_unit { e.key } else { e.unit.unwrap_or(e.key) });
                    }
                }
            }
        }
        eprintln!("S1 dependency units: {}", stays.len());
        let _ = (&mut shard0, publish_facts(&facts, &mut store).unwrap());
        let tiny = slip_kiln::tree::Tree::new(
            &crate::common::work_root(),
            "zz195-tiny",
            &[("a.cpp", b"namespace llvm { int x; }\n".as_slice())],
        )
        .unwrap();
        let troot = tiny.root().to_string_lossy().into_owned();
        let tobs = tiny.observer("a.cpp", "c++17", &[]);
        let town = Ownership { owned: vec![troot.into_bytes()], readonly: Vec::new(), rebuilt: Vec::new() };
        let mut tstore = Store::default();
        let (to, tr) = (tobs.clone(), rule.clone());
        let (mut tshard, tfacts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&to, Phase::Map, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    extract_facts(unit, &tr, &town, &sp)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        tshard.facts = Some(publish_facts(&tfacts.unwrap().unwrap(), &mut tstore).unwrap());
        let folded = fold(
            &OneShard(tobs.id, tshard.to_bytes()),
            &tstore,
            &Disk,
            &mut FoldOptions::new(rule.clone()),
        )
        .unwrap();
        let mut stay_part =
            StaySetPart::from_bytes(&folded.parts_bytes[&folded.basis.stay_set]).unwrap();
        for k in stays {
            stay_part.entries.push(StayEntry { key: k, reasons: vec![StayReason::S1Dependency] });
        }
        stay_part.entries.sort_by_key(|e| e.key);
        stay_part.entries.dedup_by_key(|e| e.key);
        let sb = stay_part.to_bytes();
        let sd = content_digest(&sb);
        let mut pm = folded.parts_bytes.clone();
        pm.insert(sd, sb);
        let mut root = folded.basis.clone();
        root.stay_set = sd;
        let parts = Store(pm);
        let (o, r, own) = (obs.clone(), rule.clone(), ownership.clone());
        let (_, out) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&o, Phase::Map, 1, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let mut keys = Keys::new(&input);
                    let mut basis = BasisLookup::new(&root, &parts);
                    let sites = Sites::new(unit, &own);
                    let fref = |f: FileId| sites.file_ref(f);
                    let mut builder = MigrateClaimBuilder::new();
                    let refs = slip_kiln::written::all_written_refs(unit).len();
                    let hwm0 = vm_hwm_kb();
                    let t0 = Instant::now();
                    let c = plan_requalify(
                        unit,
                        &r,
                        &own,
                        &mut keys,
                        &mut basis,
                        &fref,
                        &sp,
                        &mut Empty,
                        &mut UntouchedDirectives,
                        &mut UntouchedAliases,
                        &mut builder,
                    )
                    .unwrap();
                    let el = t0.elapsed();
                    let hwm1 = vm_hwm_kb();
                    let (edits, _, _) = builder.finish(content_digest(b"zz"));
                    let mut reasons: BTreeMap<String, u64> = BTreeMap::new();
                    for cl in &edits.claims {
                        if cl.stance == Stance::Refuse {
                            *reasons.entry(format!("{:?}", cl.reason)).or_default() += 1;
                        }
                    }
                    (refs, c, el, hwm0, hwm1, reasons, edits.claims.len())
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        let (refs, c, el, hwm0, hwm1, reasons, nclaims) = out.expect("unit parsed");
        eprintln!(
            "TU {tu}\n all_written_refs={refs} counters={c:?}\n claims after dedupe={nclaims}\n \
             plan_requalify {el:?} ({:.2} us/examined ref)\n VmHWM before={hwm0} kB after={hwm1} kB\n \
             refusals by reason={reasons:?}",
            el.as_secs_f64() * 1e6 / c.references_examined.max(1) as f64
        );
    }
}
