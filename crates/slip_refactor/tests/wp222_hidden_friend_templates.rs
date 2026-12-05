//! WP-222 — hidden friend templates of a class template: "not in any members fact" (F2)
//! and FR1 direct `entity: DeclId` ownership resolution.
//!
//! Covers:
//! - Minimal reproduction (move + stay)
//! - All seven required variants (each checked with the ownership oracle, fold,
//!   `clang++-19 -std=c++20 -fsyntax-only`, and `slip_digest` pre/post verification)
//! - FR1 F2 named extract error (`unit_unknown: ownership_unkeyed`) for unkeyed `made`
//!   and `fixed` (`FixedAs::M`) entities
//! - FR1 F3 rendered post-image verification (M1/M3/R7 renderer driven directly by
//!   `FoldOutput`, verified through `clang++-19` and `slip_digest` for both all-movers
//!   and Variant 5b split migration)
//! - Adversarial and bug-class variants (dependency `FixedAs::M` ×2 owned insts,
//!   macro-expanded overloads, read-only overload vs owned overload, hidden friend classes
//!   & class templates, same-line/same-name `Made` + `Fixed` overloads, anonymous union
//!   `IndirectField` members, explicit class specializations with hidden friend templates,
//!   and variadic class templates with deduction guides).

mod common;
mod wp222_oracle;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use slip_digest::{Detail, Options, ReadOnly, ReadOnlyFiles};
use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::Digest;
use slip_model::keys::{KeyKind, RuleTable};
use slip_model::migrate::{
    BlockDecision, BlockDisposition, FACT_KIND_OWNERSHIP, MigrateRule, OwnershipEntry,
    OwnershipFact, Policy,
};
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

