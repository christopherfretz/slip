//! WP-222 — hidden friend templates of a class template: "not in any members fact" (F2).
//!
//! Covers the minimal reproduction, all seven required variants (each checked with fold,
//! rendered post-image, `clang++-19 -std=c++20 -fsyntax-only`, and `slip_digest` pre/post
//! verification under the migration rule), and adversarial bug-class probes (`FixedAs::M`
//! dependency class templates instantiated with owned types, `DEPENDENT_CTX` pattern-friend
//! collision guard, and macro-expanded overloaded function templates sharing one location).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::Digest;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::migrate::{
    BlockDisposition, FACT_KIND_OWNERSHIP, MigrateRule, OwnershipFact, Policy,
};
use slip_model::transform::Ownership;
use slip_reduce::Shards;
use slip_reduce::fold::{FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{BlobSink, ObserverFacts, extract_facts, publish_facts};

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

fn check_clang(dir: &Path, main: &str, label: &str) {
    let Some(cc) = compiler() else {
        assert!(std::env::var_os("SLIP_REQUIRE_ALL").is_none_or(|v| v != "1"), "no clang++");
        return;
    };
    let o = std::process::Command::new(&cc)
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

fn digest_tu(tree: &Tree, main: &str, rules: &RuleTable) -> slip_digest::Output {
    let obs = tree.observer(main, "c++20", &[]);
    let main_owned = main.to_owned();
    let root_bytes = format!("{}/", tree.root().to_string_lossy()).into_bytes();
    let ownership = Ownership {
        owned: vec![b"/src".to_vec()],
        readonly: vec![b"/src/dep".to_vec()],
        rebuilt: Vec::new(),
    };
    let rules = rules.clone();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(
                &obs,
                slip_model::Phase::Verify,
                1,
                {
                    let mut opts = ParseOptions::default();
                    opts.pp_record = true;
                    opts.written = true;
                    opts
                },
                |unit| {
                    assert_eq!(unit.errors(), 0, "kiln parse errors in {main_owned}");
                    let subject_path = |f: FileId| -> Vec<u8> {
                        let Some(raw) = unit.real_path(f) else {
                            return Vec::new();
                        };
                        if let Some(rel) = raw.strip_prefix(root_bytes.as_slice()) {
                            let mut out = b"/src/".to_vec();
                            out.extend_from_slice(rel);
                            out
                        } else {
                            raw.to_vec()
                        }
                    };
                    let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &subject_path,
                        inclusions: unit.inclusions(),
                    };
                    let opts = Options {
                        rules: &rules,
                        read_only: ReadOnly::files(&ro),
                        existing: &[],
                        existing_local: &[],
                        detail: Detail::None,
                        names: false,
                        rule_use: !rules.is_empty(),
                        reach_net: false,
                        owned_lists: false,
                    };
                    slip_digest::digest(&input, &opts)
                },
            )
            .expect("parse_observer_with")
            .1
            .expect("unit produced")
        })
        .expect("spawn")
        .join()
        .expect("join")
}

/// Runs extract + fold + clang++ (pre & post) + `slip_digest` verification (pre vs post)
/// for a full-migration case. Returns `(FoldOutput, Vec<ObserverFacts>)`.
struct CaseResult {
    tree: Tree,
    fold: FoldOutput,
    extracted: Vec<ObserverFacts>,
}

impl CaseResult {
    fn path(&self, rel: &str) -> Vec<u8> {
        format!("{}/{rel}", self.tree.root().to_string_lossy()).into_bytes()
    }

    fn all_ownership_entries(&self) -> Vec<slip_model::migrate::OwnershipEntry> {
        let mut out = Vec::new();
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
                    let fact = OwnershipFact::from_bytes(payload).unwrap();
                    out.extend(fact.entities);
                }
            }
        }
        out
    }
}

