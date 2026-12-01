//! Scratch (review of WP-222, not for merge): independent probes of the ownership
//! mapping. Each case extracts every observer (digest + `extract_facts_from_digest`),
//! checks an oracle on every ownership entry (its key is the unmapped key of a real
//! entity of the TU, of the same kind, owned iff `!dependency`), folds, and when the
//! case moves everything, renders the post image (owned files: `legacy` -> `acme`),
//! compiles pre and post with clang 19 and compares the digests.
#![allow(clippy::all, clippy::pedantic, dead_code)]

mod common;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use slip_digest::query::Keys;
use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::Digest;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::migrate::{
    BlockDisposition, FACT_KIND_OWNERSHIP, MigrateRule, OwnershipEntry, OwnershipFact, Policy,
};
use slip_model::transform::Ownership;
use slip_reduce::Shards;
use slip_reduce::fold::{FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{
    BlobSink, ObserverFacts, digest_options, extract_facts_from_digest, publish_facts,
};

#[derive(Default)]
struct MemStore(BTreeMap<Digest, Vec<u8>>);
impl BlobSink for MemStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.0.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.0.insert(*id, bytes.to_vec());
        Ok(())
    }
}

struct VecShards(Vec<(Digest, String, Vec<u8>)>);
impl Shards for VecShards {
    fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[i].2.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, i: usize) -> Digest {
        self.0[i].0
    }
    fn observer_file(&self, i: usize) -> Option<String> {
        Some(self.0[i].1.clone())
    }
}

fn compiler() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for name in ["clang++-19", "clang++"] {
        for d in std::env::split_paths(&path) {
            let p = d.join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn clang(dir: &Path, main: &str) -> Result<(), String> {
    let cc = compiler().expect("clang++ on PATH");
    let o = std::process::Command::new(&cc)
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .arg(dir.join(main))
        .output()
        .unwrap();
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).into_owned()) }
}

/// What the oracle saw of one observer.
#[derive(Debug, Default)]
struct Oracle {
    /// Entries whose key is no entity's unmapped key (phantoms).
    phantom: Vec<OwnershipEntry>,
    /// Entries whose kind or ownership disagrees with the entity of their key.
    wrong: Vec<(OwnershipEntry, KeyKind, bool)>,
    made: usize,
    made_without_post: usize,
    fixed_m: usize,
    entries: usize,
}

fn subject(root: &[u8], raw: &[u8]) -> Vec<u8> {
    raw.to_vec()
}