fn compiler() -> PathBuf {
    if let Some(path) = std::env::var_os("PATH") {
        for name in ["clang++-19", "clang++"] {
            for d in std::env::split_paths(&path) {
                let p = d.join(name);
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    panic!("clang++-19 (or clang++) is required on PATH (checked by `cargo xtask ci` preflight)");
}

fn check_clang(dir: &Path, main: &str, label: &str) {
    let cc = compiler();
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
                        existing_openings: &[],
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

/// Ownership oracle (WP-222 FR1; binding check from review 222b N1): see
/// `wp222_oracle`.
fn assert_ownership_oracle(
    label: &str,
    unit: &slip_kiln::Unit<'_>,
    input: &slip_digest::Input<'_>,
    ro: &ReadOnlyFiles,
    digest_out: &slip_digest::Output,
    facts: &ObserverFacts,
) {
    wp222_oracle::assert_clean(label, &wp222_oracle::check(unit, input, ro, digest_out, facts));
}

struct CaseResult {
    tree: Tree,
    _scratch: case_scratch::Scratch,
    fold: FoldOutput,
    extracted: Vec<ObserverFacts>,
}

impl CaseResult {
    fn path(&self, rel: &str) -> Vec<u8> {
        format!("{}/{rel}", self.tree.root().to_string_lossy()).into_bytes()
    }

    fn all_ownership_entries(&self) -> Vec<OwnershipEntry> {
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

    fn key_named(&self, name: &str) -> Digest {
        self.all_ownership_entries()
            .into_iter()
            .find(|e| e.name == name)
            .unwrap_or_else(|| panic!("no ownership entry named {name}"))
            .key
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
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, name, &bytes).expect("create pre tree");
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: if pre_files.iter().any(|(p, _)| p.starts_with("gen/")) {
            vec![format!("{root_str}/gen").into_bytes()]
        } else {
            Vec::new()
        },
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
                        let ro = ReadOnlyFiles::new(Some(&own), unit.sm(), &subject_path);
                        let input = slip_digest::Input {
                            ast: unit.ast(),
                            sm: unit.sm(),
                            subject_path: &subject_path,
                            inclusions: unit.inclusions(),
                        };
                        let rules = RuleTable::new(vec![r.to_key_rule()]).unwrap();
                        let d_out = slip_digest::digest(&input, &digest_options(&rules, &ro));
                        let facts =
                            extract_facts_from_digest(unit, &d_out, &r, &own, &subject_path)?;
                        assert_ownership_oracle(
                            &format!("{name_owned} ({main_owned})"),
                            unit,
                            &input,
                            &ro,
                            &d_out,
                            &facts,
                        );
                        Ok::<_, String>(facts)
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
    // `Wired`: this harness renders the M3 stayer-run wraps from the fold's runs
    // (`render_from_fold`), so it reads the fold as a renderer with wraps does
    // (WP-252: under `Unwired` every `Mixed` root refuses and keeps no runs).
    let mut opts = FoldOptions::new(rule, ownership, Wraps::Wired, Derived::Unwired);
    opts.policy = policy;
    let fold_out = fold(&VecShards(shard_items), &store.0, &files_map, &mut opts)
        .unwrap_or_else(|e| panic!("{name}: fold failed: {e}"));

    CaseResult { tree, _scratch: tree_parent, fold: fold_out, extracted }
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
    let pre_tree_parent =
        case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let pre_tree =
        Tree::new(&pre_tree_parent, &format!("{name}_vpre"), &pre_bytes).expect("pre tree");
    let post_tree_parent =
        case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let post_tree =
        Tree::new(&post_tree_parent, &format!("{name}_vpost"), &post_bytes).expect("post tree");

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

/// First occurrence of `word` in `hay` as a whole identifier not preceded by `::`.
fn find_root_word(hay: &[u8], word: &[u8]) -> Option<usize> {
    (0..hay.len().saturating_sub(word.len() - 1)).find(|&i| {
        &hay[i..i + word.len()] == word
            && (i == 0
                || !(hay[i - 1].is_ascii_alphanumeric() || matches!(hay[i - 1], b'_' | b':')))
            && hay.get(i + word.len()).is_none_or(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
    })
}

/// Reference M1/M3/R7 renderer driven directly by `FoldOutput` (`FileBasisPart::blocks`,
/// `disposition`, `runs`, `stay_set`): renames moving root openings (`legacy` -> `acme`),
/// wraps each `StayerRun` of a `Mixed` block by closing and reopening its opening chain
/// under `legacy` then `acme`, and requalifies `(byte_offset, byte_len, entity_name)` use
/// sites according to whether `FoldOutput::stay_set` kept or moved that entity.
fn render_from_fold(
    res: &CaseResult,
    rel: &str,
    pre: &str,
    use_sites: &[(usize, usize, &str)],
) -> String {
    let fp = res.fold.file_parts.get(&res.path(rel)).expect("file basis part");
    let bytes = pre.as_bytes();
    let blocks = &fp.blocks;
    let contains = |o: &BlockDecision, c: &BlockDecision| {
        o.open_offset != c.open_offset && o.body_lo <= c.open_offset && c.close_offset <= o.body_hi
    };
    let header = |b: &BlockDecision| bytes[b.open_offset as usize..b.body_lo as usize].to_vec();
    let mut edits: Vec<(usize, usize, Vec<u8>, u8)> = Vec::new();
    for b in blocks {
        assert!(
            b.refusals.is_empty(),
            "{rel}@{}: unexpected refusal {:?}",
            b.open_offset,
            b.refusals
        );
        let is_root = !blocks.iter().any(|o| contains(o, b));
        if is_root && b.disposition != BlockDisposition::AllStayers {
            let h = header(b);
            if let Some(i) = find_root_word(&h, b"legacy") {
                edits.push((b.open_offset as usize + i, 6, b"acme".to_vec(), 0));
            }
        }
        if b.disposition == BlockDisposition::Mixed {
            let mut chain: Vec<&BlockDecision> = blocks.iter().filter(|o| contains(o, b)).collect();
            chain.sort_by_key(|o| o.open_offset);
            chain.push(b);
            let wrap = |root: &[u8]| {
                let mut s = b"\n".to_vec();
                for _ in &chain {
                    s.extend_from_slice(b"} ");
                }
                for (ix, o) in chain.iter().enumerate() {
                    let mut h = header(o);
                    if ix == 0
                        && let Some(i) = find_root_word(&h, b"legacy")
                    {
                        h.splice(i..i + 6, root.iter().copied());
                    }
                    s.extend_from_slice(&h);
                    s.push(b' ');
                }
                s.push(b'\n');
                s
            };
            for r in &b.runs {
                edits.push((r.lo as usize, 0, wrap(b"legacy"), 1));
                edits.push((r.hi as usize, 0, wrap(b"acme"), 2));
            }
        }
    }
    let stayed = |entity_name: &str| {
        let k = res.key_named(entity_name);
        res.fold.stay_set.entries.iter().any(|e| e.key == k)
    };
    for &(lo, len, entity_name) in use_sites {
        if !stayed(entity_name) {
            let orig = &pre[lo..lo + len];
            let rewritten = orig.replacen("legacy::", "acme::", 1);
            edits.push((lo, len, rewritten.into_bytes(), 3));
        }
    }
    edits.sort_by_key(|&(pos, _, _, ord)| (pos, ord));
    let mut out = Vec::with_capacity(bytes.len() + 128);
    let mut cur = 0usize;
    for (pos, del, ins, _) in edits {
        assert!(pos >= cur, "overlapping render edits at {pos} < {cur}");
        out.extend_from_slice(&bytes[cur..pos]);
        out.extend_from_slice(&ins);
        cur = pos + del;
    }
    out.extend_from_slice(&bytes[cur..]);
    String::from_utf8(out).expect("utf-8 rendered post-image")
}

/// Minimal WP-222 F2 repro: two instantiations of a class template with a hidden friend
/// function template must fold (both when moving and when staying), pass the ownership
/// oracle, record every friend entry as `KeyKind::FunctionTemplate`, compile under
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

    // Render post-image directly from `FoldOutput` (M1 + R7) and verify with clang-19 & slip_digest.
    let use_a = pre.find("legacy::a").unwrap();
    let use_b = pre.find("legacy::b").unwrap();
    let rendered = render_from_fold(
        &res,
        "t.cpp",
        pre,
        &[(use_a, "legacy::a".len(), "legacy::a"), (use_b, "legacy::b".len(), "legacy::b")],
    );
    assert!(rendered.contains("namespace acme {"), "M1 must rename opening:\n{rendered}");
    verify_migration(
        "wp222_min_move_rendered",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &rendered)],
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

/// FR1 F2: any `made` or `fixed` (`FixedAs::M`) entry whose carried `entity: DeclId` has
/// no pre-image key (`keys.key(e)` returns `Err`) MUST fail extract closed with the named
/// error `unit_unknown: ownership_unkeyed` naming the entity and its location — never a
/// phantom `(post, KeyKind::Class)` unit and never a phantom `dependency=true` row.
#[test]
fn wp222_fr1_f2_unkeyed_made_and_fixed_fail_closed() {
    let dep_h = "#pragma once\nnamespace legacy { struct Dep {}; }\n";
    let main_cpp = "\
#include \"dep/d.h\"
namespace legacy {
struct Owned {};
static_assert(true);
void fn(int p) { (void)p; Dep d; Owned o; (void)d; (void)o; }
}
";
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(
        &tree_parent,
        "wp222_fr1_f2_unkeyed",
        &[("dep/d.h", dep_h.as_bytes()), ("t.cpp", main_cpp.as_bytes())],
    )
    .unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: Vec::new(),
    };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let obs = tree.observer("t.cpp", "c++20", &[]);

    let (made_err, fixed_err) = std::thread::Builder::new()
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
                    assert_eq!(unit.errors(), 0);
                    let sp = |f: FileId| -> Vec<u8> {
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
                    let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &sp);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
                    let d_out = slip_digest::digest(&input, &digest_options(&rules, &ro));

                    // Pick a real non-unit declaration (`ParmVar`) and a content-keyed
                    // declaration (`StaticAssert`) from this AST.
                    let parm_decl = unit
                        .ast()
                        .decls
                        .ids()
                        .find(|&d| unit.ast().decls.get(d).kind() == DeclKind::ParmVar)
                        .expect("ParmVar in AST");
                    let sa_decl = unit
                        .ast()
                        .decls
                        .ids()
                        .find(|&d| unit.ast().decls.get(d).kind() == DeclKind::StaticAssert)
                        .expect("StaticAssert in AST");

                    // 1. Corrupt a `made` entry's entity to `ParmVar` (`NoKey::NotAUnit`).
                    let mut d_made = d_out.clone();
                    assert!(!d_made.made.is_empty());
                    d_made.made[0].entity = parm_decl;
                    let made_err = extract_facts_from_digest(unit, &d_made, &rule, &ownership, &sp)
                        .expect_err("unkeyed made entity must fail extract closed");

                    // 2. Corrupt a `FixedAs::M` entry's entity to `StaticAssert` (`NoKey::ContentKeyed`).
                    let mut d_fixed = d_out;
                    let fm = d_fixed
                        .fixed
                        .iter_mut()
                        .find(|f| f.as_ == slip_digest::FixedAs::M)
                        .expect("FixedAs::M entry for legacy::Dep");
                    fm.entity = sa_decl;
                    let fixed_err =
                        extract_facts_from_digest(unit, &d_fixed, &rule, &ownership, &sp)
                            .expect_err("unkeyed fixed entity must fail extract closed");

                    (made_err, fixed_err)
                },
            )
            .expect("parse")
            .1
            .expect("unit")
        })
        .unwrap()
        .join()
        .unwrap();

    assert!(
        made_err.starts_with("unit_unknown: ownership_unkeyed: made entity ")
            && made_err.contains("NotAUnit"),
        "unexpected made error: {made_err}"
    );
    assert!(
        fixed_err.starts_with("unit_unknown: ownership_unkeyed: fixed entity ")
            && fixed_err.contains("ContentKeyed"),
        "unexpected fixed error: {fixed_err}"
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

/// Variant 5: class template nested in a namespace that stays (5a outer stays, 5b inner
/// stays via policy with rendered M1/M3/R7 split post-image verified through `clang++-19`
/// AND `slip_digest`, and 5c unrelated staying namespace instantiated with moving types).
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
    // Renders the split post-image directly from `FoldOutput` (M1 + M3 stayer-run wrap +
    // R7 use-site requalification) and verifies BOTH clang-19 AND `slip_digest` TU equality!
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
    let use_mover = pre_b.find("legacy::Mover").unwrap();
    let use_pinned_a = pre_b.find("legacy::pinned::a").unwrap();
    let use_pinned_b = pre_b.find("legacy::pinned::b").unwrap();
    let rendered_b = render_from_fold(
        &res_b,
        "t.cpp",
        pre_b,
        &[
            (use_mover, "legacy::Mover".len(), "legacy::Mover"),
            (use_pinned_a, "legacy::pinned::a".len(), "legacy::pinned::a"),
            (use_pinned_b, "legacy::pinned::b".len(), "legacy::pinned::b"),
        ],
    );
    assert!(rendered_b.contains("acme::Mover"), "Mover must requalify:\n{rendered_b}");
    assert!(rendered_b.contains("legacy::pinned::a"), "pinned::a must stay:\n{rendered_b}");
    verify_migration(
        "wp222_v5b_inner_stays_rendered",
        "legacy",
        "acme",
        &[("t.cpp", pre_b)],
        &[("t.cpp", &rendered_b)],
        &["t.cpp"],
    );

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
/// friend template instantiated twice with owned `--from` types (`DepQ<OwnedA>`, `DepQ<OwnedB>`).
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
    let fp = res.fold.file_parts.get(&res.path("t.cpp")).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
}

/// Adversarial B: two overloaded function templates expanded from one macro (same line &
/// same display name) whose discriminators both reference a mapped type.
#[test]
fn wp222_adversarial_macro_overloaded_function_templates() {
    let pre = "\
#define DECL_PAIR(T) template <class U> int h(const T &, U) { return 1; } template <class U> int h(const T *, U) { return 2; }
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

/// Adversarial C: read-only dependency `legacy::hook(const acme::S &)` whose unmapped key
/// equals `m.post` of owned `legacy::hook(const legacy::S &)`.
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
    let fp = res.fold.file_parts.get(&res.path("t.cpp")).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
}

// ---------------------------------------------------------------------------
// FR1 Own bug-class variants (entity identity across made/fixed/specs/guides)

/// FR1 Own Variant 1: hidden friend class and hidden friend class template inside a class
/// template instantiated twice.
#[test]
fn wp222_fr1_own_friend_class_and_class_template_in_class_template() {
    let pre = "\
namespace legacy {
template <class T> struct Box {
  friend struct HiddenPeer;
  template <class U> friend struct HiddenPeerTmpl;
  template <class U> friend int inspect(const Box &, U) { return 0; }
};
struct HiddenPeer {};
template <class U> struct HiddenPeerTmpl {};
inline Box<int> a;
inline Box<long> b;
inline HiddenPeer p;
inline HiddenPeerTmpl<int> pt;
}
int run() { return inspect(legacy::a, 1) + inspect(legacy::b, 2L); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_fr1_friend_cls",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    verify_migration(
        "wp222_fr1_friend_cls",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// FR1 Own Variant 2: same-line same-name overloaded function templates in owned code
/// alongside a read-only dependency function template of the exact same display name
/// (`FixedAs::M` and multiple `Made` entries sharing display name `"legacy::ov"`).
#[test]
fn wp222_fr1_own_same_line_same_name_made_and_fixed() {
    let dep_h = "\
#pragma once
namespace legacy {
struct DepTag {};
template <class U> int ov(DepTag, U) { return 0; }
}
";
    let main_cpp = "\
#include \"dep/d.h\"
namespace legacy {
struct OwnA {}; struct OwnB {};
template <class U> int ov(OwnA, U) { return 1; } template <class U> int ov(OwnB, U) { return 2; }
}
int run() { return legacy::ov(legacy::DepTag{}, 0) + legacy::ov(legacy::OwnA{}, 1) + legacy::ov(legacy::OwnB{}, 2); }
";
    let res = run_fold_case(
        "wp222_fr1_same_line_mf",
        "legacy",
        "acme",
        &[("dep/d.h", dep_h), ("t.cpp", main_cpp)],
        &["t.cpp"],
        Policy::empty(),
    );
    let ovs: Vec<_> =
        res.all_ownership_entries().into_iter().filter(|e| e.name == "legacy::ov").collect();
    assert_eq!(ovs.len(), 3, "1 fixed + 2 made ov templates must all resolve distinctly: {ovs:?}");
    assert_eq!(ovs.iter().filter(|e| e.dependency).count(), 1);
    assert_eq!(ovs.iter().filter(|e| !e.dependency).count(), 2);
    for e in &ovs {
        assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
    }
    let fp = res.fold.file_parts.get(&res.path("t.cpp")).unwrap();
    assert_eq!(fp.blocks.len(), 1);
    assert_eq!(fp.blocks[0].disposition, BlockDisposition::AllMovers);
}

/// FR1 Own Variant 3: namespace-scope anonymous union (`IndirectField` members with
/// `is_unit == false`, `unit == Some(union_key)`) and unnamed enum alongside hidden friend
/// templates instantiated twice.
#[test]
fn wp222_fr1_own_anonymous_union_and_unnamed_enum() {
    let pre = "\
namespace legacy {
static union { int au_i; long au_l; };
enum { E_ZERO = 0, E_ONE = 1 };
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return E_ONE; }
};
inline Q<int> a;
inline Q<long> b;
}
int run() { legacy::au_i = 1; return legacy::au_i + legacy::E_ZERO + f(legacy::a, 1) + f(legacy::b, 2L); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_fr1_anon_union",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    verify_migration(
        "wp222_fr1_anon_union",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// FR1 Own Variant 4: explicit class template specialization defining its own hidden friend
/// template of the same name alongside two implicit instantiations of the primary template.
#[test]
fn wp222_fr1_own_explicit_spec_and_implicit_inst_friend_templates() {
    let pre = "\
namespace legacy {
struct Tag {};
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 1; }
};
template <> struct Q<Tag> {
  template <class U> friend int f(const Q &, U) { return 2; }
};
inline Q<int> a;
inline Q<long> b;
inline Q<Tag> c;
}
int run() { return f(legacy::a, 1) + f(legacy::b, 2L) + f(legacy::c, 3); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_fr1_expl_spec",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    let fs: Vec<_> =
        res.all_ownership_entries().into_iter().filter(|e| e.name == "legacy::f").collect();
    assert_eq!(fs.len(), 4, "pattern + Q<int> + Q<long> + Q<Tag> friend templates: {fs:?}");
    for e in &fs {
        assert_eq!(e.kind, KeyKind::FunctionTemplate, "{e:?}");
    }
    verify_migration(
        "wp222_fr1_expl_spec",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// FR1 Own Variant 5: variadic class template with written deduction guide and hidden
/// friend template instantiated across three distinct parameter packs.
#[test]
fn wp222_fr1_own_variadic_and_deduction_guide_friend_template() {
    let pre = "\
namespace legacy {
struct S {};
template <class... Ts> struct Pack {
  Pack(Ts...) {}
  template <class U> friend int score(const Pack &, U) { return static_cast<int>(sizeof...(Ts)); }
};
template <class... Ts> Pack(Ts...) -> Pack<Ts...>;
inline Pack p1(1);
inline Pack p2(1, 2L);
inline Pack p3(S{}, S{});
}
int run() { return score(legacy::p1, 0) + score(legacy::p2, 0) + score(legacy::p3, 0); }
";
    let post = pre.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
    let res = run_fold_case(
        "wp222_fr1_variadic",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    assert!(res.fold.stay_set.entries.is_empty());
    verify_migration(
        "wp222_fr1_variadic",
        "legacy",
        "acme",
        &[("t.cpp", pre)],
        &[("t.cpp", &post)],
        &["t.cpp"],
    );
}

/// Review 222b N2: a `made` entry with `post: None` (its dependency-view key could not
/// be formed, past `DEPTH_LIMIT`). Main's `collect` skipped such an entry silently
/// (`let Some(list_key) = m.post else { continue }`); FR1 resolves it through its
/// entity, so it is recorded exactly as with `post` present. The shape is the one
/// `slip_digest`'s depth-limit seam pins (`own_lists::tests::
/// made_without_post_and_fixed_unkeyable_on_depth_abort`: `lists` keeps the entry with
/// `post: None` and every other field set); that seam is private to `slip_digest`, so
/// the entry is given that shape here.
#[test]
fn wp222_n2_made_post_none_past_depth_limit_resolves_by_entity() {
    let opens_inc = "namespace legacy {\ninline int opens_fn() { return 2; }\n}\n";
    let main_cpp = "#include \"gen/opens.inc\"\nnamespace legacy {\ntemplate <class T> struct Q {\n  template <class U> friend int f(const Q &, U) { return 0; }\n};\ninline Q<int> a;\ninline Q<long> b;\nstruct Plain {};\n}\n";
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(
        &tree_parent,
        "wp222_n2_post_none",
        &[("gen/opens.inc", opens_inc.as_bytes()), ("t.cpp", main_cpp.as_bytes())],
    )
    .unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: vec![format!("{root_str}/gen").into_bytes()],
    };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let obs = tree.observer("t.cpp", "c++20", &[]);

    let (with_post, without_post, made_names) = std::thread::Builder::new()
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
                    assert_eq!(unit.errors(), 0);
                    let sp = |f: FileId| -> Vec<u8> {
                        unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                    };
                    let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &sp);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &sp,
                        inclusions: unit.inclusions(),
                    };
                    let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
                    let d_out = slip_digest::digest(&input, &digest_options(&rules, &ro));
                    assert!(d_out.made.len() >= 3, "made: {:#?}", d_out.made);
                    assert!(d_out.made.iter().all(|m| m.post.is_some()));
                    let with_post = extract_facts_from_digest(unit, &d_out, &rule, &ownership, &sp)
                        .expect("extract with post");

                    let mut d_none = d_out.clone();
                    for m in &mut d_none.made {
                        m.post = None;
                    }
                    let without_post =
                        extract_facts_from_digest(unit, &d_none, &rule, &ownership, &sp)
                            .expect("a made entry with post: None resolves, never unkeyed");
                    let label = "wp222_n2 (post: None)";
                    assert_ownership_oracle(label, unit, &input, &ro, &d_none, &without_post);
                    let made_names: Vec<String> =
                        d_out.made.iter().map(|m| m.name.clone()).collect();
                    (with_post, without_post, made_names)
                },
            )
            .expect("parse")
            .1
            .expect("unit")
        })
        .unwrap()
        .join()
        .unwrap();

    let entries = |facts: &ObserverFacts| -> Vec<OwnershipEntry> {
        let mut out = Vec::new();
        for (blob, _) in facts.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                let fact = OwnershipFact::from_bytes(pl).unwrap();
                out.extend(fact.entities);
                out.extend(fact.local);
            }
        }
        out
    };
    let (a, b) = (entries(&with_post), entries(&without_post));
    assert_eq!(a, b, "post: None must not change the ownership facts");
    for n in &made_names {
        let expect_rebuilt_opening = n == "legacy::opens_fn()";
        assert!(
            b.iter().any(|e| &e.name == n
                && !e.dependency
                && e.rebuilt_opening == expect_rebuilt_opening),
            "made entry {n} not recorded with dependency=false, rebuilt_opening={expect_rebuilt_opening}: {b:#?}"
        );
    }
}