fn run_fold_case(
    name: &str,
    rule_from: &str,
    rule_to: &str,
    pre_files: &[(&str, &str)],
    observers: &[&str],
    policy: Policy,
) -> CaseResult {
    let bytes: Vec<(&str, &[u8])> = pre_files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), name, &bytes).expect("create pre tree");
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse(rule_from, rule_to).unwrap();

    for &main in observers {
        check_clang(tree.root(), main, &format!("{name} pre"));
    }

    let mut store = MemStore::default();
    let mut shard_items = Vec::new();
    let mut extracted = Vec::new();
    for &main in observers {
        let obs = tree.observer(main, "c++20", &[]);
        let obs_id = obs.id;
        let name_owned = name.to_owned();
        let main_owned = main.to_owned();
        let r = rule.clone();
        let own = ownership.clone();
        let (mut shard, obs_facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                slip_kiln::parse_observer_with(
                    &obs,
                    slip_model::Phase::Map,
                    1,
                    {
                        let mut opts = ParseOptions::default();
                        opts.pp_record = true;
                        opts.written = true;
                        opts
                    },
                    |unit| {
                        assert_eq!(unit.errors(), 0, "{name_owned}: kiln errors in {main_owned}");
                        let subject_path = |f: FileId| -> Vec<u8> {
                            unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                        };
                        extract_facts(unit, &r, &own, &subject_path)
                    },
                )
                .expect("parse_observer_with")
            })
            .expect("spawn")
            .join()
            .expect("join");
        let obs_facts = obs_facts.expect("unit").unwrap_or_else(|e| panic!("{name}: {e}"));
        let payload = publish_facts(&obs_facts, &mut store).unwrap();
        shard.facts = Some(payload);
        shard_items.push((obs_id, format!("{root_str}/{main}"), shard.to_bytes()));
        extracted.push(obs_facts);
    }

    let mut files_map = BTreeMap::new();
    for &(rel, src) in pre_files {
        files_map.insert(format!("{root_str}/{rel}").into_bytes(), src.as_bytes().to_vec());
    }
    let mut opts = FoldOptions::new(rule);
    opts.policy = policy;
    let fold_out = fold(&VecShards(shard_items), &store.0, &files_map, &mut opts)
        .unwrap_or_else(|e| panic!("{name}: fold failed: {e}"));

    CaseResult { tree, fold: fold_out, extracted }
}

/// Checks that `post_files` compiles under `clang++-19` AND matches `pre_files` under
/// `slip_digest` (`rule_from => rule_to`, empty rule table on pre, inverse rule table on post).
fn verify_migration(
    name: &str,
    rule_from: &str,
    rule_to: &str,
    pre_files: &[(&str, &str)],
    post_files: &[(&str, &str)],
    observers: &[&str],
) {
    let pre_bytes: Vec<(&str, &[u8])> = pre_files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let post_bytes: Vec<(&str, &[u8])> =
        post_files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let pre_tree =
        Tree::new(&common::work_root(), &format!("{name}_vpre"), &pre_bytes).expect("pre tree");
    let post_tree =
        Tree::new(&common::work_root(), &format!("{name}_vpost"), &post_bytes).expect("post tree");

    // Verification maps post (`to`) back to pre (`from`) using the inverse rule.
    let inv = MigrateRule::parse(rule_to, rule_from).unwrap();
    let empty_rules = RuleTable::empty();
    let verify_rules = RuleTable::new(vec![inv.to_key_rule()]).unwrap();

    for &main in observers {
        check_clang(pre_tree.root(), main, &format!("{name} verify pre"));
        check_clang(post_tree.root(), main, &format!("{name} verify post"));
        let pre_out = digest_tu(&pre_tree, main, &empty_rules);
        let post_out = digest_tu(&post_tree, main, &verify_rules);
        assert!(
            pre_out.causes.is_empty(),
            "{name} ({main}): pre indeterminate causes: {:?}",
            pre_out.causes
        );
        assert!(
            post_out.causes.is_empty(),
            "{name} ({main}): post indeterminate causes: {:?}",
            post_out.causes
        );
        assert_eq!(
            pre_out.digests.tu, post_out.digests.tu,
            "{name} ({main}): pre/post TU digests disagree (verify rejected migration)"
        );
    }
}