fn extract(
    tree: &Tree,
    main: &str,
    rule: &MigrateRule,
    own: &Ownership,
) -> (slip_model::Shard, ObserverFacts, Oracle) {
    let obs = tree.observer(main, "c++20", &[]);
    let rule = rule.clone();
    let own = own.clone();
    let main_s = main.to_owned();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let (shard, r) = slip_kiln::parse_observer_with(
                &obs,
                slip_model::Phase::Map,
                1,
                {
                    let mut o = ParseOptions::default();
                    o.pp_record = true;
                    o.written = true;
                    o
                },
                |unit| {
                    assert_eq!(unit.errors(), 0, "kiln errors in {main_s}");
                    let sp =
                        |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                    let ro = ReadOnlyFiles::new(Some(&own), unit.sm(), &sp);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
                    let d = slip_digest::digest(&input, &digest_options(&rules, &ro));
                    let facts = extract_facts_from_digest(unit, &d, &rule, &own, &sp)
                        .unwrap_or_else(|e| panic!("extract {main_s}: {e}"));
                    // The oracle: every entity's unmapped key, kind and ownership.
                    let mut keys = Keys::with_read_only(&input, ReadOnly::files(&ro));
                    let mut real: HashMap<Digest, (KeyKind, bool)> = HashMap::new();
                    for dcl in unit.ast().decls.ids() {
                        let e = keys.entity(dcl);
                        if let Ok(k) = keys.key(e) {
                            let owned = keys.owned(e);
                            real.insert(k.id(), (k.kind, owned));
                        }
                    }
                    let mut o = Oracle {
                        made: d.made.len(),
                        made_without_post: d.made.iter().filter(|m| m.post.is_none()).count(),
                        fixed_m: d.fixed.iter().filter(|f| f.as_ == slip_digest::FixedAs::M).count(),
                        ..Oracle::default()
                    };
                    for (blob, _) in facts.blobs.values() {
                        if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                            let f = OwnershipFact::from_bytes(pl).unwrap();
                            for e in f.entities.iter().chain(f.local.iter()) {
                                o.entries += 1;
                                match real.get(&e.key) {
                                    None => o.phantom.push(e.clone()),
                                    Some(&(k, owned)) => {
                                        if k != e.kind || owned == e.dependency {
                                            o.wrong.push((e.clone(), k, owned));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    (facts, o)
                },
            )
            .expect("parse");
            let (facts, o) = r.expect("unit");
            (shard, facts, o)
        })
        .unwrap()
        .join()
        .unwrap()
}

struct Case {
    tree: Tree,
    root: String,
    fold: Result<FoldOutput, String>,
    oracles: Vec<(String, Oracle)>,
    facts: Vec<ObserverFacts>,
}

fn run(name: &str, from: &str, to: &str, files: &[(&str, &str)], observers: &[&str], policy: &str) -> Case {
    let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), name, &bytes).unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let own = Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: vec![format!("{root}/dep").into_bytes()],
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse(from, to).unwrap();
    for &m in observers {
        clang(tree.root(), m).unwrap_or_else(|e| panic!("{name}: clang rejects pre {m}: {e}"));
    }
    let mut store = MemStore::default();
    let mut items = Vec::new();
    let mut oracles = Vec::new();
    let mut all = Vec::new();
    for &m in observers {
        let (mut shard, facts, o) = extract(&tree, m, &rule, &own);
        shard.facts = Some(publish_facts(&facts, &mut store).unwrap());
        items.push((tree.observer(m, "c++20", &[]).id, format!("{root}/{m}"), shard.to_bytes()));
        oracles.push((m.to_owned(), o));
        all.push(facts);
    }
    let mut fm = BTreeMap::new();
    for &(rel, src) in files {
        fm.insert(format!("{root}/{rel}").into_bytes(), src.as_bytes().to_vec());
    }
    let mut opts = FoldOptions::new(rule);
    opts.policy = Policy::parse(policy).unwrap();
    let fold = fold(&VecShards(items), &store.0, &fm, &mut opts).map_err(|e| e.to_string());
    Case { tree, root, fold, oracles, facts: all }
}

fn check_oracle(name: &str, c: &Case) {
    for (m, o) in &c.oracles {
        eprintln!(
            "{name} {m}: made={} (no post {}) fixedM={} entries={} phantom={} wrong={}",
            o.made,
            o.made_without_post,
            o.fixed_m,
            o.entries,
            o.phantom.len(),
            o.wrong.len()
        );
        assert!(o.phantom.is_empty(), "{name} {m}: phantom entries {:#?}", o.phantom);
        assert!(o.wrong.is_empty(), "{name} {m}: mis-bound entries {:#?}", o.wrong);
    }
}

/// Renders the all-movers post image (`legacy` -> `acme` in every owned file), compiles
/// both images and compares the TU digests under the inverse rule.
fn check_all_move(name: &str, c: &Case, files: &[(&str, &str)], observers: &[&str]) {
    let out = c.fold.as_ref().unwrap_or_else(|e| panic!("{name}: fold: {e}"));
    assert!(out.stay_set.entries.is_empty(), "{name}: stay set {:?}", out.stay_set.entries);
    for (f, fp) in &out.file_parts {
        for b in &fp.blocks {
            assert!(b.refusals.is_empty(), "{name}: refusal in {}", String::from_utf8_lossy(f));
            assert_eq!(b.disposition, BlockDisposition::AllMovers, "{name}");
        }
    }
    let post: Vec<(String, String)> = files
        .iter()
        .map(|&(p, s)| {
            let t = if p.starts_with("dep/") {
                s.to_owned()
            } else {
                s.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::")
            };
            (p.to_owned(), t)
        })
        .collect();
    let pre_b: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let post_b: Vec<(&str, &[u8])> = post.iter().map(|(p, s)| (p.as_str(), s.as_bytes())).collect();
    let pre_t = Tree::new(&common::work_root(), &format!("{name}_vpre"), &pre_b).unwrap();
    let post_t = Tree::new(&common::work_root(), &format!("{name}_vpost"), &post_b).unwrap();
    let inv = MigrateRule::parse("acme", "legacy").unwrap();
    let vr = RuleTable::new(vec![inv.to_key_rule()]).unwrap();
    for &m in observers {
        clang(post_t.root(), m).unwrap_or_else(|e| panic!("{name}: clang rejects post {m}: {e}"));
        let a = digest(&pre_t, m, &RuleTable::empty());
        let b = digest(&post_t, m, &vr);
        assert!(a.causes.is_empty() && b.causes.is_empty(), "{name} {m}: causes {:?} {:?}", a.causes, b.causes);
        assert_eq!(a.digests.tu, b.digests.tu, "{name} {m}: verify rejects");
    }
}

fn digest(tree: &Tree, main: &str, rules: &RuleTable) -> slip_digest::Output {
    let obs = tree.observer(main, "c++20", &[]);
    let root = tree.root().to_string_lossy().into_owned();
    let rules = rules.clone();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(
                &obs,
                slip_model::Phase::Verify,
                1,
                {
                    let mut o = ParseOptions::default();
                    o.pp_record = true;
                    o.written = true;
                    o
                },
                |unit| {
                    let rb = format!("{root}/").into_bytes();
                    let sp = |f: FileId| -> Vec<u8> {
                        let Some(raw) = unit.real_path(f) else { return Vec::new() };
                        raw.strip_prefix(rb.as_slice())
                            .map_or_else(|| raw.to_vec(), |r| [b"/src/".as_slice(), r].concat())
                    };
                    let own = Ownership {
                        owned: vec![b"/src".to_vec()],
                        readonly: vec![b"/src/dep".to_vec()],
                        rebuilt: Vec::new(),
                    };
                    let ro = ReadOnlyFiles::new(Some(&own), unit.sm(), &sp);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    slip_digest::digest(
                        &input,
                        &Options {
                            rules: &rules,
                            read_only: ReadOnly::files(&ro),
                            existing: &[],
                            existing_local: &[],
                            detail: Detail::None,
                            names: false,
                            rule_use: !rules.is_empty(),
                            reach_net: false,
                            owned_lists: false,
                        },
                    )
                },
            )
            .unwrap()
            .1
            .unwrap()
        })
        .unwrap()
        .join()
        .unwrap()
}