// Merge round with WP-193 (bug class "the merge drops one side's recording"): main's
// SF-D1 records an owned namespace-scope unit that is in neither `made` nor `fixed`
// (a namespace alias, a using-declaration, a function of C language linkage) under
// its name; this branch resolves `made`/`fixed` entries through their entity. Each
// variant has both kinds in one translation unit and checks both are recorded.

const MERGE_DEP: &str = "#pragma once\nnamespace dep_ns { inline int g() { return 0; } }\n";
const MERGE_PRE: &str = "\
#include \"dep/d.h\"
namespace legacy {
template <class T> struct Q {
  template <class U> friend int f(const Q &, U) { return 0; }
};
inline Q<int> a;
inline Q<long> b;
namespace L0 = ::dep_ns;
using ::dep_ns::g;
extern \"C\" { inline int cf0() { return 0; } }
}
";

fn owned_entry<'a>(entries: &'a [OwnershipEntry], name: &str) -> &'a OwnershipEntry {
    let found: Vec<&OwnershipEntry> = entries.iter().filter(|e| e.name == name).collect();
    assert_eq!(found.len(), 1, "one ownership entry named {name}: {entries:#?}");
    assert!(!found[0].dependency, "{name} is owned: {:?}", found[0]);
    found[0]
}

/// Variant 1: plain units (SF-D1) beside hidden friend templates (made, resolved by
/// entity) in one opening: all recorded, owned, and the oracle's binding check holds.
#[test]
fn wp222_merge_v1_plain_units_beside_hidden_friend_templates_all_recorded() {
    let res = run_fold_case(
        "wp222_merge_v1",
        "legacy",
        "acme",
        &[("dep/d.h", MERGE_DEP), ("t.cpp", MERGE_PRE)],
        &["t.cpp"],
        Policy::empty(),
    );
    let entries = res.all_ownership_entries();
    for name in ["legacy::L0", "legacy::g", "legacy::cf0()", "legacy::Q"] {
        owned_entry(&entries, name);
    }
    let f: Vec<_> = entries.iter().filter(|e| e.name == "legacy::f").collect();
    assert_eq!(f.len(), 3, "pattern + Q<int> + Q<long> friend templates: {f:?}");
    assert!(res.fold.stay_set.entries.is_empty(), "all units move: {:?}", res.fold.stay_set);
}

