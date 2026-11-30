//! WP-192 independent review probes (not for merge).

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::Digest;
use slip_model::migrate::{
    AdlUsesFact, AliasesFact, DirectiveTableFact, DirectivesFact, FACT_KIND_ADL_USES,
    FACT_KIND_ALIASES, FACT_KIND_DIRECTIVE_TABLE, FACT_KIND_DIRECTIVES, FACT_KIND_GENERATED,
    FACT_KIND_MACRO_NAMES, FACT_KIND_NAMES, FACT_KIND_READONLY_REFS, FACT_KIND_ROOT_ENTITIES,
    FACT_KIND_SHADOWS, FACT_KIND_SIGNATURES, FACT_KIND_STRINGS_RTTI, FACT_KIND_UNCOVERED,
    GeneratedFact, MacroNamesFact, MigrateRule, NamesFact, ReadOnlyRefsFact, RootEntitiesFact,
    ShadowsFact, SignaturesFact, StringsRttiFact, UncoveredFact,
};
use slip_model::transform::Ownership;
use slip_refactor::relocate::{ObserverFacts, extract_facts};

pub fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

pub struct Run {
    pub root: String,
    pub obs: Vec<ObserverFacts>,
}

pub fn run_with(
    name: &str,
    files: &[(&str, &str)],
    observers: &[(&str, &[&str])],
    readonly_dirs: &[&str],
) -> Run {
    let owned_files: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), name, &owned_files).expect("tree");
    let root_str = tree.root().to_string_lossy().into_owned();
    let readonly: Vec<Vec<u8>> =
        readonly_dirs.iter().map(|d| format!("{root_str}/{d}").into_bytes()).collect();
    let rebuilt = if tree.root().join("gen").exists() {
        vec![format!("{root_str}/gen").into_bytes()]
    } else {
        vec![]
    };
    let ownership = Ownership { owned: vec![root_str.as_bytes().to_vec()], readonly, rebuilt };
    let mut out = Vec::new();
    for &(main, extra) in observers {
        let obs = tree.observer(main, "c++20", extra);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let own = ownership.clone();
        let (_, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 0, opts, |unit| {
                    let errs = unit.errors();
                    let sp = |f: FileId| -> Vec<u8> {
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
                    (errs, extract_facts(unit, &r, &own, &sp))
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .expect("parse");
        let (errs, facts) = facts.expect("unit");
        let facts = facts.unwrap_or_else(|e| panic!("extract failed: {e}"));
        if errs > 0 {
            println!("NOTE: observer {main} has {errs} errors");
        }
        out.push(facts);
    }
    Run { root: root_str, obs: out }
}

pub fn run(name: &str, files: &[(&str, &str)], observers: &[(&str, &[&str])]) -> Run {
    run_with(name, files, observers, &["dep"])
}

fn short(d: &Digest) -> String {
    format!("{d}")[..8].to_owned()
}

fn path(p: &[Vec<u8>]) -> String {
    p.iter().map(|s| String::from_utf8_lossy(s).into_owned()).collect::<Vec<_>>().join("::")
}

/// Decodes every row of kinds 16..=28 into a readable dump, per observer and file.
pub fn dump(run: &Run) -> String {
    let mut s = String::new();
    for (i, obs) in run.obs.iter().enumerate() {
        let _ = writeln!(s, "=== observer {i}: survey_fact_bytes={} passes={}", obs.survey_fact_bytes, obs.directive_table_passes);
        let mut by_file: BTreeMap<String, Vec<(u64, Vec<u8>)>> = BTreeMap::new();
        for (blob, _) in obs.blobs.values() {
            let f = String::from_utf8_lossy(&blob.file).replace(&format!("{}/", run.root), "");
            for row in &blob.rows {
                by_file.entry(f.clone()).or_default().push((row.kind, row.payload.clone()));
            }
        }
        for (f, rows) in by_file {
            let _ = writeln!(s, "--- {f}");
            for (k, p) in rows {
                let line = match k {
                    FACT_KIND_SIGNATURES => {
                        let x = SignaturesFact::from_bytes(&p).unwrap();
                        x.entries
                            .iter()
                            .map(|e| {
                                format!(
                                    "SIG {} key={} op={} hf={} ns={} unk={} ents={:?} nss={:?}",
                                    e.name,
                                    short(&e.key),
                                    e.is_operator,
                                    e.is_hidden_friend,
                                    path(&e.namespace_path),
                                    e.assoc_unknown,
                                    e.assoc_entities.iter().map(short).collect::<Vec<_>>(),
                                    e.assoc_namespaces.iter().map(|p| path(p)).collect::<Vec<_>>()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                    FACT_KIND_ADL_USES => {
                        let x = AdlUsesFact::from_bytes(&p).unwrap();
                        x.uses
                            .iter()
                            .map(|e| {
                                format!(
                                    "ADL {} key={} op={} how={:?} sp={} unk={} ents={:?} nss={:?}",
                                    e.callee_name,
                                    short(&e.callee),
                                    e.is_operator,
                                    e.how,
                                    e.op_spelling,
                                    e.assoc_unknown,
                                    e.assoc_entities.iter().map(short).collect::<Vec<_>>(),
                                    e.assoc_namespaces.iter().map(|p| path(p)).collect::<Vec<_>>()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                    FACT_KIND_NAMES => format!("NAMES {:?}", NamesFact::from_bytes(&p).unwrap())
                        .replace("], [", "],\n  ["),
                    FACT_KIND_ROOT_ENTITIES => {
                        let x = RootEntitiesFact::from_bytes(&p).unwrap();
                        let mut v: Vec<String> = x
                            .entities
                            .iter()
                            .map(|e| {
                                format!(
                                    "ROOT {} key={} unit={} kind={:?} ident={} ns={} hf={} def={}",
                                    e.name,
                                    short(&e.key),
                                    short(&e.unit),
                                    e.kind,
                                    String::from_utf8_lossy(&e.ident),
                                    path(&e.namespace_path),
                                    e.is_hidden_friend,
                                    e.is_defined
                                )
                            })
                            .collect();
                        for w in &x.dest_chain_writes {
                            v.push(format!("DESTCHAIN {:?}", w));
                        }
                        v.join("\n")
                    }
                    FACT_KIND_SHADOWS => format!("SHADOWS {:?}", ShadowsFact::from_bytes(&p).unwrap()),
                    FACT_KIND_DIRECTIVES => {
                        let x = DirectivesFact::from_bytes(&p).unwrap();
                        x.entries
                            .iter()
                            .map(|e| {
                                format!(
                                    "DIR off={} pos={} scope={:?} nom={} reached={:?} before={:?} more={}",
                                    e.file_offset,
                                    e.unit_pos,
                                    e.scope,
                                    path(&e.nominated),
                                    e.reached.iter().map(short).collect::<Vec<_>>(),
                                    e.before_sample.iter().map(short).collect::<Vec<_>>(),
                                    e.has_more_before
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                    FACT_KIND_DIRECTIVE_TABLE => {
                        let x = DirectiveTableFact::from_bytes(&p).unwrap();
                        let mut v = vec![format!(
                            "TABLE files={:?} idents={:?}",
                            x.files
                                .iter()
                                .map(|f| String::from_utf8_lossy(f).replace(&format!("{}/", run.root), ""))
                                .collect::<Vec<_>>(),
                            x.idents.iter().map(|i| String::from_utf8_lossy(i).into_owned()).collect::<Vec<_>>()
                        )];
                        for e in &x.entries {
                            v.push(format!(
                                "  TOK pos={} f={} [{},{}) id={} tier={:?} class={:?}",
                                e.unit_pos,
                                e.file_idx,
                                e.lo,
                                e.hi,
                                String::from_utf8_lossy(&x.idents[e.ident_idx as usize]),
                                e.tier,
                                e.class
                            ));
                        }
                        v.join("\n")
                    }
                    FACT_KIND_MACRO_NAMES => {
                        format!("MACROS {:?}", MacroNamesFact::from_bytes(&p).unwrap())
                    }
                    FACT_KIND_ALIASES => {
                        let x = AliasesFact::from_bytes(&p).unwrap();
                        x.aliases
                            .iter()
                            .map(|a| {
                                format!(
                                    "ALIAS {} [{},{}) target={} reached={:?}",
                                    String::from_utf8_lossy(&a.name),
                                    a.lo,
                                    a.hi,
                                    path(&a.target),
                                    a.reached.iter().map(short).collect::<Vec<_>>()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                    FACT_KIND_UNCOVERED => {
                        let x = UncoveredFact::from_bytes(&p).unwrap();
                        let mut v = vec![format!("UNCOV ro_only={}", x.entered_only_via_readonly)];
                        for r in &x.ranges {
                            v.push(format!(
                                "  RANGE [{},{}) {:?} ctx={:?} toks={:?}",
                                r.lo,
                                r.hi,
                                r.cause,
                                r.context_unit.as_ref().map(short),
                                r.tokens.iter().map(|t| String::from_utf8_lossy(t).into_owned()).collect::<Vec<_>>()
                            ));
                        }
                        v.join("\n")
                    }
                    FACT_KIND_STRINGS_RTTI => {
                        format!("STRINGS {:?}", StringsRttiFact::from_bytes(&p).unwrap())
                    }
                    FACT_KIND_READONLY_REFS => {
                        let x = ReadOnlyRefsFact::from_bytes(&p).unwrap();
                        x.refs
                            .iter()
                            .map(|r| format!("RO_REF {} key={} {}:{}", r.name, short(&r.key), r.line, r.col))
                            .collect::<Vec<_>>()
                            .join("\n")
                    }
                    FACT_KIND_GENERATED => format!("GEN {:?}", GeneratedFact::from_bytes(&p).unwrap()),
                    _ => continue,
                };
                let _ = writeln!(s, "{line}");
            }
        }
    }
    s
}

/// Per relative file, kind -> payload (kind 22 normalised for the root).
pub fn rows(run: &Run) -> Vec<BTreeMap<(String, u64), Vec<u8>>> {
    run.obs
        .iter()
        .map(|obs| {
            let mut m = BTreeMap::new();
            for (blob, _) in obs.blobs.values() {
                let f = String::from_utf8_lossy(&blob.file).replace(&format!("{}/", run.root), "");
                for row in &blob.rows {
                    let payload = if row.kind == FACT_KIND_DIRECTIVE_TABLE {
                        let mut dt = DirectiveTableFact::from_bytes(&row.payload).unwrap();
                        for p in &mut dt.files {
                            *p = String::from_utf8_lossy(p)
                                .replace(&format!("{}/", run.root), "/REL/")
                                .into_bytes();
                        }
                        dt.to_bytes()
                    } else {
                        row.payload.clone()
                    };
                    m.insert((f.clone(), row.kind), payload);
                }
            }
            m
        })
        .collect()
}

pub fn probe(name: &str, files: &[(&str, &str)], observers: &[(&str, &[&str])]) -> Run {
    let r = run(name, files, observers);
    println!("##### {name}\n{}", dump(&r));
    r
}

pub fn probe_ro(
    name: &str,
    files: &[(&str, &str)],
    observers: &[(&str, &[&str])],
    ro: &[&str],
) -> Run {
    let r = run_with(name, files, observers, ro);
    println!("##### {name}\n{}", dump(&r));
    r
}

// ---------------------------------------------------------------------------
// Probes

const API_H: &str = r#"#pragma once
namespace legacy {
struct S { int v; static int sf(); int mem(); };
int hook(S);
int f();
int g();
int m();
struct Fr;
int ff();
struct Base {};
template<class T> struct Tpl {};
inline int own_m() { return 1; }
enum E { e0 };
}
#define OWN_M legacy::own_m()
"#;

#[test]
fn zz_192_readonly_refs() {
    let files: &[(&str, &str)] = &[
        ("src/api.h", API_H),
        ("dep/u_using.h", "#pragma once\nnamespace ro { using legacy::f; }\ninline int ro_using() { return ro::f(); }\n"),
        ("dep/u_using_only.h", "#pragma once\nnamespace ro2 { using legacy::g; }\n"),
        ("dep/u_alias.h", "#pragma once\nnamespace ROL = legacy;\ninline int ro_alias() { return ROL::g(); }\n"),
        ("dep/u_adl.h", "#pragma once\ntemplate<class T> int ro_adl(T t) { return hook(t); }\n"),
        ("dep/u_targ.h", "#pragma once\ntemplate<class T> struct RoBox { T t; };\ninline int ro_targ() { RoBox<legacy::Tpl<int>> b; return sizeof(b); }\n"),
        ("dep/u_macro.h", "#pragma once\n#define RO_M legacy::m()\ninline int ro_macro() { return RO_M; }\n"),
        ("dep/u_macro_unused.h", "#pragma once\n#define RO_M2 legacy::m()\n"),
        ("dep/u_friend.h", "#pragma once\nclass RoF { friend struct legacy::Fr; friend int legacy::ff(); };\n"),
        ("dep/u_ownmacro.h", "#pragma once\ninline int ro_ownm() { return OWN_M; }\n"),
        ("dep/u_dep.h", "#pragma once\ntemplate<class T> int ro_dep() { return T::sf(); }\n"),
        ("dep/u_base.h", "#pragma once\nstruct RoD : legacy::Base {};\n"),
        ("dep/u_member.h", "#pragma once\ninline int ro_mem(legacy::S &s) { return s.mem(); }\n"),
        ("dep/u_enum.h", "#pragma once\ninline int ro_enum() { return legacy::e0; }\n"),
        ("dep/u_decltype.h", "#pragma once\ntemplate<class T> auto ro_dt(T t) -> decltype(hook(t)) { return 0; }\n"),
        (
            "a.cpp",
            r#"#include "src/api.h"
#include "dep/u_using.h"
#include "dep/u_using_only.h"
#include "dep/u_alias.h"
#include "dep/u_adl.h"
#include "dep/u_targ.h"
#include "dep/u_macro.h"
#include "dep/u_macro_unused.h"
#include "dep/u_friend.h"
#include "dep/u_ownmacro.h"
#include "dep/u_dep.h"
#include "dep/u_base.h"
#include "dep/u_member.h"
#include "dep/u_enum.h"
#include "dep/u_decltype.h"
int use() { legacy::S s{1}; return ro_adl(s) + ro_dep<legacy::S>() + ro_dt(s); }
"#,
        ),
    ];
    probe("zz192-ro", files, &[("a.cpp", &[])]);
}

#[test]
fn zz_192_adl() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r#"namespace other { struct O {}; }
namespace other2 { template<class T> struct H {}; }
namespace legacy {
  struct S {};
  enum E { e0 };
  enum class EC { a };
  template<class T> struct W {};
  struct B {};
  struct D : B {};
  struct M { int x; };
  int hook(S) { return 1; }
  int ehook(E) { return 1; }
  int echook(EC) { return 1; }
  template<class T> int thook(W<T>) { return 1; }
  int bhook(const B&) { return 1; }
  int pmhook(int M::*) { return 1; }
  template<class T> int targhook(T) { return 1; }
  struct OB {};
  bool operator==(const OB&, const OB&) { return true; }
  template<class T> bool operator<(const T&, const T&) { return true; }
  struct G {};
  E operator|(E a, E b) { return a; }
}
namespace other { struct OD : legacy::OB {}; template<class T> int ohook(T) { return 2; } }
int use() {
  legacy::S s; int r = hook(s);
  r += ehook(legacy::e0);
  r += echook(legacy::EC::a);
  legacy::W<other::O> w; r += thook(w);
  legacy::D d; r += bhook(d);
  r += pmhook(&legacy::M::x);
  other2::H<legacy::S> h; r += targhook(h);
  other::OD a, b; r += (a == b);
  legacy::G g1, g2; r += (g1 < g2);
  r += (legacy::e0 | legacy::e0);
  legacy::W<legacy::S> ws; r += other::ohook(ws);
  return r;
}
"#,
    )];
    probe("zz192-adl", files, &[("a.cpp", &[])]);
}

#[test]
fn zz_192_directives() {
    let files: &[(&str, &str)] = &[
        (
            "src/h.h",
            r#"#pragma once
namespace legacy { namespace in { int a(); int b(); } int top(); }
namespace acme { int a(); int z(); }
using namespace legacy;
"#,
        ),
        (
            "a.cpp",
            r#"#include "src/h.h"
extern "C" { using namespace legacy::in; }
namespace other { using namespace legacy::in; int u() { return a(); } }
#if 0
using namespace legacy::in;
#endif
int after() { return b() + acme::z() + top(); }
int blk() { using namespace legacy::in; return b(); }
int after2() { return acme::a(); }
"#,
        ),
    ];
    probe("zz192-dir", files, &[("a.cpp", &[])]);
}

#[test]
fn zz_192_aliases_keyless() {
    let files: &[(&str, &str)] = &[
        (
            "x.h",
            "#pragma once\nnamespace legacy { namespace in { template<class T> requires([]{return true;}()) int rf(T){return 3;} } }\n",
        ),
        ("p.h", "#pragma once\nnamespace legacy { namespace in { struct P { int v = 1; }; int f(); int g(); } }\n"),
        (
            "c.cpp",
            r#"#include "x.h"
#include "p.h"
namespace legacy { namespace L = ::legacy::in;
int caller() { return L::rf(0); }
int other() { return L::P{}.v; } }
namespace GL = legacy::in;
namespace GL2 = GL;
int gcaller() { return GL::rf(0); }
int gother() { return GL::P{}.v; }
int via2() { return GL2::f(); }
namespace uns { using namespace GL; int viaudir() { return g(); } }
"#,
        ),
        (
            "d.cpp",
            r#"#include "x.h"
#include "p.h"
using namespace legacy::in;
int c2() { return rf(0) + P{}.v; }
"#,
        ),
    ];
    probe("zz192-alias", files, &[("c.cpp", &[]), ("d.cpp", &[])]);
}

#[test]
fn zz_192_uncovered_nested() {
    let files: &[(&str, &str)] = &[
        (
            "dep/Debug.h",
            "#pragma once\n#define DEBUG_WITH_TYPE(TYPE, X) do { } while (false)\n#define LLVM_DEBUG(X) DEBUG_WITH_TYPE(\"t\", X)\n#define RO_ASSERT(x) ((void)0)\n",
        ),
        (
            "src/OwnDebug.h",
            "#pragma once\n#define O_DWT(TYPE, X) do { } while (false)\n#define O_DEBUG(X) O_DWT(\"t\", X)\n",
        ),
        (
            "a.cpp",
            r#"#include "dep/Debug.h"
#include "src/OwnDebug.h"
namespace legacy { int dbgs(); }
void f1() { LLVM_DEBUG(legacy::dbgs()); }
void f2() { RO_ASSERT(legacy::dbgs()); }
void f3() { O_DEBUG(legacy::dbgs()); }
"#,
        ),
    ];
    probe("zz192-uncov", files, &[("a.cpp", &[])]);
}

#[test]
fn zz_192_names_shadows() {
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r#"namespace legacy { int x; struct T { int legacy; }; void fn(int legacy) {} }
namespace outer { namespace acme { int q; } int use() { return acme::q; } }
namespace acme { int d; template<class T> void greedy(T) {} void fn(int) {} inline namespace v1 { int iv; } }
namespace acme2 { int a2; }
namespace acme { using namespace acme2; }
int w() { int local = 1; return local + legacy::x + acme::d; }
namespace legacy { int z() { return x; } }
"#,
    )];
    probe("zz192-names", files, &[("a.cpp", &[])]);
}

#[test]
fn zz_192_two_d() {
    let files: &[(&str, &str)] = &[
        (
            "src/h.h",
            r#"#pragma once
namespace legacy {
#ifdef X
int only_x();
inline int hx() { return only_x(); }
#else
int only_nx();
inline int hnx() { return only_nx(); }
#endif
}
"#,
        ),
        ("a.cpp", "#include \"src/h.h\"\nint ua() { return 0; }\n"),
        ("b.cpp", "#include \"src/h.h\"\nint ub() { return 0; }\n"),
    ];
    let r = probe("zz192-twod", files, &[("a.cpp", &["-DX"]), ("b.cpp", &[])]);
    // reversed observer order: per-observer facts identical
    let r2 = run("zz192-twod-rev", files, &[("b.cpp", &[]), ("a.cpp", &["-DX"])]);
    let a = rows(&r);
    let b = rows(&r2);
    assert_eq!(a[0], b[1], "a.cpp facts differ by order");
    assert_eq!(a[1], b[0], "b.cpp facts differ by order");
}

#[test]
fn zz_192_readonly_set_change() {
    let files: &[(&str, &str)] = &[
        ("other/x.h", "#pragma once\nnamespace acme { int helper(int); }\nnamespace legacy { struct Q { int q; }; }\n"),
        (
            "a.cpp",
            "#include \"other/x.h\"\nnamespace legacy { int fa() { return Q{}.q + acme::helper(1); } }\nusing namespace legacy;\nint ga() { return fa(); }\n",
        ),
        ("b.cpp", "namespace legacy { int fb() { return 2; } }\nusing namespace legacy;\nint gb() { return fb(); }\n"),
    ];
    let r1 = run_with("zz192-roset-1", files, &[("a.cpp", &[]), ("b.cpp", &[])], &["dep"]);
    let r2 = run_with("zz192-roset-2", files, &[("a.cpp", &[]), ("b.cpp", &[])], &["dep", "other"]);
    println!("##### roset-1\n{}", dump(&r1));
    println!("##### roset-2\n{}", dump(&r2));
    let a = rows(&r1);
    let b = rows(&r2);
    assert_eq!(a[1], b[1], "b.cpp (does not include other/) changed");
    for (k, v) in &a[0] {
        if b[0].get(k) != Some(v) {
            println!("DIFF a.cpp observer: {k:?}");
        }
    }
    for k in b[0].keys() {
        if !a[0].contains_key(k) {
            println!("NEW in run2: {k:?}");
        }
    }
}

#[test]
fn zz_192_closure_owner() {
    let files: &[(&str, &str)] = &[
        ("dep/ro.h", "#pragma once\ntemplate<class T> int ro_call(T t) { return hook2(t); }\n"),
        (
            "a.cpp",
            r#"namespace legacy {
inline auto lam = [] { return 1; };
int hook2(decltype(lam)) { return 2; }
struct V { int v; };
inline V vv{1};
}
#include "dep/ro.h"
int use() { return hook2(legacy::lam) + ro_call(legacy::lam); }
"#,
        ),
    ];
    probe("zz192-closure", files, &[("a.cpp", &[])]);
}

#[test]
fn zz_192_op_derived_operand() {
    // legacy::D derives from other::Base; operator== in legacy takes Base.
    // R6b: associated set of `d1 == d2` is from the operand types (D, Base).
    let files: &[(&str, &str)] = &[(
        "a.cpp",
        r#"namespace other { struct Base {}; }
namespace legacy {
  struct D : other::Base {};
  bool operator==(const other::Base&, const other::Base&) { return true; }
}
int use() { legacy::D d1, d2; return d1 == d2; }
"#,
    )];
    probe("zz192-opd", files, &[("a.cpp", &[])]);
}

#[test]
fn zz_192_thousand_directives() {
    let mut src = String::from("namespace legacy { int f0() { return 0; } }\nnamespace acme { int f0(int) { return 1; } }\n");
    for i in 0..1000 {
        src.push_str(&format!("namespace n{i} {{ using namespace legacy; int g{i}() {{ return f0(); }} }}\n"));
    }
    let leaked: &'static str = Box::leak(src.into_boxed_str());
    let files: &[(&str, &str)] = &[("a.cpp", leaked)];
    let r = run("zz192-1000", files, &[("a.cpp", &[])]);
    let d = dump(&r);
    let first: Vec<&str> = d.lines().filter(|l| l.starts_with("===")).collect();
    println!("##### zz192-1000 {first:?} dirs={}", d.lines().filter(|l| l.starts_with("DIR ")).count());
}