fn all_move(name: &str, files: &[(&str, &str)], observers: &[&str]) {
    let c = run(name, "legacy", "acme", files, observers, "");
    check_oracle(name, &c);
    check_all_move(name, &c, files, observers);
}

// ---------------------------------------------------------------- Q2: the class

#[test]
fn zz_review222_p1_requires_clauses() {
    all_move(
        "zz222_p1",
        &[(
            "t.cpp",
            "namespace legacy {
template <class T> concept Small = sizeof(T) <= 4;
template <class T> struct Q {
  template <class U> requires Small<U> friend int f(const Q &, U) { return 1; }
  template <class U> requires (!Small<U>) friend int f(const Q &, U) { return 2; }
  friend bool operator==(const Q &, const Q &) requires Small<T> { return true; }
};
inline Q<int> a;
inline Q<long> b;
inline Q<char> c;
}
int use() { return f(legacy::a, 1) + f(legacy::b, 2.0) + f(legacy::c, 'x') + (legacy::a == legacy::a); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_p2_partial_specialisation_friend() {
    all_move(
        "zz222_p2",
        &[(
            "t.cpp",
            "namespace legacy {
template <class T> struct Q {};
template <class T> struct Q<T *> {
  template <class U> friend int f(const Q &, U) { return 0; }
  friend int g(const Q &) { return 1; }
};
inline Q<int *> a;
inline Q<long *> b;
}
int use() { return f(legacy::a, 1) + f(legacy::b, 2.0) + g(legacy::a) + g(legacy::b); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_p3_member_class_template_friends() {
    all_move(
        "zz222_p3",
        &[(
            "t.cpp",
            "namespace legacy {
template <class T> struct Outer {
  template <class U> struct Inner {
    template <class V> friend int f(const Inner &, V) { return 0; }
    friend bool operator==(const Inner &, const Inner &) { return true; }
  };
};
inline Outer<int>::Inner<char> a;
inline Outer<int>::Inner<short> b;
inline Outer<long>::Inner<char> c;
}
int use() { return f(legacy::a, 1) + f(legacy::b, 1) + f(legacy::c, 1.0) + (legacy::a == legacy::a) + (legacy::c == legacy::c); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_p4_adl_only_operator_other_tu() {
    let q = "#pragma once
namespace legacy {
template <class T> struct Q {
  T v;
  template <class U> friend Q operator+(const Q &a, U) { return a; }
};
}
";
    all_move(
        "zz222_p4",
        &[
            ("q.h", q),
            ("a.cpp", "#include \"q.h\"\nint ga() { legacy::Q<int> q{1}; return (q + 2).v; }\n"),
            (
                "b.cpp",
                "#include \"q.h\"\nnamespace legacy { inline Q<long> x{2}; }\nlong gb() { using legacy::x; return (x + 3.0).v + (x + 'c').v; }\n",
            ),
        ],
        &["a.cpp", "b.cpp"],
    );
}

#[test]
fn zz_review222_p5_implicit_by_function_template() {
    all_move(
        "zz222_p5",
        &[(
            "t.cpp",
            "namespace legacy {
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
template <class T> int make(T t) { Q<T> q; return f(q, t); }
}
int use() { return legacy::make(1) + legacy::make(2L) + legacy::make('c'); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_p6a_noexcept_dependent() {
    all_move(
        "zz222_p6a",
        &[(
            "t.cpp",
            "namespace legacy {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) noexcept(sizeof(T) > 4) { return 0; }
  friend int h(const Q &) noexcept(sizeof(T) > 4) { return 1; }
};
inline Q<int> a;
inline Q<long> b;
}
int use() { return f(legacy::a, 1) + f(legacy::b, 1) + h(legacy::a) + h(legacy::b); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_p6b_friend_redeclares_namespace_template() {
    // Every instantiation's friend redeclares the one namespace-scope template.
    all_move(
        "zz222_p6b",
        &[(
            "t.cpp",
            "namespace legacy {
struct S {};
template <class U> int g(const S &, U) noexcept;
template <class T> struct Q { template <class U> friend int g(const S &, U) noexcept; };
inline Q<int> a;
inline Q<long> b;
template <class U> int g(const S &, U) noexcept { return 0; }
}
int use() { return legacy::g(legacy::S{}, 1); }
",
        )],
        &["t.cpp"],
    );
}

// ---------------------------------------------------------------- Q1: the mapping

#[test]
fn zz_review222_q1a_overloads_differ_in_parameter_types() {
    all_move(
        "zz222_q1a",
        &[(
            "t.cpp",
            "namespace legacy {
struct X {}; struct Y {};
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
  template <class U> friend int f(Q &, U) { return 1; }
  template <class U> friend int f(const Q &, U, X) { return 2; }
  template <class U> friend int f(const Q &, U, Y) { return 3; }
};
inline Q<X> a;
inline Q<Y> b;
int k(X) { return 0; } int k(Y) { return 1; } int k(X, Y) { return 2; }
}
int use() { const auto &ca = legacy::a; return f(ca, 1) + f(legacy::a, 1) + f(ca, 1, legacy::X{}) + f(legacy::b, 1, legacy::Y{}) + legacy::k(legacy::X{}); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_q1b_templates_differ_in_template_parameters_or_constraints() {
    all_move(
        "zz222_q1b",
        &[(
            "t.cpp",
            "namespace legacy {
struct S {};
template <class U> int h(const S &) { return 0; }
template <int N> int h(const S &) { return N; }
template <class U> requires (sizeof(U) == 1) int h2(const S &, U) { return 1; }
template <class U> requires (sizeof(U) > 1) int h2(const S &, U) { return 2; }
template <class T> struct Q {
  template <class U> friend int m(const Q &) { return 0; }
  template <int N> friend int m(const Q &) { return N; }
};
inline Q<S> a;
inline Q<int> b;
}
int use() { legacy::S s; return legacy::h<int>(s) + legacy::h<3>(s) + legacy::h2(s, 'c') + legacy::h2(s, 1)
  + m<int>(legacy::a) + m<2>(legacy::b); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_q1c_friend_and_namespace_function_same_signature() {
    all_move(
        "zz222_q1c",
        &[(
            "t.cpp",
            "namespace legacy {
template <class T> struct Q;
int k(const Q<int> &);
template <class T> struct Q { friend int k(const Q &) { return 7; } template <class U> friend int f(const Q &, U) { return 0; } };
template <class U> int f(const Q<long> &, U);
inline Q<int> a;
inline Q<long> b;
int k2(const Q<int> &q) { return k(q); }
}
int use() { return legacy::k(legacy::a) + legacy::f(legacy::b, 1) + legacy::k2(legacy::a); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_q1d_static_functions_two_tus() {
    let h = "#pragma once
namespace legacy {
struct S {};
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
}
";
    let tu = |n: &str| {
        format!(
            "#include \"h.h\"
namespace legacy {{
static int s(const S &) {{ return {n}; }}
template <class U> static int st(const S &, U) {{ return {n}; }}
namespace {{ int an(const S &) {{ return {n}; }} }}
static Q<S> qs; static Q<int> qi;
}}
int use{n}() {{ legacy::S x; return legacy::s(x) + legacy::st(x, 1) + legacy::an(x) + f(legacy::qs, 1) + f(legacy::qi, 1); }}
"
        )
    };
    let (a, b) = (tu("1"), tu("2"));
    all_move("zz222_q1d", &[("h.h", h), ("a.cpp", &a), ("b.cpp", &b)], &["a.cpp", "b.cpp"]);
}

/// A dependency class template with a hidden friend template of the same name as the
/// owned one, both instantiated with owned types (both entries on the slow path).
#[test]
fn zz_review222_q1e_dependency_friend_same_name_slow_path() {
    let dep = "#pragma once
namespace legacy {
template <class T> struct DepQ { template <class U> friend int f(const DepQ &, U) { return 0; } };
}
";
    let t = "#include \"dep/d.h\"
namespace legacy {
struct A {}; struct B {};
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 1; } };
inline DepQ<A> da; inline DepQ<B> db;
inline Q<A> qa; inline Q<B> qb;
}
int use() { return f(legacy::da, 1) + f(legacy::db, 1) + f(legacy::qa, 1) + f(legacy::qb, 1); }
";
    let name = "zz222_q1e";
    let c = run(name, "legacy", "acme", &[("dep/d.h", dep), ("t.cpp", t)], &["t.cpp"], "");
    check_oracle(name, &c);
    let out = c.fold.as_ref().unwrap_or_else(|e| panic!("{name}: fold: {e}"));
    eprintln!("{name}: stay {:?}", out.stay_set.entries.len());
}

/// The rule's target lies inside its source (`legacy => legacy::v2`) and a dependency
/// entity's ruled key equals an owned entity's ruled key (a collision); both reach the slow
/// path. The slow path has no ownership guard.
#[test]
fn zz_review222_q1f_nested_target_collision_slow_path() {
    let z = "#pragma once\nnamespace legacy { struct Z {}; }\n";
    let dep = "#pragma once\n#include \"z.h\"\nnamespace legacy::v2 { int g(legacy::Z); }\n";
    let t = "#include \"z.h\"\n#include \"dep/d.h\"\nnamespace legacy { int g(Z) { return 0; } }\nint use() { return legacy::g(legacy::Z{}) + legacy::v2::g(legacy::Z{}); }\n";
    let name = "zz222_q1f";
    let files = [("z.h", z), ("dep/d.h", dep), ("t.cpp", t)];
    let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), name, &bytes).unwrap();
    clang(tree.root(), "t.cpp").unwrap();
    drop(tree);
    let c = run(name, "legacy", "legacy::v2", &files, &["t.cpp"], "");
    for (m, o) in &c.oracles {
        eprintln!("{name} {m}: phantom={:#?} wrong={:#?}", o.phantom, o.wrong);
    }
    eprintln!("{name}: fold = {:?}", c.fold.as_ref().map(|o| o.stay_set.entries.len()));
    check_oracle(name, &c);
}

/// The same collision under the default shape of rule: an owned entity already in the
/// target namespace and one under `from` that maps onto it.
#[test]
fn zz_review222_q1g_owned_merge_collision() {
    let t = "namespace acme { struct S {}; }
namespace legacy { struct S {}; int g(S) { return 0; } int g(acme::S) { return 1; } }
int use() { return legacy::g(legacy::S{}) + legacy::g(acme::S{}); }
";
    let name = "zz222_q1g";
    let c = run(name, "legacy", "acme", &[("t.cpp", t)], &["t.cpp"], "");
    for (m, o) in &c.oracles {
        eprintln!("{name} {m}: entries={} phantom={:#?} wrong={:#?}", o.entries, o.phantom, o.wrong);
    }
    eprintln!("{name}: fold = {:?}", c.fold.as_ref().map(|o| o.stay_set.entries.len()));
    let mut names: Vec<String> = Vec::new();
    for f in &c.facts {
        for (blob, _) in f.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                for e in OwnershipFact::from_bytes(pl).unwrap().entities {
                    names.push(format!("{} {:?} dep={} key={}", e.name, e.kind, e.dependency, e.key));
                }
            }
        }
    }
    eprintln!("{name}: entries {names:#?}");
    check_oracle(name, &c);
}

fn show(name: &str, c: &Case) {
    let mut names: BTreeMap<Digest, String> = BTreeMap::new();
    for f in &c.facts {
        for (blob, _) in f.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                let of = OwnershipFact::from_bytes(pl).unwrap();
                for e in of.entities.iter().chain(of.local.iter()) {
                    names.insert(e.key, format!("{} {:?} dep={}", e.name, e.kind, e.dependency));
                }
            }
        }
    }
    match &c.fold {
        Err(e) => eprintln!("{name}: fold error {e}"),
        Ok(o) => {
            for s in &o.stay_set.entries {
                eprintln!("{name}: STAY {:?} {}", s.reasons, names.get(&s.key).cloned().unwrap_or_else(|| format!("{}", s.key)));
            }
            for n in &o.notes {
                eprintln!("{name}: note {n}");
            }
        }
    }
}

#[test]
fn zz_review222_q1c_k_nontemplate_prior_declaration() {
    let t = "namespace legacy {
template <class T> struct Q;
int k(const Q<int> &);
template <class T> struct Q { friend int k(const Q &) { return 7; } };
inline Q<int> a;
inline Q<long> b;
}
int use() { return legacy::k(legacy::a); }
";
    let c = run("zz222_q1c_k", "legacy", "acme", &[("t.cpp", t)], &["t.cpp"], "");
    show("zz222_q1c_k", &c);
    check_oracle("zz222_q1c_k", &c);
    check_all_move("zz222_q1c_k", &c, &[("t.cpp", t)], &["t.cpp"]);
}

#[test]
fn zz_review222_q1c_f_template_redeclared_after() {
    let t = "namespace legacy {
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
template <class U> int f(const Q<long> &, U);
inline Q<int> a;
inline Q<long> b;
}
int use() { return legacy::f(legacy::b, 1) + f(legacy::a, 1); }
";
    let c = run("zz222_q1c_f", "legacy", "acme", &[("t.cpp", t)], &["t.cpp"], "");
    show("zz222_q1c_f", &c);
    check_oracle("zz222_q1c_f", &c);
    check_all_move("zz222_q1c_f", &c, &[("t.cpp", t)], &["t.cpp"]);
}

#[test]
fn zz_review222_dump_q1c_f() {
    use slip_kiln::kiln::ast::decl::DeclKind;
    let t = "namespace legacy {
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
template <class U> int f(const Q<long> &, U);
inline Q<int> a;
inline Q<long> b;
}
int use() { return legacy::f(legacy::b, 1) + f(legacy::a, 1); }
";
    let tree = Tree::new(&common::work_root(), "zz222_dump", &[("t.cpp", t.as_bytes())]).unwrap();
    let obs = tree.observer("t.cpp", "c++20", &[]);
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, ParseOptions::default(), |unit| {
                let ast = unit.ast();
                for d in ast.decls.ids() {
                    let k = ast.decls.get(d).kind();
                    if !matches!(k, DeclKind::FunctionTemplate | DeclKind::Function) {
                        continue;
                    }
                    let lc = unit.sm().line_col(ast.decls.get(d).loc());
                    let chain: Vec<_> = ast.redecls_of(d).collect();
                    eprintln!(
                        "DUMP {d:?} {k:?} at {:?} lex={:?} inst_from={:?} redecls={chain:?}",
                        lc.map(|l| (l.line, l.col)),
                        ast.decls.lexical_ctx(d),
                        ast.instantiated_from(d)
                    );
                }
            })
            .unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn zz_review222_p7_inline_namespace_and_other_kinds() {
    all_move(
        "zz222_p7",
        &[(
            "t.cpp",
            "namespace legacy {
inline namespace v1 {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
  friend int g(const Q &) { return 1; }
};
}
struct S {};
template <class T> using QA = Q<T>;
template <class T> constexpr int vt = sizeof(Q<T>);
template <class T> int ft(Q<T>, S) { return vt<T>; }
inline QA<int> a;
inline QA<long> b;
enum class E { e1 };
int fe(E, Q<char>) { return 0; }
}
int use() { return f(legacy::a, 1) + f(legacy::b, 1) + g(legacy::a) + g(legacy::b) + legacy::ft(legacy::a, legacy::S{})
  + legacy::fe(legacy::E::e1, legacy::Q<char>{}); }
",
        )],
        &["t.cpp"],
    );
}

#[test]
fn zz_review222_p8_extern_c_and_using() {
    all_move(
        "zz222_p8",
        &[(
            "t.cpp",
            "namespace legacy {
struct S {};
extern \"C\" int zz222_cfun(S *);
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
inline Q<S> a;
inline Q<int> b;
}
extern \"C\" int zz222_cfun(legacy::S *) { return 0; }
int use() { return f(legacy::a, 1) + f(legacy::b, 1) + legacy::zz222_cfun(nullptr); }
",
        )],
        &["t.cpp"],
    );
}

/// Fixed-side fast path guard: a dependency entity's ruled key equals an owned entity's
/// unmapped key (needs a collision of `T`).
#[test]
fn zz_review222_q1h_fixed_guard() {
    let a = "#pragma once\nnamespace acme { struct T {}; }\n";
    let t = "#pragma once\nnamespace legacy { struct T {}; struct U {}; }\n";
    let d = "#pragma once\n#include \"t.h\"\nnamespace legacy { inline void h(T, U) {} }\n";
    let m = "#include \"dep/a.h\"\n#include \"dep/d.h\"\nnamespace legacy { void h(acme::T, U) {} }\nvoid use() { legacy::h(legacy::T{}, legacy::U{}); legacy::h(acme::T{}, legacy::U{}); }\n";
    let name = "zz222_q1h";
    let c = run(name, "legacy", "acme", &[("dep/a.h", a), ("t.h", t), ("dep/d.h", d), ("m.cpp", m)], &["m.cpp"], "");
    show(name, &c);
    check_oracle(name, &c);
}

/// Neon's variant 5b checks only that clang accepts the split post image; verify it too.
#[test]
fn zz_review222_v5b_split_verify() {
    let pre = "namespace legacy {
namespace pinned {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
inline Q<int> a;
inline Q<long> b;
}
struct Mover {};
}
int run() { legacy::Mover m; (void)m; return f(legacy::pinned::a, 1) + f(legacy::pinned::b, 2L); }
";
    let post = "namespace legacy {
namespace pinned {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
inline Q<int> a;
inline Q<long> b;
}
}
namespace acme {
struct Mover {};
}
int run() { acme::Mover m; (void)m; return f(legacy::pinned::a, 1) + f(legacy::pinned::b, 2L); }
";
    let pre_t = Tree::new(&common::work_root(), "zz222_v5b_pre", &[("t.cpp", pre.as_bytes())]).unwrap();
    let post_t = Tree::new(&common::work_root(), "zz222_v5b_post", &[("t.cpp", post.as_bytes())]).unwrap();
    let inv = MigrateRule::parse("acme", "legacy").unwrap();
    let vr = RuleTable::new(vec![inv.to_key_rule()]).unwrap();
    let a = digest(&pre_t, "t.cpp", &RuleTable::empty());
    let b = digest(&post_t, "t.cpp", &vr);
    eprintln!("v5b causes pre {:?} post {:?}", a.causes, b.causes);
    assert_eq!(a.digests.tu, b.digests.tu, "v5b split: verify rejects");
}