/// Variant 2: each plain unit pinned by `stay` (SF-D1's purpose: the resolver finds
/// `stay <pin>`), with the hidden friend templates of the same opening: the fold
/// accepts the policy (no `PolicyNamesNothing`) and keeps exactly the pinned unit.
#[test]
fn wp222_merge_v2_plain_unit_pinned_by_stay_beside_hidden_friend_templates() {
    for (t, pin) in [("alias", "legacy::L0"), ("using", "legacy::g"), ("extern-c", "legacy::cf0()")]
    {
        let name = format!("wp222_merge_v2_{t}");
        let res = run_fold_case(
            &name,
            "legacy",
            "acme",
            &[("dep/d.h", MERGE_DEP), ("t.cpp", MERGE_PRE)],
            &["t.cpp"],
            Policy::parse(&format!("stay {pin}\n")).unwrap(),
        );
        let key = owned_entry(&res.all_ownership_entries(), pin).key;
        let stays: Vec<Digest> = res.fold.stay_set.entries.iter().map(|e| e.key).collect();
        assert!(stays.contains(&key), "{name}: {pin} stays: {stays:?}");
        let f_keys: Vec<Digest> = res
            .all_ownership_entries()
            .iter()
            .filter(|e| e.name == "legacy::f")
            .map(|e| e.key)
            .collect();
        assert!(f_keys.iter().all(|k| !stays.contains(k)), "{name}: the friends move: {stays:?}");
    }
}