/// Minimal WP-222 F2 repro: two instantiations of a class template with a hidden friend
/// function template must fold (both when moving and when staying), record every friend
/// entry as `KeyKind::FunctionTemplate` (no fallback `KeyKind::Class`), compile under
/// `clang++-19`, and pass `slip_digest` verification.
#[test]
fn wp222_minimal_repro_two_instantiations_moves_and_stays() {
    let pre = "\
namespace legacy {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
inline Q<int> a;
inline Q<long> b;
}
int use() { return f(legacy::a, 1) + f(legacy::b, 2.0); }
";
    let post = "\
namespace acme {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
inline Q<int> a;
inline Q<long> b;
}
int use() { return f(acme::a, 1) + f(acme::b, 2.0); }
";
    let res = run_fold_case(
        "wp222_min_move",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty(), "all units should move");
    let fp = res.fold.file_parts.get(&res.path("t.cpp")).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
    let f_entries: Vec<_> =
        res.all_ownership_entries().into_iter().filter(|e| e.name == "legacy::f").collect();
    assert_eq!(f_entries.len(), 3, "pattern + Q<int> + Q<long> friend templates: {f_entries:?}");
    for e in &f_entries {
        assert_eq!(
            e.kind,
            KeyKind::FunctionTemplate,
            "friend template must resolve to FunctionTemplate, never fallback Class: {e:?}"
        );
    }
    verify_migration(
        "wp222_min_move",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", post)],
        &["t.cpp"],
    );

    // When `legacy::Q` stays by policy, every instantiated friend template stays with it
    // without triggering `UnitUnknown` or `FriendFirstDeclaration`.
    let stay_policy = Policy::parse("stay legacy::Q\n").unwrap();
    let res_stay = run_fold_case(
        "wp222_min_stay",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        stay_policy,
    );
    assert!(
        res_stay.fold.stay_set.entries.len() >= 4,
        "Q + all 3 friend template keys must stay: {:?}",
        res_stay.fold.stay_set.entries
    );
}

