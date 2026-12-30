//! WP-222 FR1 — permanent non-`zz` ownership oracle suite (ported from the WP-222
//! independent review probes).
//!
//! For every observer of every probe:
//! 1. Compiles pre-image with `clang++-19 -std=c++20 -fsyntax-only`.
//! 2. Runs `slip_digest::digest` + `extract_facts_from_digest`.
//! 3. Asserts the **ownership oracle**: every `OwnershipEntry` (program-wide and local)
//!    has a key equal to the unmapped pre-image key of a real entity in the TU, with
//!    matching `KeyKind` and matching ownership (`owned == !entry.dependency`).
//! 4. Folds and, for all-movers cases, verifies the post-image with `clang++-19` and
//!    `slip_digest` under the inverse rule.

mod common;

use common::oracle;
mod wp222_oracle;

use std::collections::BTreeMap;
use std::path::Path;

use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::Digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{BlockDisposition, MigrateRule, Policy};
use slip_model::transform::Ownership;
use slip_reduce::Shards;
use slip_reduce::fold::{Derived, FoldOptions, FoldOutput, Wraps, fold};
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

fn check_clang(dir: &Path, main: &str, label: &str) {
    let o = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .arg(dir.join(main))
        .output()
        .expect("run clang++");
    assert!(
        o.status.success(),
        "{label}: clang++ rejected {main}:\n{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

fn extract_with_oracle(
    tree: &Tree,
    main: &str,
    rule: &MigrateRule,
    own: &Ownership,
) -> (slip_model::Shard, ObserverFacts, wp222_oracle::Oracle) {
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
                    let sp = |f: FileId| -> Vec<u8> {
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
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

                    let o = wp222_oracle::check(unit, &input, &ro, &d, &facts);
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
    _tree: Tree,
    _scratch: case_scratch::Scratch,
    fold: Result<FoldOutput, String>,
    oracles: Vec<(String, wp222_oracle::Oracle)>,
}

fn run(
    name: &str,
    from: &str,
    to: &str,
    files: &[(&str, &str)],
    observers: &[&str],
    policy: &str,
) -> Case {
    let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, name, &bytes).unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let own = Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: vec![format!("{root}/dep").into_bytes()],
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse(from, to).unwrap();
    for &m in observers {
        check_clang(tree.root(), m, &format!("{name} pre"));
    }
    let mut store = MemStore::default();
    let mut items = Vec::new();
    let mut oracles = Vec::new();
    for &m in observers {
        let (mut shard, facts, o) = extract_with_oracle(&tree, m, &rule, &own);
        shard.facts = Some(publish_facts(&facts, &mut store).unwrap());
        items.push((tree.observer(m, "c++20", &[]).id, format!("{root}/{m}"), shard.to_bytes()));
        oracles.push((m.to_owned(), o));
    }
    let mut fm = BTreeMap::new();
    for &(rel, src) in files {
        fm.insert(format!("{root}/{rel}").into_bytes(), src.as_bytes().to_vec());
    }
    let mut opts = FoldOptions::new(rule, own, Wraps::Unwired, Derived::Unwired);
    opts.policy = Policy::parse(policy).unwrap();
    let fold = fold(&VecShards(items), &store.0, &fm, &mut opts).map_err(|e| e.to_string());
    Case { _tree: tree, _scratch: tree_parent, fold, oracles }
}

fn check_oracle(name: &str, c: &Case) {
    for (m, o) in &c.oracles {
        wp222_oracle::assert_clean(&format!("{name} {m}"), o);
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
                            existing_openings: &[],
                            detail: Detail::None,
                            names: true,
                            rule_use: !rules.is_empty(),
                            reach_net: false,
                            tokens: &[],
                            owned_lists: false,
                            symbols: None,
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

fn check_all_move(name: &str, c: &Case, files: &[(&str, &str)], observers: &[&str]) {
    check_all_move_with_friend(name, c, files, observers, None);
}

/// [`check_all_move`], where the instantiation of a class defines `friend`:
/// its unit is the one that is indeterminate, in both images (WP-631).
fn check_all_move_with_friend(
    name: &str,
    c: &Case,
    files: &[(&str, &str)],
    observers: &[&str],
    friend: Option<&str>,
) {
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
    let pre_t_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let pre_t = Tree::new(&pre_t_parent, &format!("{name}_vpre"), &pre_b).unwrap();
    let post_t_parent =
        case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let post_t = Tree::new(&post_t_parent, &format!("{name}_vpost"), &post_b).unwrap();
    let inv = MigrateRule::parse("acme", "legacy").unwrap();
    let vr = RuleTable::new(vec![inv.to_key_rule()]).unwrap();
    for &m in observers {
        check_clang(post_t.root(), m, &format!("{name} post"));
        let a = digest(&pre_t, m, &RuleTable::empty());
        let b = digest(&post_t, m, &vr);
        for (side, digest) in [("pre", &a), ("post", &b)] {
            let causes: Vec<_> = digest
                .causes
                .iter()
                .map(|(key, cause)| {
                    let unit = digest.names.iter().find(|(k, _)| k == key).expect("named cause");
                    (unit.1.as_str(), *cause)
                })
                .collect();
            let of_friend = friend.map(|f| {
                let f = if side == "post" { f.replace("legacy::", "acme::") } else { f.into() };
                format!("{f}::<injected_friend>")
            });
            let want: Vec<_> = of_friend
                .iter()
                .map(|n| (n.as_str(), slip_digest::Cause::Unaccounted("effects/injected-friend")))
                .collect();
            assert_eq!(causes, want, "{name} {m} {side}");
        }
        assert_eq!(a.digests.tu, b.digests.tu, "{name} {m}: digest equality");
    }
}

fn all_move(name: &str, files: &[(&str, &str)], observers: &[&str]) {
    let c = run(name, "legacy", "acme", files, observers, "");
    check_oracle(name, &c);
    check_all_move(name, &c, files, observers);
}

// ---------------------------------------------------------------------------
// Q2: hidden friend & template class probes

#[test]
fn wp222_oracle_p1_requires_clauses() {
    // Kiln WP-4483 records the satisfaction keys. WP-4529 completes the
    // instantiated non-template friend's trailing constraint account.
    all_move(
        "o222_p1",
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
fn wp222_oracle_p2_partial_specialisation_friend() {
    all_move(
        "o222_p2",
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
fn wp222_oracle_p3_member_class_template_friends() {
    all_move(
        "o222_p3",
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
fn wp222_oracle_p4_adl_only_operator_other_tu() {
    let q = "#pragma once
namespace legacy {
template <class T> struct Q {
  T v;
  template <class U> friend Q operator+(const Q &a, U) { return a; }
};
}
";
    all_move(
        "o222_p4",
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
fn wp222_oracle_p5_implicit_by_function_template() {
    all_move(
        "o222_p5",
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
fn wp222_oracle_p6a_noexcept_dependent() {
    all_move(
        "o222_p6a",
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
fn wp222_oracle_p6b_friend_redeclares_namespace_template() {
    all_move(
        "o222_p6b",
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

#[test]
fn wp222_oracle_p7_inline_namespace_and_other_kinds() {
    // WP-313 compares the Alias keys Kiln WP-4479 records.
    all_move(
        "o222_p7",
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
fn wp222_oracle_p8_extern_c_and_using() {
    // 1. Exact reviewer probe: `extern "C" wp222_cfun` declared in `legacy` and defined at
    //    global scope stays via S2DeclaredOnly while `Q`, `a`, `b`, `S` and all friend
    //    templates move; ownership oracle and fold must pass cleanly.
    let src_global_def = "namespace legacy {
struct S {};
extern \"C\" int wp222_cfun(S *);
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
inline Q<S> a;
inline Q<int> b;
}
extern \"C\" int wp222_cfun(legacy::S *) { return 0; }
int use() { return f(legacy::a, 1) + f(legacy::b, 1) + legacy::wp222_cfun(nullptr); }
";
    let c = run("o222_p8_global", "legacy", "acme", &[("t.cpp", src_global_def)], &["t.cpp"], "");
    check_oracle("o222_p8_global", &c);
    let out = c.fold.as_ref().unwrap_or_else(|e| panic!("o222_p8_global: fold: {e}"));
    // WP-407: `S` brings `wp222_cfun(S *)`, but that potential reach (kind 7 `h_reach`) is
    // forward-only: the staying function holds nothing, `S` moves and the reach is lost.
    assert_eq!(out.stay_set.entries.len(), 1, "only the global-defined extern C decl stays");
    assert_eq!(out.adl_reach_lost.len(), 1, "{:?}", out.adl_reach_lost);

    // 2. Same shape with `extern "C"` defined inside `legacy`: everything moves & verifies.
    all_move(
        "o222_p8_in_ns",
        &[(
            "t.cpp",
            "namespace legacy {
struct S {};
extern \"C\" int wp222_cfun2(S *) { return 0; }
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
inline Q<S> a;
inline Q<int> b;
}
int use() { return f(legacy::a, 1) + f(legacy::b, 1) + legacy::wp222_cfun2(nullptr); }
",
        )],
        &["t.cpp"],
    );
}

// ---------------------------------------------------------------------------
// Q1: ownership mapping & collision probes

#[test]
fn wp222_oracle_q1a_overloads_differ_in_parameter_types() {
    all_move(
        "o222_q1a",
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
fn wp222_oracle_q1b_templates_differ_in_template_parameters_or_constraints() {
    all_move(
        "o222_q1b",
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

/// Note (F4, tracked in Kiln): Kiln does not chain the namespace-scope redeclaration of
/// `f(const Q<long>&, U)` to `Q<long>`'s friend template definition, so S2 keeps it in the
/// stay set; the ownership oracle and fold must still succeed with zero phantoms or mis-binds.
#[test]
fn wp222_oracle_q1c_friend_and_namespace_function_same_signature() {
    let t = "namespace legacy {
template <class T> struct Q;
int k(const Q<int> &);
template <class T> struct Q { friend int k(const Q &) { return 7; } template <class U> friend int f(const Q &, U) { return 0; } };
template <class U> int f(const Q<long> &, U);
inline Q<int> a;
inline Q<long> b;
int k2(const Q<int> &q) { return k(q); }
}
int use() { return legacy::k(legacy::a) + legacy::f(legacy::b, 1) + legacy::k2(legacy::a); }
";
    let c = run("o222_q1c", "legacy", "acme", &[("t.cpp", t)], &["t.cpp"], "");
    check_oracle("o222_q1c", &c);
    assert!(c.fold.is_ok(), "fold failed: {:?}", c.fold.err());
}

/// The friend `k` is declared outside the class too, so verification refuses
/// the right image: a known loss of WP-631, whose cause is asserted here
/// (`spec/verify.md` §4 step 1b; its values: `slip_cli`'s `lost-called`).
/// Ownership, the fold and every other unit are as without the rule.
#[test]
fn wp222_oracle_q1c_k_nontemplate_prior_declaration() {
    let t = "namespace legacy {
template <class T> struct Q;
int k(const Q<int> &);
template <class T> struct Q { friend int k(const Q &) { return 7; } };
inline Q<int> a;
inline Q<long> b;
}
int use() { return legacy::k(legacy::a); }
";
    let files = [("t.cpp", t)];
    let c = run("o222_q1c_k", "legacy", "acme", &files, &["t.cpp"], "");
    check_oracle("o222_q1c_k", &c);
    let friend = Some("legacy::k(const legacy::Q<int> &)");
    check_all_move_with_friend("o222_q1c_k", &c, &files, &["t.cpp"], friend);
}

/// Same Kiln F4 caveat as `q1c`: ownership oracle and fold pass with zero phantoms/mis-binds.
#[test]
fn wp222_oracle_q1c_f_template_redeclared_after() {
    let t = "namespace legacy {
template <class T> struct Q { template <class U> friend int f(const Q &, U) { return 0; } };
template <class U> int f(const Q<long> &, U);
inline Q<int> a;
inline Q<long> b;
}
int use() { return legacy::f(legacy::b, 1) + f(legacy::a, 1); }
";
    let c = run("o222_q1c_f", "legacy", "acme", &[("t.cpp", t)], &["t.cpp"], "");
    check_oracle("o222_q1c_f", &c);
    assert!(c.fold.is_ok(), "fold failed: {:?}", c.fold.err());
}

#[test]
fn wp222_oracle_q1d_static_functions_two_tus() {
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
    all_move("o222_q1d", &[("h.h", h), ("a.cpp", &a), ("b.cpp", &b)], &["a.cpp", "b.cpp"]);
}

#[test]
fn wp222_oracle_q1e_dependency_friend_same_name() {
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
    let c = run("o222_q1e", "legacy", "acme", &[("dep/d.h", dep), ("t.cpp", t)], &["t.cpp"], "");
    check_oracle("o222_q1e", &c);
    assert!(c.fold.is_ok(), "fold failed: {:?}", c.fold.err());
}

/// Nested target collision (`legacy => legacy::v2`) where a dependency entity's ruled key
/// equals an owned entity's ruled key. With F1 (`entity: DeclId`), both resolve directly
/// to their distinct pre-image keys with zero phantoms and zero mis-binds. Since WP-193
/// K1 the fold refuses this `--to` at the rule (`to_tail`).
#[test]
fn wp222_oracle_q1f_nested_target_collision() {
    let z = "#pragma once\nnamespace legacy { struct Z {}; }\n";
    let dep = "#pragma once\n#include \"z.h\"\nnamespace legacy::v2 { int g(legacy::Z); }\n";
    let t = "#include \"z.h\"\n#include \"dep/d.h\"\nnamespace legacy { int g(Z) { return 0; } }\nint use() { return legacy::g(legacy::Z{}) + legacy::v2::g(legacy::Z{}); }\n";
    let c = run(
        "o222_q1f",
        "legacy",
        "legacy::v2",
        &[("z.h", z), ("dep/d.h", dep), ("t.cpp", t)],
        &["t.cpp"],
        "",
    );
    check_oracle("o222_q1f", &c);
    // WP-193 K1 (merged after this test was written): a `--to` tail of more than one
    // component past the parent of `--from` is refused at the rule (`to_tail`, cause
    // `kiln/opening-header`). Extraction and the oracle above are unaffected.
    let err = c.fold.expect_err("legacy => legacy::v2 is refused at the rule (to_tail)");
    assert!(err.contains("to_tail") && err.contains("kiln/opening-header"), "o222_q1f: {err}");
}

/// Merge-round variant of `q1f`: the same collision (a dependency entity's ruled key
/// equals an owned entity's ruled key) under a one-component `--to` (`legacy => acme`),
/// which WP-193 K1 does not refuse at the rule, so the fold runs on it.
#[test]
fn wp222_oracle_q1f_sibling_target_collision() {
    let z = "#pragma once\nnamespace legacy { struct Z {}; }\n";
    let dep = "#pragma once\n#include \"z.h\"\nnamespace acme { int g(legacy::Z); }\n";
    let t = "#include \"z.h\"\n#include \"dep/d.h\"\nnamespace legacy { int g(Z) { return 0; } }\nint use() { return legacy::g(legacy::Z{}) + acme::g(legacy::Z{}); }\n";
    let c = run(
        "o222_q1f_sibling",
        "legacy",
        "acme",
        &[("z.h", z), ("dep/d.h", dep), ("t.cpp", t)],
        &["t.cpp"],
        "",
    );
    check_oracle("o222_q1f_sibling", &c);
    assert!(c.fold.is_ok(), "fold failed: {:?}", c.fold.err());
}

/// Owned merge collision (F5 — S5 collision detection is separate; ownership extraction must
/// still map both owned `g(legacy::S)` and `g(acme::S)` directly to their distinct pre-image
/// keys with zero phantoms and zero mis-binds).
#[test]
fn wp222_oracle_q1g_owned_merge_collision() {
    let t = "namespace acme { struct S {}; }
namespace legacy { struct S {}; int g(S) { return 0; } int g(acme::S) { return 1; } }
int use() { return legacy::g(legacy::S{}) + legacy::g(acme::S{}); }
";
    let c = run("o222_q1g", "legacy", "acme", &[("t.cpp", t)], &["t.cpp"], "");
    check_oracle("o222_q1g", &c);
    assert!(c.fold.is_ok(), "fold failed: {:?}", c.fold.err());
}

/// Fixed-side collision guard: a dependency entity's ruled key equals an owned entity's
/// unmapped key. With F1 (`entity: DeclId`), both resolve directly with zero mis-binds.
#[test]
fn wp222_oracle_q1h_fixed_collision() {
    let dep_a = "#pragma once\nnamespace acme { struct T {}; }\n";
    let hdr_t = "#pragma once\nnamespace legacy { struct T {}; struct U {}; }\n";
    let dep_d = "#pragma once\n#include \"t.h\"\nnamespace legacy { inline void h(T, U) {} }\n";
    let main_src = "#include \"dep/a.h\"\n#include \"dep/d.h\"\nnamespace legacy { void h(acme::T, U) {} }\nvoid use() { legacy::h(legacy::T{}, legacy::U{}); legacy::h(acme::T{}, legacy::U{}); }\n";
    let case = run(
        "o222_q1h",
        "legacy",
        "acme",
        &[("dep/a.h", dep_a), ("t.h", hdr_t), ("dep/d.h", dep_d), ("m.cpp", main_src)],
        &["m.cpp"],
        "",
    );
    check_oracle("o222_q1h", &case);
    assert!(case.fold.is_ok(), "fold failed: {:?}", case.fold.err());
}

/// Variant 5b split post-image verification under `slip_digest` (`pinned` stays in `legacy`,
/// `Mover` moves to `acme`).
#[test]
fn wp222_oracle_v5b_split_verify() {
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
    let pre_t_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let pre_t = Tree::new(&pre_t_parent, "o222_v5b_pre", &[("t.cpp", pre.as_bytes())]).unwrap();
    let post_t_parent =
        case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let post_t = Tree::new(&post_t_parent, "o222_v5b_post", &[("t.cpp", post.as_bytes())]).unwrap();
    check_clang(pre_t.root(), "t.cpp", "o222_v5b pre");
    check_clang(post_t.root(), "t.cpp", "o222_v5b post");
    let inv = MigrateRule::parse("acme", "legacy").unwrap();
    let vr = RuleTable::new(vec![inv.to_key_rule()]).unwrap();
    let a = digest(&pre_t, "t.cpp", &RuleTable::empty());
    let b = digest(&post_t, "t.cpp", &vr);
    assert!(a.causes.is_empty() && b.causes.is_empty(), "causes {:?} {:?}", a.causes, b.causes);
    assert_eq!(a.digests.tu, b.digests.tu, "v5b split: verify rejects");
}

/// WP-254 FR1 (MF1): ownership oracle checks BOTH `dependency` and `rebuilt_opening` bits
/// (and mutual exclusion) on a rebuilt root opening, a rebuilt fragment included inside an
/// owned block, and a read-only dependency.
#[test]
fn wp222_oracle_own_g_rebuilt_root_and_fragment() {
    let files: &[(&str, &str)] = &[
        ("dep/ro.h", "#pragma once\nnamespace legacy { extern int dep_v; }\n"),
        ("gen/root.h", "#pragma once\nnamespace legacy { extern int gen_v; }\n"),
        ("gen/frag.inc", "inline int frag_fn() { return 7; }\n"),
        (
            "m.cpp",
            "#include \"dep/ro.h\"\n#include \"gen/root.h\"\n\
             namespace legacy {\n#include \"gen/frag.inc\"\nint gen_v = 1;\n}\n\
             int use() { return legacy::dep_v + legacy::gen_v + legacy::frag_fn(); }\n",
        ),
    ];
    let bytes: Vec<(&str, &[u8])> = files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, "o222_own_g_rebuilt", &bytes).unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let own = Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: vec![format!("{root}/dep").into_bytes()],
        rebuilt: vec![format!("{root}/gen").into_bytes()],
    };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    check_clang(tree.root(), "m.cpp", "o222_own_g_rebuilt pre");
    let (_, facts, oracle) = extract_with_oracle(&tree, "m.cpp", &rule, &own);
    wp222_oracle::assert_clean("o222_own_g_rebuilt", &oracle);

    // Explicitly check the exact `(dependency, rebuilt_opening)` bits on each entity.
    let mut by_name: BTreeMap<String, (bool, bool)> = BTreeMap::new();
    for (blob, _) in facts.blobs.values() {
        let Some(pl) = blob.row(slip_model::migrate::FACT_KIND_OWNERSHIP) else { continue };
        let fact = slip_model::migrate::OwnershipFact::from_bytes(pl).unwrap();
        for e in fact.entities.iter().chain(fact.local.iter()) {
            assert!(!(e.dependency && e.rebuilt_opening), "mutually exclusive bits: {e:?}");
            by_name.insert(e.name.clone(), (e.dependency, e.rebuilt_opening));
        }
    }
    assert_eq!(by_name.get("legacy::dep_v"), Some(&(true, false)), "{by_name:?}");
    assert_eq!(by_name.get("legacy::gen_v"), Some(&(false, true)), "{by_name:?}");
    assert_eq!(by_name.get("legacy::frag_fn()"), Some(&(false, false)), "{by_name:?}");
}

use common::case_scratch;

/// Every ownership entry of `source`, once: its name, `is_unit`, and the name of `unit`.
fn unit_entries(name: &str, source: &str) -> Vec<(String, bool, Option<String>)> {
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, name, &[("m.cpp", source.as_bytes())]).unwrap();
    let owned = vec![tree.root().to_string_lossy().into_owned().into_bytes()];
    let own = Ownership { owned, readonly: Vec::new(), rebuilt: Vec::new() };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    check_clang(tree.root(), "m.cpp", name);
    let (_, facts, oracle) = extract_with_oracle(&tree, "m.cpp", &rule, &own);
    wp222_oracle::assert_clean(name, &oracle);
    let entries: Vec<_> = facts
        .blobs
        .values()
        .filter_map(|(blob, _)| blob.row(slip_model::migrate::FACT_KIND_OWNERSHIP))
        .map(|row| slip_model::migrate::OwnershipFact::from_bytes(row).unwrap())
        .flat_map(|fact| fact.entities.into_iter().chain(fact.local))
        .collect();
    let names: BTreeMap<_, _> = entries.iter().map(|e| (e.key, e.name.clone())).collect();
    let label = |key: Digest| names.get(&key).cloned().unwrap_or_else(|| key.to_string());
    let mut found: Vec<_> =
        entries.iter().map(|e| (e.name.clone(), e.is_unit, e.unit.map(label))).collect();
    found.sort();
    found.dedup();
    found
}

/// WP-993: a deduction guide that the front end made is no unit of its own. Its unit is
/// the template that it deduces. A guide that the source writes is a unit.
#[test]
fn a_made_guide_goes_with_its_template() {
    const CLASS: &str = "template <class S> concept Sink = requires(S s) { s.put(1); };\n\
        template <Sink S> struct Writer { S& s; explicit Writer(S& to) : s(to) {} };\n";
    const ALIAS: &str = "template <Sink S> using Alias = Writer<S>;\n";
    const WRITTEN: &str = "template <Sink S> Writer(S&, int) -> Writer<S>;\n";
    let guide = |of: &str| format!("legacy::<deduction guide for {of}>");
    let with = |of: &str| (guide(of), false, Some(format!("legacy::{of}")));
    let own = (guide("Writer"), true, None);
    for (name, more, used, expected) in [
        ("class", "", "Writer", vec![with("Writer")]),
        ("alias", ALIAS, "Alias", vec![with("Alias")]),
        ("written-beside", WRITTEN, "Writer", vec![with("Writer"), own]),
        ("unconstrained", "", "Writer", vec![]),
    ] {
        let class = if name == "unconstrained" {
            CLASS.replace("<Sink S>", "<class S>")
        } else {
            CLASS.into()
        };
        let source = format!(
            "namespace legacy {{\n{class}{more}}}\nstruct Counter {{ void put(int); }};\n\
             void use(Counter& c) {{ legacy::{used} w(c); }}\n"
        );
        let mut entries = unit_entries(&format!("o993_{name}"), &source);
        entries.retain(|(name, ..)| name.contains("deduction guide"));
        assert_eq!(entries, expected, "{name}");
    }
}