/// Variant 3: a made entry whose dependency-view key differs from its pre-image key
/// (its signature names a mapped type: main's slow path matched it by place and name)
/// beside a plain unit: the made one is recorded once, under the digest's name, and
/// the plain one is recorded too.
#[test]
fn wp222_merge_v3_made_with_mapped_signature_beside_plain_unit() {
    let pre = "\
#include \"dep/d.h\"
namespace legacy {
struct Mine {};
inline int hash_value(const Mine &) { return 1; }
namespace L0 = ::dep_ns;
}
int use() { return hash_value(legacy::Mine{}); }
";
    let res = run_fold_case(
        "wp222_merge_v3",
        "legacy",
        "acme",
        &[("dep/d.h", MERGE_DEP), ("t.cpp", pre)],
        &["t.cpp"],
        Policy::empty(),
    );
    let entries = res.all_ownership_entries();
    let h: Vec<_> = entries.iter().filter(|e| e.name.starts_with("legacy::hash_value")).collect();
    assert_eq!(h.len(), 1, "hash_value recorded once: {entries:#?}");
    assert!(!h[0].dependency);
    owned_entry(&entries, "legacy::L0");
    owned_entry(&entries, "legacy::Mine");
}

// Merge round with WP-192 (`2276ccb03`, bug class "the merge drops one side's per-entity
// flag"): main's `in_owned_from_opening` computes a per-entity OR over every declaration
// under `--from` and marks a `made` entry in a `FileClass::Rebuilt` file as
// `dependency: !in_owned_opening` (`09` §10: a rebuilt `fragment` included inside an owned
// `--from` opening stays owned, while a rebuilt `opens_root` file that opens `--from`
// itself becomes `dependency: true`).