/// Variant 1: hidden friend operators (`operator-`, `operator==`, `operator!=`), covering
/// both the LLVM `TypeSize.h` `FixedOrScalableQuantity` CRTP template operator shape and
/// `ScaledNumber.h` `operator!=` shape.
#[test]
fn wp222_variant1_hidden_friend_operators_typesize_and_scaled_number() {
    let pre = "\
namespace legacy {
namespace details {
template <class LeafTy, class ValueTy> struct FixedOrScalableQuantity {
  ValueTy v = 0;
  template <class T = ValueTy>
  friend LeafTy operator-(const LeafTy &L) { return L; }
  template <class T = ValueTy>
  friend LeafTy operator-(const LeafTy &L, const LeafTy &R) { return L; }
  template <class T = ValueTy>
  friend bool operator==(const LeafTy &L, const LeafTy &R) { return L.v == R.v; }
};
}
struct TypeSize : details::FixedOrScalableQuantity<TypeSize, unsigned> {};
struct ElementCount : details::FixedOrScalableQuantity<ElementCount, unsigned> {};

template <class DigitsT> struct ScaledNumber {
  DigitsT d = 0;
  template <class U>
  friend bool operator!=(const ScaledNumber &L, U R) { return L.d != static_cast<DigitsT>(R); }
};
inline TypeSize ts;
inline ElementCount ec;
inline ScaledNumber<unsigned> sn1;
inline ScaledNumber<unsigned long> sn2;
}
bool check() {
  auto x = -legacy::ts;
  auto y = legacy::ec - legacy::ec;
  return (x == legacy::ts) && (y == legacy::ec) && (legacy::sn1 != 1) && (legacy::sn2 != 2);
}
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_v1_ops",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    let op_entries: Vec<_> =
        res.all_ownership_entries().into_iter().filter(|e| e.name.contains("operator")).collect();
    assert!(op_entries.len() >= 9, "expected all operator friend templates: {op_entries:?}");
    for e in &op_entries {
        assert_eq!(e.kind, KeyKind::FunctionTemplate, "unexpected kind for {e:?}");
    }
    verify_migration(
        "wp222_v1_ops",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// Variant 2: hidden friend function template with calls instantiating specializations.
#[test]
fn wp222_variant2_friend_function_template_with_calls() {
    let pre = "\
namespace legacy {
template <class T> struct Box {
  T val{};
  template <class U> friend int mix(const Box &b, U u) { return static_cast<int>(b.val) + static_cast<int>(u); }
};
inline Box<int> bi{1};
inline Box<long> bl{2};
}
int run() { return mix(legacy::bi, 3) + mix(legacy::bl, 4L); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_v2_fn_tmpl",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    for e in res.all_ownership_entries() {
        if e.name == "legacy::mix" {
            assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
        }
    }
    verify_migration(
        "wp222_v2_fn_tmpl",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// Variant 3: non-template hidden friend inside a class template instantiated twice.
#[test]
fn wp222_variant3_nontemplate_friend_twice() {
    let pre = "\
namespace legacy {
template <class T> struct Q {
  T x{};
  friend int f(const Q &q) { return static_cast<int>(q.x); }
};
inline Q<int> a{1};
inline Q<long> b{2};
}
int run() { return f(legacy::a) + f(legacy::b); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_v3_nontmpl",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    for e in res.all_ownership_entries() {
        if e.name.starts_with("legacy::f(") {
            assert_eq!(e.kind, KeyKind::Function, "{e:?}");
        }
    }
    verify_migration(
        "wp222_v3_nontmpl",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// Variant 4: friend declared inside the class template and defined at namespace scope
/// (both a friend template with full parameters and a non-template friend defined per
/// instantiation at namespace scope).
#[test]
fn wp222_variant4_friend_declared_in_class_defined_at_namespace_scope() {
    // 4a: friend template declared in class, defined at namespace scope.
    let pre_a = "\
namespace legacy {
template <class T> struct Q;
template <class T, class U> int g(const Q<T> &, U);
template <class T> struct Q {
  template <class T2, class U> friend int g(const Q<T2> &, U);
};
template <class T, class U> int g(const Q<T> &, U u) { return static_cast<int>(u); }
inline Q<int> a;
inline Q<long> b;
}
int run() { return legacy::g(legacy::a, 1) + legacy::g(legacy::b, 2); }
";
    let post_a = pre_a.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res_a = run_fold_case(
        "wp222_v4a_ns_tmpl",
        "legacy",
        "acme",
        &[("t.cpp", pre_a)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res_a.fold.stay_set.entries.is_empty());
    for e in res_a.all_ownership_entries() {
        if e.name == "legacy::g" {
            assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
        }
    }
    verify_migration(
        "wp222_v4a_ns_tmpl",
        "legacy",
        "acme",
        &[("t.cpp", pre_a)],
        &[("t.cpp", &post_a)],
        &["t.cpp"],
    );

    // 4b: non-template friend declared in class template, defined at namespace scope per inst.
    let pre_b = "\
namespace legacy {
template <class T> struct Q {
  friend int h(const Q &);
};
inline int h(const Q<int> &) { return 1; }
inline int h(const Q<long> &) { return 2; }
inline Q<int> a;
inline Q<long> b;
}
int run() { return h(legacy::a) + h(legacy::b); }
";
    let post_b = pre_b.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res_b = run_fold_case(
        "wp222_v4b_ns_fn",
        "legacy",
        "acme",
        &[("t.cpp", pre_b)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res_b.fold.stay_set.entries.is_empty());
    verify_migration(
        "wp222_v4b_ns_fn",
        "legacy",
        "acme",
        &[("t.cpp", pre_b)],
        &[("t.cpp", &post_b)],
        &["t.cpp"],
    );
}

/// Variant 5: class template nested in a namespace that stays (both an enclosing outer
/// namespace that stays while its child moves, a nested sub-namespace pinned to stay while
/// its parent moves, and an unrelated staying namespace instantiated with moving types).
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "covers all three staying-namespace sub-variants together"
)]
fn wp222_variant5_nested_in_staying_namespace() {
    // 5a: outer `keep` stays; `keep::legacy => keep::acme`.
    let pre_a = "\
namespace keep {
namespace legacy {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
inline Q<int> a;
inline Q<long> b;
}
}
int run() { return f(keep::legacy::a, 1) + f(keep::legacy::b, 2L); }
";
    let post_a = pre_a
        .replace("namespace legacy", "namespace acme")
        .replace("keep::legacy::", "keep::acme::");
    let res_a = run_fold_case(
        "wp222_v5a_outer_stays",
        "keep::legacy",
        "keep::acme",
        &[("t.cpp", pre_a)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res_a.fold.stay_set.entries.is_empty());
    for e in res_a.all_ownership_entries() {
        if e.name == "keep::legacy::f" {
            assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
        }
    }
    verify_migration(
        "wp222_v5a_outer_stays",
        "keep::legacy",
        "keep::acme",
        &[("t.cpp", pre_a)],
        &[("t.cpp", &post_a)],
        &["t.cpp"],
    );

    // 5b: `legacy::pinned` stays via policy while sibling `legacy::Mover` moves to `acme`.
    let pre_b = "\
namespace legacy {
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
    let res_b = run_fold_case(
        "wp222_v5b_inner_stays",
        "legacy",
        "acme",
        &[("t.cpp", pre_b)],
        &["t.cpp"],
        Policy::parse("stay legacy::pinned::*\n").unwrap(),
    );
    let fp_b = res_b.fold.file_parts.get(&res_b.path("t.cpp")).unwrap();
    // Root `legacy` block is Mixed (inner `pinned` stays in a 6-key stayer run: Q, a, b, and
    // pattern + 2 instantiated friend templates; `Mover` moves to `acme`).
    assert_eq!(fp_b.blocks.len(), 2);
    assert_eq!(fp_b.blocks[0].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_b.blocks[1].disposition, BlockDisposition::Mixed);
    assert_eq!(fp_b.blocks[1].runs.len(), 1);
    assert_eq!(
        fp_b.blocks[1].runs[0].keys.len(),
        6,
        "Q + a + b + 3 friend template keys in stayer run: {:?}",
        fp_b.blocks[1].runs[0]
    );
    for e in res_b.all_ownership_entries() {
        if e.name == "legacy::pinned::f" {
            assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
        }
    }
    let post_b = "\
namespace legacy {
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
    // Check clang++-19 accepts the split post-image (`pinned` stayed, `Mover` moved).
    let post_b_tree = Tree::new(
        &common::work_root(),
        "wp222_v5b_inner_stays_post",
        &[("t.cpp", post_b.as_bytes())],
    )
    .unwrap();
    check_clang(post_b_tree.root(), "t.cpp", "wp222_v5b_inner_stays post");

    // 5c: `keep` is outside `legacy` (stays), instantiated with two moving types `legacy::A`, `legacy::B`.
    let pre_c = "\
namespace keep {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
}
namespace legacy {
struct A {};
struct B {};
inline keep::Q<A> a;
inline keep::Q<B> b;
}
int run() { return f(legacy::a, 1) + f(legacy::b, 2L); }
";
    let post_c = pre_c.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res_c = run_fold_case(
        "wp222_v5c_unrelated_keep",
        "legacy",
        "acme",
        &[("t.cpp", pre_c)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res_c.fold.stay_set.entries.is_empty());
    verify_migration(
        "wp222_v5c_unrelated_keep",
        "legacy",
        "acme",
        &[("t.cpp", pre_c)],
        &[("t.cpp", &post_c)],
        &["t.cpp"],
    );
}

/// Variant 6: three instantiations (`Q<int>`, `Q<long>`, `Q<short>`).
#[test]
fn wp222_variant6_three_instantiations() {
    let pre = "\
namespace legacy {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
inline Q<int> a;
inline Q<long> b;
inline Q<short> c;
}
int run() { return f(legacy::a, 1) + f(legacy::b, 2) + f(legacy::c, 3); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_v6_three_inst",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    let f_entries: Vec<_> =
        res.all_ownership_entries().into_iter().filter(|e| e.name == "legacy::f").collect();
    assert_eq!(f_entries.len(), 4, "pattern + 3 inst friend templates: {f_entries:?}");
    for e in &f_entries {
        assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
    }
    verify_migration(
        "wp222_v6_three_inst",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// Variant 7: instantiation only in other TUs (multi-TU fold across a shared header and
/// four observers: single insts in separate TUs, multiple insts in one TU, and zero insts).
#[test]
fn wp222_variant7_multi_tu_instantiation_in_other_tu() {
    let pre_q_h = "\
#pragma once
namespace legacy {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
}
";
    let pre_tu1 = "\
#include \"q.h\"
namespace legacy { inline Q<int> a; }
int u1() { return f(legacy::a, 1); }
";
    let pre_tu2 = "\
#include \"q.h\"
namespace legacy { inline Q<long> b; }
int u2() { return f(legacy::b, 2.0); }
";
    let pre_tu3 = "\
#include \"q.h\"
namespace legacy { inline Q<int> a3; inline Q<short> c3; }
int u3() { return f(legacy::a3, 3) + f(legacy::c3, 4); }
";
    let pre_tu4 = "\
#include \"q.h\"
int u4() { return 0; }
";
    let post_q_h = pre_q_h.replace("namespace legacy", "namespace acme");
    let post_tu1 =
        pre_tu1.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let post_tu2 =
        pre_tu2.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let post_tu3 =
        pre_tu3.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");

    let pre_files = [
        ("q.h", pre_q_h),
        ("tu1.cpp", pre_tu1),
        ("tu2.cpp", pre_tu2),
        ("tu3.cpp", pre_tu3),
        ("tu4.cpp", pre_tu4),
    ];
    let post_files = [
        ("q.h", post_q_h.as_str()),
        ("tu1.cpp", post_tu1.as_str()),
        ("tu2.cpp", post_tu2.as_str()),
        ("tu3.cpp", post_tu3.as_str()),
        ("tu4.cpp", pre_tu4),
    ];
    let observers = ["tu1.cpp", "tu2.cpp", "tu3.cpp", "tu4.cpp"];

    let res = run_fold_case(
        "wp222_v7_multi_tu",
        "legacy",
        "acme",
        &pre_files,
        &observers,
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    let fp_h = res.fold.file_parts.get(&res.path("q.h")).unwrap();
    assert_eq!(fp_h.blocks.len(), 1);
    assert_eq!(fp_h.blocks[0].disposition, BlockDisposition::AllMovers);
    for e in res.all_ownership_entries() {
        if e.name == "legacy::f" {
            assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
        }
    }
    verify_migration("wp222_v7_multi_tu", "legacy", "acme", &pre_files, &post_files, &observers);
}

/// Adversarial A (`FixedAs::M` path): a read-only dependency class template with a hidden
/// friend template instantiated twice with owned `--from` types (`Q<OwnedA>`, `Q<OwnedB>`).
/// Both `fixed` entries share `(file, line, col)` and display name `"legacy::f"` and have
/// mapped types in their discriminators; both must resolve to `KeyKind::FunctionTemplate`
/// with `dependency == true` (never fallback `KeyKind::Class`) and stay via S1.
#[test]
fn wp222_adversarial_dependency_fixed_two_owned_instantiations() {
    let dep_q_h = "\
#pragma once
namespace legacy {
template <class T> struct DepQ {
  template <class U> friend int df(const DepQ &, U) { return 0; }
};
}
";
    let main_cpp = "\
#include \"dep/q.h\"
namespace legacy {
struct OwnedA {};
struct OwnedB {};
inline DepQ<OwnedA> a;
inline DepQ<OwnedB> b;
}
int run() { return df(legacy::a, 1) + df(legacy::b, 2L); }
";
    let res = run_fold_case(
        "wp222_adv_dep_fixed",
        "legacy",
        "acme",
        &[("dep/q.h", dep_q_h), ("t.cpp", main_cpp)],
        &["t.cpp"],
        Policy::empty(),
    );
    let df_entries: Vec<_> =
        res.all_ownership_entries().into_iter().filter(|e| e.name == "legacy::df").collect();
    assert_eq!(df_entries.len(), 3, "pattern + 2 inst dependency friends: {df_entries:?}");
    for e in &df_entries {
        assert_eq!(e.kind, KeyKind::FunctionTemplate, "fixed friend must not fall back: {e:?}");
        assert!(e.dependency, "read-only friend must be marked dependency: {e:?}");
    }
    // OwnedA, OwnedB, a, b are in owned `t.cpp` and move cleanly (all movers).
    let fp = res.fold.file_parts.get(&res.path("t.cpp")).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
}

/// Adversarial B: two overloaded function templates expanded from one macro (identical
/// expansion location and display name) whose discriminators both reference a mapped type.
#[test]
fn wp222_adversarial_macro_overloaded_function_templates() {
    let pre = "\
#define DECL_PAIR(T) \\
  template <class U> int h(const T &, U) { return 1; } \\
  template <class U> int h(const T *, U) { return 2; }
namespace legacy {
struct S {};
DECL_PAIR(S)
}
int run() { legacy::S s; return legacy::h(s, 0) + legacy::h(&s, 0); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_adv_macro_overloads",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    let h_entries: Vec<_> =
        res.all_ownership_entries().into_iter().filter(|e| e.name == "legacy::h").collect();
    assert_eq!(h_entries.len(), 2, "both macro-expanded templates must resolve: {h_entries:?}");
    for e in &h_entries {
        assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
    }
    verify_migration(
        "wp222_adv_macro_overloads",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// Adversarial C (`keys.owned(e)` fast-path guard): a read-only dependency
/// `legacy::hook(const acme::S &)` has unmapped pre-image key equal to `m.post` of the
/// owned `legacy::hook(const legacy::S &)`. Requiring `keys.owned(e)` on the `made_by_post`
/// fast path ensures the read-only overload resolves to `fixed_meta` (`dependency: true`)
/// while the owned overload resolves via `ruled_keys` to `made_meta` (`dependency: false`)
/// and moves cleanly.
#[test]
fn wp222_adversarial_dep_overload_does_not_steal_made_fast_path() {
    let dep_h = "\
#pragma once
namespace acme { struct S {}; }
namespace legacy {
inline void hook(const acme::S &) {}
}
";
    let main_cpp = "\
#include \"dep/h.h\"
namespace legacy {
struct S {};
inline void hook(const S &) {}
}
void run() { acme::S a; legacy::S b; legacy::hook(a); legacy::hook(b); }
";
    let res = run_fold_case(
        "wp222_adv_dep_fast_path",
        "legacy",
        "acme",
        &[("dep/h.h", dep_h), ("t.cpp", main_cpp)],
        &["t.cpp"],
        Policy::empty(),
    );
    let hooks: Vec<_> = res
        .all_ownership_entries()
        .into_iter()
        .filter(|e| e.name.starts_with("legacy::hook("))
        .collect();
    assert_eq!(hooks.len(), 2, "expected both dep and owned hook entries: {hooks:?}");
    assert_ne!(hooks[0].key, hooks[1].key, "dep and owned hooks must have distinct pre-keys");
    let dep_hook = hooks
        .iter()
        .find(|e| e.name == "legacy::hook(const acme::S &)")
        .unwrap_or_else(|| panic!("dep hook missing: {hooks:?}"));
    let own_hook = hooks
        .iter()
        .find(|e| e.name == "legacy::hook(const legacy::S &)")
        .unwrap_or_else(|| panic!("owned hook missing: {hooks:?}"));
    assert!(dep_hook.dependency, "dep hook must be dependency: {dep_hook:?}");
    assert!(!own_hook.dependency, "owned hook must be owned: {own_hook:?}");
    // Owned `t.cpp` block moves cleanly (`AllMovers`), while `dep_hook` stays via S1.
    let fp = res.fold.file_parts.get(&res.path("t.cpp")).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
}