fn extract_with_rebuilt_and_oracle(
    name: &str,
    pre_files: &[(&str, &str)],
    main_file: &str,
) -> (case_scratch::Scratch, Tree, ObserverFacts) {
    let bytes: Vec<(&str, &[u8])> = pre_files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(&tree_parent, name, &bytes).expect("create rebuilt tree");
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root_str.as_bytes().to_vec()],
        readonly: vec![format!("{root_str}/dep").into_bytes()],
        rebuilt: vec![format!("{root_str}/gen").into_bytes()],
    };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    check_clang(tree.root(), main_file, &format!("{name} pre"));

    let obs = tree.observer(main_file, "c++20", &[]);
    let name_owned = name.to_owned();
    let main_owned = main_file.to_owned();
    let facts = std::thread::Builder::new()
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
                    let ro = ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                    let input = slip_digest::Input {
                        ast: unit.ast(),
                        sm: unit.sm(),
                        subject_path: &subject_path,
                        inclusions: unit.inclusions(),
                    };
                    let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
                    let d_out = slip_digest::digest(&input, &digest_options(&rules, &ro));
                    let facts =
                        extract_facts_from_digest(unit, &d_out, &rule, &ownership, &subject_path)?;
                    assert_ownership_oracle(
                        &format!("{name_owned} ({main_owned})"),
                        unit,
                        &input,
                        &ro,
                        &d_out,
                        &facts,
                    );
                    Ok::<_, String>(facts)
                },
            )
            .expect("parse_observer_with")
        })
        .expect("spawn")
        .join()
        .expect("join")
        .1
        .expect("unit")
        .unwrap_or_else(|e| panic!("{name}: extract failed: {e}"));
    (tree_parent, tree, facts)
}

fn ownership_by_file(facts: &ObserverFacts) -> Vec<(String, OwnershipEntry)> {
    let mut out = Vec::new();
    for (blob, _) in facts.blobs.values() {
        if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
            let fact = OwnershipFact::from_bytes(payload).unwrap();
            let file = String::from_utf8_lossy(&blob.file).into_owned();
            for entry in fact.entities {
                out.push((file.clone(), entry));
            }
        }
    }
    out
}

/// WP-192 merge test: a `made` entry (plus hidden friend templates instantiated twice)
/// inside a `FileClass::Rebuilt` fragment included inside an owned `--from` opening stays
/// owned (`dependency == false`), while a `made` entry in a `FileClass::Rebuilt` file that
/// opens `--from` itself (`opens_root`) is marked `dependency == true`. Kills mutant
/// "`in_owned_opening` always false" (and dropping `rebuilt_outside_owned`), checked
/// against the WP-222 oracle and `clang++-19`.
#[test]
fn wp222_merge_wp192_rebuilt_fragment_owned_and_opens_root_dependency() {
    let frag = "\
inline int frag_fn() { return 1; }
template <class T> struct FragQ {
  template <class U> friend int frag_f(const FragQ &, U) { return 0; }
};
inline FragQ<int> fq_a;
inline FragQ<long> fq_b;
";
    let opens = "\
namespace legacy {
inline int opens_fn() { return 2; }
}
";
    let main_src = "\
namespace legacy {
#include \"gen/frag.inc\"
}
#include \"gen/opens.inc\"
int run() {
  return legacy::frag_fn() + legacy::opens_fn()
       + frag_f(legacy::fq_a, 1) + frag_f(legacy::fq_b, 2);
}
";
    let res = run_fold_case(
        "wp222_merge_wp192_rebuilt_frag_vs_opens",
        "legacy",
        "acme",
        &[("gen/frag.inc", frag), ("gen/opens.inc", opens), ("src/a.cpp", main_src)],
        &["src/a.cpp"],
        Policy::empty(),
    );
    let rows = ownership_by_file(&res.extracted[0]);
    let find_one = |name: &str| -> (&str, &OwnershipEntry) {
        let matches: Vec<_> = rows.iter().filter(|(_, e)| e.name == name).collect();
        assert_eq!(matches.len(), 1, "expected one row for {name}: {rows:#?}");
        (matches[0].0.as_str(), &matches[0].1)
    };

    let (frag_file, frag_fn) = find_one("legacy::frag_fn()");
    assert!(frag_file.ends_with("/gen/frag.inc"), "frag_fn in rebuilt fragment: {frag_file}");
    assert!(
        !frag_fn.dependency && !frag_fn.rebuilt_opening,
        "rebuilt fragment entry must stay owned and not S1g: {frag_fn:?}"
    );

    let (fq_file, frag_q) = find_one("legacy::FragQ");
    assert!(fq_file.ends_with("/gen/frag.inc"), "FragQ in rebuilt fragment: {fq_file}");
    assert!(
        !frag_q.dependency && !frag_q.rebuilt_opening,
        "rebuilt fragment template must stay owned and not S1g: {frag_q:?}"
    );

    let frag_friends: Vec<_> = rows.iter().filter(|(_, e)| e.name == "legacy::frag_f").collect();
    assert_eq!(frag_friends.len(), 3, "pattern + 2 instantiations: {frag_friends:#?}");
    assert!(
        frag_friends
            .iter()
            .all(|(f, e)| f.ends_with("/gen/frag.inc") && !e.dependency && !e.rebuilt_opening),
        "rebuilt fragment hidden friend templates must stay owned and not S1g: {frag_friends:#?}"
    );

    let (opens_file, opens_fn) = find_one("legacy::opens_fn()");
    assert!(opens_file.ends_with("/gen/opens.inc"), "opens_fn in rebuilt opens_root: {opens_file}");
    assert!(
        !opens_fn.dependency && opens_fn.rebuilt_opening,
        "rebuilt opens_root entry must be owned + rebuilt_opening (S1g, not S1): {opens_fn:?}"
    );
}

/// WP-192 merge bug-class variant ("a merge drops one side's per-entity flag"):
/// two declarations of one entity — one inside a rebuilt `opens_root` opening and one
/// inside an owned `--from` opening — in BOTH declaration orders (`opens_root` first then
/// owned/fragment opening, AND fragment opening first then `opens_root`), plus an
/// `opens_root`-only control. Every dual-declared entity is filed in `gen/`
/// (`FileClass::Rebuilt`) and its per-entity OR sets `in_owned_opening == true`
/// (`dependency == false`), while the `opens_root`-only control stays `dependency == true`.
/// Checked against the WP-222 oracle and `clang++-19`.
#[test]
fn wp222_merge_wp192_two_decls_rebuilt_and_owned_opening_per_entity_or() {
    let opens_first = "\
namespace legacy {
int dual_opens_then_frag();
inline int dual_opens_def_then_owned_decl() { return 33; }
}
";
    let frag_second = "inline int dual_opens_then_frag() { return 11; }\n";
    let frag_first = "int dual_frag_then_opens();\n";
    let opens_second = "\
namespace legacy {
inline int dual_frag_then_opens() { return 22; }
inline int pure_opens_only() { return 44; }
}
";
    let main_src = "\
#include \"gen/opens_first.inc\"
namespace legacy {
#include \"gen/frag_second.inc\"
#include \"gen/frag_first.inc\"
int dual_opens_def_then_owned_decl();
}
#include \"gen/opens_second.inc\"
int use_all() {
  return legacy::dual_opens_then_frag()
       + legacy::dual_frag_then_opens()
       + legacy::dual_opens_def_then_owned_decl()
       + legacy::pure_opens_only();
}
";
    let (_scratch, _tree, facts) = extract_with_rebuilt_and_oracle(
        "wp222_merge_wp192_two_decls_or",
        &[
            ("gen/opens_first.inc", opens_first),
            ("gen/frag_second.inc", frag_second),
            ("gen/frag_first.inc", frag_first),
            ("gen/opens_second.inc", opens_second),
            ("src/a.cpp", main_src),
        ],
        "src/a.cpp",
    );
    let rows = ownership_by_file(&facts);
    let find_one = |name: &str| -> (&str, &OwnershipEntry) {
        let matches: Vec<_> = rows.iter().filter(|(_, e)| e.name == name).collect();
        assert_eq!(matches.len(), 1, "expected one row for {name}: {rows:#?}");
        (matches[0].0.as_str(), &matches[0].1)
    };

    for name in [
        "legacy::dual_opens_then_frag()",
        "legacy::dual_frag_then_opens()",
        "legacy::dual_opens_def_then_owned_decl()",
    ] {
        let (file, entry) = find_one(name);
        assert!(
            file.contains("/gen/"),
            "{name} must be filed in a FileClass::Rebuilt file: {file}"
        );
        // OWN-G3: any unit with a declaration in a rebuilt root opening carries
        // `rebuilt_opening == true` (held as S1g under `Derived::Unwired`, not S1),
        // even when another declaration sits inside an owned `--from` opening.
        assert!(
            !entry.dependency && entry.rebuilt_opening,
            "{name} has a declaration in a rebuilt root opening so per-entity OR must set rebuilt_opening == true (and dependency == false): {entry:?}"
        );
    }

    let (pure_file, pure_entry) = find_one("legacy::pure_opens_only()");
    assert!(pure_file.ends_with("/gen/opens_second.inc"), "pure_opens_only in gen: {pure_file}");
    assert!(
        !pure_entry.dependency && pure_entry.rebuilt_opening,
        "pure_opens_only in rebuilt root opening must be owned + rebuilt_opening (S1g): {pure_entry:?}"
    );
}

use common::case_scratch;
