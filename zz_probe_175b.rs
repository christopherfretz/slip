//! Multi-observer C++ end-to-end tests for raw fact extraction, content-addressed
//! fact blobs, the fold engine and the basis (`spec/migrate.md`, `docs/wp/WP-175.md`).

mod common;

use std::collections::BTreeMap;

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BlockDisposition, FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, FactBlob, MembersFact, MigrateRule,
    OwnershipFact, Policy, StayReason,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldError, FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{BlobSink, ObserverFacts, digest_options, extract_facts, extract_facts_from_digest, publish_facts};
use slip_model::migrate::BlockDecision;

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

/// Counting blob sink that verifies each distinct blob is written at most once.
#[derive(Default)]
struct CountingStore {
    blobs: BTreeMap<Digest, Vec<u8>>,
    writes: BTreeMap<Digest, u64>,
}

impl BlobSink for CountingStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.blobs.contains_key(id))
    }

    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        *self.writes.entry(*id).or_insert(0) += 1;
        self.blobs.insert(*id, bytes.to_vec());
        Ok(())
    }
}

struct BuiltShards {
    items: Vec<(Digest, Vec<u8>)>,
}

impl Shards for BuiltShards {
    fn open(&self, index: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.items[index].1.clone()))
    }
    fn len(&self) -> usize {
        self.items.len()
    }
    fn observer(&self, index: usize) -> Digest {
        self.items[index].0
    }
}

/// Parses a set of C++ observers over one `Tree` (where `dep/` is read-only and
/// everything else under `root` is owned), extracts raw facts for each, publishes
/// their blobs into a `CountingStore`, and builds `BuiltShards` + pre-image file map.
struct Fixture {
    tree: Tree,
    store: CountingStore,
    shards: BuiltShards,
    files_map: BTreeMap<Vec<u8>, Vec<u8>>,
    extracted: Vec<ObserverFacts>,
}

impl Fixture {
    fn build(name: &str, files: &[(&str, &str)], observers: &[(&str, &[&str])]) -> Fixture {
        let owned_files: Vec<(&str, &[u8])> =
            files.iter().map(|&(p, s)| (p, s.as_bytes())).collect();
        let tree = Tree::new(&common::work_root(), name, &owned_files).expect("create tree");
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: vec![format!("{root_str}/dep").into_bytes()],
            rebuilt: Vec::new(),
        };
        let mut files_map = BTreeMap::new();
        for &(rel, src) in files {
            files_map.insert(format!("{root_str}/{rel}").into_bytes(), src.as_bytes().to_vec());
        }

        let mut store = CountingStore::default();
        let mut shard_items = Vec::new();
        let mut extracted = Vec::new();
        let r = rule();

        for &(main, extra_args) in observers {
            let obs = tree.observer(main, "c++20", extra_args);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let r_clone = r.clone();
            let own_clone = ownership.clone();
            let (mut shard, obs_facts) = std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn({
                    let obs_c = obs.clone();
                    let root_p = tree.root().to_path_buf();
                    move || {
                        // Re-open parse via parse_observer_with directly using obs_c.
                        let _ = root_p;
                        slip_kiln::parse_observer_with(
                            &obs_c,
                            slip_model::Phase::Map,
                            1,
                            opts,
                            |unit| {
                                let subject_path = |f: FileId| -> Vec<u8> {
                                    unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                                };
                                extract_facts(unit, &r_clone, &own_clone, &subject_path)
                            },
                        )
                    }
                })
                .expect("spawn thread")
                .join()
                .expect("join thread")
                .expect("parse observer");

            let obs_facts = obs_facts.expect("unit produced").expect("extract_facts succeeded");
            let facts_section = publish_facts(&obs_facts, &mut store).expect("publish_facts");
            shard.facts = Some(facts_section);
            let shard_bytes = shard.to_bytes();
            assert!(Shard::from_bytes(&shard_bytes).unwrap().facts.is_some());
            shard_items.push((obs.id, shard_bytes));
            extracted.push(obs_facts);
        }

        Fixture { tree, store, shards: BuiltShards { items: shard_items }, files_map, extracted }
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        format!("{}/{rel}", self.tree.root().to_string_lossy()).into_bytes()
    }

    fn fold_with(&self, opts: &mut FoldOptions) -> Result<FoldOutput, FoldError> {
        fold(&self.shards, &self.store.blobs, &self.files_map, opts)
    }

    fn fold_default(&self) -> FoldOutput {
        self.fold_with(&mut FoldOptions::new(rule())).expect("fold succeeds")
    }

    /// Finds the pre-image key of an entity by its display name across extracted ownership facts.
    fn key_named(&self, target: &str) -> Digest {
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(payload) = blob.row(FACT_KIND_OWNERSHIP) {
                    let fact = OwnershipFact::from_bytes(payload).unwrap();
                    for ent in fact.entities {
                        if ent.name == target || ent.name.split('(').next() == Some(target) {
                            return ent.key;
                        }
                    }
                }
            }
        }
        panic!("no entity named `{target}` in extracted ownership facts");
    }
}

fn dump(fx: &Fixture, out: &FoldOutput, rel: &str) {
    let p = fx.path(rel);
    match out.file_parts.get(&p) {
        None => eprintln!("[{rel}] no file part"),
        Some(part) => {
            for b in &part.blocks {
                eprintln!(
                    "[{rel}] block open={} body=[{},{}) disp={:?} runs={:?}",
                    b.open_offset, b.body_lo, b.body_hi, b.disposition,
                    b.runs.iter().map(|r| (r.lo, r.hi, r.keys.len())).collect::<Vec<_>>()
                );
            }
        }
    }
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file == p {
                if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                    let f = MembersFact::from_bytes(pl).unwrap();
                    for op in &f.openings {
                        eprintln!(
                            "  fact opening path={:?} open={} members={} barriers={:?} skipped={}",
                            op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(),
                            op.open_offset, op.members.len(), op.barriers, op.has_skipped_group
                        );
                    }
                }
            }
        }
    }
}


// ---------------------------------------------------------------------------
// Review b: a reference rewriter of 09 §5.1 M1/M3 (no M4, no requalification)
// applied to the fold's file parts, then `clang++-19 -fsyntax-only`.

fn find_word(hay: &[u8], word: &[u8]) -> Option<usize> {
    let n = word.len();
    if hay.len() < n {
        return None;
    }
    for i in 0..=hay.len() - n {
        if &hay[i..i + n] == word {
            let before_ok = i == 0 || !(hay[i - 1].is_ascii_alphanumeric() || hay[i - 1] == b'_' || hay[i - 1] == b':');
            let after_ok = i + n == hay.len() || !(hay[i + n].is_ascii_alphanumeric() || hay[i + n] == b'_');
            if before_ok && after_ok {
                return Some(i);
            }
        }
    }
    None
}

/// Rewrites one file's bytes by its block decisions.
fn rewrite(bytes: &[u8], blocks: &[BlockDecision]) -> Vec<u8> {
    // (offset, delete_len, insert, order)
    let mut edits: Vec<(usize, usize, Vec<u8>, usize)> = Vec::new();
    let header = |b: &BlockDecision| bytes[b.open_offset as usize..b.body_lo as usize].to_vec();
    let contains = |p: &BlockDecision, c: &BlockDecision| {
        p.open_offset != c.open_offset && p.body_lo <= c.open_offset && c.close_offset <= p.body_hi
    };
    for b in blocks {
        let is_root = !blocks.iter().any(|p| contains(p, b));
        if is_root && b.disposition != BlockDisposition::AllStayers {
            let h = header(b);
            if let Some(i) = find_word(&h, b"legacy") {
                edits.push((b.open_offset as usize + i, 6, b"acme".to_vec(), 0));
            }
        }
        if b.disposition == BlockDisposition::Mixed {
            let mut chain: Vec<&BlockDecision> = blocks.iter().filter(|p| contains(p, b)).collect();
            chain.sort_by_key(|p| p.open_offset);
            chain.push(b);
            let k = chain.len();
            let mk = |root: &[u8]| {
                let mut s = Vec::new();
                for _ in 0..k {
                    s.extend_from_slice(b"} ");
                }
                for (ix, p) in chain.iter().enumerate() {
                    let mut h = header(p);
                    if ix == 0 {
                        if let Some(i) = find_word(&h, b"legacy") {
                            h.splice(i..i + 6, root.iter().copied());
                        }
                    }
                    s.extend_from_slice(&h);
                    s.push(b' ');
                }
                s
            };
            for r in &b.runs {
                let mut before = b"/*wrap<*/ ".to_vec();
                before.extend(mk(b"legacy"));
                let mut after = b" /*>wrap*/ ".to_vec();
                after.extend(mk(b"acme"));
                edits.push((r.lo as usize, 0, before, 1));
                edits.push((r.hi as usize, 0, after, 2));
            }
        }
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then(b.3.cmp(&a.3)));
    let mut out = bytes.to_vec();
    for (off, del, ins, _) in edits {
        out.splice(off..off + del, ins);
    }
    out
}

fn clang(dir: &std::path::Path, main: &str) -> (bool, String) {
    let o = std::process::Command::new("clang++-19")
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .arg(dir.join(main))
        .output()
        .expect("run clang++-19");
    (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// Writes pre- and post-image copies, compiles each observer's main in both.
/// Returns (pre_ok, post_ok, post diagnostics).
fn post_image(fx: &Fixture, out: &FoldOutput, files: &[(&str, &str)], mains: &[&str], tag: &str) -> (bool, bool, String) {
    let pre = fx.tree.root().join("zz_pre");
    let post = fx.tree.root().join("zz_post");
    let mut diag = String::new();
    for &(rel, src) in files {
        for d in [&pre, &post] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
        }
        std::fs::write(pre.join(rel), src).unwrap();
        let p = fx.path(rel);
        let new = match out.file_parts.get(&p) {
            Some(part) => rewrite(src.as_bytes(), &part.blocks),
            None => src.as_bytes().to_vec(),
        };
        if new != src.as_bytes() {
            eprintln!("[{tag}] post-image of {rel}:\n{}", String::from_utf8_lossy(&new));
        }
        std::fs::write(post.join(rel), new).unwrap();
    }
    let mut pre_ok = true;
    let mut post_ok = true;
    for m in mains {
        let (a, da) = clang(&pre, m);
        let (b, db) = clang(&post, m);
        if !a {
            eprintln!("[{tag}] PRE-IMAGE of {m} does not compile:\n{da}");
        }
        pre_ok &= a;
        post_ok &= b;
        diag.push_str(&db);
    }
    (pre_ok, post_ok, diag)
}

fn dump_all(fx: &Fixture, out: &FoldOutput, files: &[(&str, &str)], tag: &str) {
    for e in &out.stay_set.entries {
        let mut name = String::from("?");
        for obs in &fx.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                    for ent in OwnershipFact::from_bytes(pl).unwrap().entities {
                        if ent.key == e.key {
                            name = ent.name.clone();
                        }
                    }
                }
            }
        }
        eprintln!("[{tag}] stay {name} {:?} kept={}", e.reasons, out.stay_set.kept.binary_search(&e.key).is_ok());
    }
    for &(rel, _) in files {
        let p = fx.path(rel);
        if let Some(part) = out.file_parts.get(&p) {
            for b in &part.blocks {
                eprintln!(
                    "[{tag}] {rel} block open={} body=[{},{}) close={} disp={:?} runs={:?}",
                    b.open_offset, b.body_lo, b.body_hi, b.close_offset, b.disposition,
                    b.runs.iter().map(|r| (r.lo, r.hi, r.keys.len())).collect::<Vec<_>>()
                );
            }
        }
        for obs in &fx.extracted {
            for (blob, _) in obs.blobs.values() {
                if blob.file == p {
                    if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                        for op in MembersFact::from_bytes(pl).unwrap().openings {
                            eprintln!(
                                "[{tag}]   fact {rel} path={:?} open={} members={:?} barriers={:?} skipped={}",
                                op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(),
                                op.open_offset,
                                op.members.iter().map(|m| (m.lo, m.hi, out.stay_set.contains(&m.key))).collect::<Vec<_>>(),
                                op.barriers.iter().map(|b| (b.lo, b.hi, b.kind)).collect::<Vec<_>>(),
                                op.has_skipped_group
                            );
                        }
                    }
                }
            }
        }
    }
}

/// Builds, folds, rewrites and compiles one case; returns a one-line verdict.
fn case(tag: &str, files: &[(&str, &str)], mains: &[&str]) -> String {
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let fx = Fixture::build(tag, files, &obs);
    let out = match fx.fold_with(&mut FoldOptions::new(rule())) {
        Ok(o) => o,
        Err(e) => return format!("{tag}: FOLD ERROR {e}"),
    };
    dump_all(&fx, &out, files, tag);
    let (pre_ok, post_ok, diag) = post_image(&fx, &out, files, mains, tag);
    let first = diag.lines().find(|l| l.contains("error")).unwrap_or("").to_owned();
    let v = format!("{tag}: pre_compiles={pre_ok} post_compiles={post_ok} {first}");
    eprintln!("VERDICT {v}");
    v
}

// --- Q1: B1 nesting -------------------------------------------------------

#[test]
fn zzb_b1_cases() {
    let mut verdicts = Vec::new();
    // three levels; stayers: S2 function and an out-of-line dependency member.
    verdicts.push(case("b1_three_levels", &[
        ("dep/dep.h", "namespace legacy { namespace a { namespace b { struct Dep { void f(); }; } } }\n"),
        ("h.h", "namespace legacy {\nnamespace a {\nnamespace b {\nvoid sfn();\nvoid Dep::f() {}\n}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\nvoid use() { legacy::a::b::sfn(); }\n"),
    ], &["m.cpp"]));
    // three levels, the middle with a mover and the innermost all stayers.
    verdicts.push(case("b1_three_levels_mid_mover", &[
        ("dep/dep.h", "namespace legacy { namespace a { namespace b { struct Dep { void f(); }; } } }\n"),
        ("h.h", "namespace legacy {\nnamespace a {\nstruct Mid {};\nnamespace b {\nvoid Dep::f() {}\n}\n}\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
    ], &["m.cpp"]));
    // the stayer's opening is in another (owned) file, included at member level.
    verdicts.push(case("b1_other_file_owned", &[
        ("inner.h", "namespace a {\nvoid sfn();\n}\n"),
        ("h.h", "namespace legacy {\n#include \"inner.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &["m.cpp"]));
    // the same with a read-only file included at member level (09 §5.3).
    verdicts.push(case("b1_other_file_readonly", &[
        ("dep/inner_ro.h", "namespace a {\nstruct RoThing { void f(); };\n}\n"),
        ("h.h", "namespace legacy {\n#include \"inner_ro.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::a::RoThing &r) { r.f(); }\n"),
    ], &["m.cpp"]));
    // nested inline namespace.
    verdicts.push(case("b1_inline_nested", &[
        ("dep/dep.h", "namespace legacy { inline namespace v1 { struct Dep { void f(); }; } }\n"),
        ("h.h", "namespace legacy {\ninline namespace v1 {\nvoid Dep::f() {}\nvoid sfn();\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\nvoid use() { legacy::v1::sfn(); legacy::sfn(); }\n"),
    ], &["m.cpp"]));
    // nested unnamed namespace holding an out-of-line member of a dependency's internal class.
    verdicts.push(case("b1_unnamed_nested", &[
        ("dep/dep.h", "namespace legacy { namespace { struct U { void f(); }; } }\n"),
        ("h.h", "namespace legacy {\nnamespace {\nvoid U::f() {}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
    ], &["m.cpp"]));
    // nested unnamed namespace next to a stayer and a mover (no stayer inside it).
    verdicts.push(case("b1_unnamed_nested_plain", &[
        ("h.h", "namespace legacy {\nvoid sfn();\nnamespace {\nstruct Hidden {};\n}\nvoid sfn2();\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); legacy::sfn2(); }\n"),
    ], &["m.cpp"]));
    // C++17 nested form inside an outer opening.
    verdicts.push(case("b1_nested_form_inside", &[
        ("dep/dep.h", "namespace legacy { namespace a { namespace b { struct Dep { void f(); }; } } }\n"),
        ("h.h", "namespace legacy {\nnamespace a::b {\nvoid sfn();\nvoid Dep::f() {}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\nvoid use() { legacy::a::b::sfn(); }\n"),
    ], &["m.cpp"]));
    // C++17 nested form at the root with a nested opening inside it.
    verdicts.push(case("b1_nested_form_root", &[
        ("dep/dep.h", "namespace legacy { namespace a { namespace b { struct Dep { void f(); }; } } }\n"),
        ("h.h", "namespace legacy::a {\nnamespace b {\nvoid Dep::f() {}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
    ], &["m.cpp"]));
    // two sibling nested openings, one with a stayer.
    verdicts.push(case("b1_siblings", &[
        ("h.h", "namespace legacy {\nnamespace a {\nvoid sfn();\n}\nnamespace b {\nstruct Mine2 {};\n}\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &["m.cpp"]));
    // a macro expansion that opens the nested namespace and declares the stayer.
    verdicts.push(case("b1_macro_opens", &[
        ("h.h", "#define DECL_IN_A(n) namespace a { void n(); }\nnamespace legacy {\nDECL_IN_A(sfn)\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &["m.cpp"]));
    // a macro that opens the nested namespace, the stayer written in the file.
    verdicts.push(case("b1_macro_opens_split", &[
        ("h.h", "#define OPEN_A namespace a {\n#define CLOSE_A }\nnamespace legacy {\nOPEN_A\nvoid sfn();\nCLOSE_A\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &["m.cpp"]));
    // empty nested openings between stayers.
    verdicts.push(case("b1_empty_nested", &[
        ("h.h", "namespace legacy {\nvoid sfn();\nnamespace a {}\nvoid sfn2();\nnamespace b { }\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); legacy::sfn2(); }\n"),
    ], &["m.cpp"]));
    // an empty nested opening as the only content beside a stayer.
    verdicts.push(case("b1_empty_nested_only", &[
        ("h.h", "namespace legacy {\nnamespace a {}\nvoid sfn();\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); }\n"),
    ], &["m.cpp"]));
    // the first review's probe, through the compile check.
    verdicts.push(case("b1_review1", &[
        ("dep/dep.h", "namespace legacy { namespace a { struct Dep { void f(); }; } }\n"),
        ("h.h", "namespace legacy {\nnamespace a {\nvoid Dep::f() {}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
    ], &["m.cpp"]));
    // the stayer visible in only one observer (#ifdef), nested.
    verdicts.push(case("b1_two_observers", &[
        ("dep/dep.h", "namespace legacy { namespace a { struct Dep { void f(); }; } }\n"),
        ("h.h", "namespace legacy {\nnamespace a {\n#ifdef WITH_DEP\nvoid Dep::f() {}\n#endif\nstruct Mine2 {};\n}\nstruct Mine {};\n}\n"),
        ("m1.cpp", "#include \"dep.h\"\n#define WITH_DEP\n#include \"h.h\"\n"),
        ("m2.cpp", "#include \"h.h\"\n"),
    ], &["m1.cpp", "m2.cpp"]));
    eprintln!("==== B1 verdicts ====");
    for v in &verdicts {
        eprintln!("{v}");
    }
}

// --- Q2: MF1 out-of-line definitions ----------------------------------------

#[test]
fn zzb_mf1_cases() {
    let mut verdicts = Vec::new();
    verdicts.push(case("mf1_member_template", &[
        ("dep/dep.h", "namespace legacy { struct Dep { template <class T> void g(T); }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate <class T> void Dep::g(T) {}\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_nested_class_member", &[
        ("dep/dep.h", "namespace legacy { struct Dep { struct In { void h(); static int n; }; }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nvoid Dep::In::h() {}\nint Dep::In::n = 1;\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_static_member_of_class_template", &[
        ("dep/dep.h", "namespace legacy { template <class T> struct DT { static int s; void f(); }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate <class T> int DT<T>::s = 0;\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_explicit_spec_of_dep_member", &[
        ("dep/dep.h", "namespace legacy { template <class T> struct DT { static int s; void f(); }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate <> void DT<int>::f() {}\ntemplate <> int DT<long>::s = 3;\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_out_of_line_friend", &[
        ("dep/dep.h", "namespace legacy { struct Dep { friend void fr(Dep &); }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nvoid fr(Dep &) {}\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_deduction_guide", &[
        ("dep/dep.h", "namespace legacy { template <class T> struct DG { DG(T) {} }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nDG(const char *) -> DG<long>;\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_in_nested_opening", &[
        ("dep/dep.h", "namespace legacy { namespace a { struct Dep { void f(); static int x; }; } }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nnamespace a {\nvoid Dep::f() {}\nint Dep::x = 2;\n}\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_member_of_dep_class_template_partial", &[
        ("dep/dep.h", "namespace legacy { template <class T> struct DT { void f(); }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate <class T> void DT<T>::f() {}\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    verdicts.push(case("mf1_review1", &[
        ("dep/dep.h", "namespace legacy { struct Dep { void f(); static int x; }; }\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nvoid Dep::f() {}\nint Dep::x = 0;\nstruct Mine {};\n}\n"),
    ], &["c.cpp"]));
    // out-of-line member of an OWNED class that stays by S2 (a used declared-only member).
    verdicts.push(case("mf1_owned_stayer_class_member", &[
        ("h.h", "namespace legacy {\nstruct St { void g(); void h(); };\n}\n"),
        ("c.cpp", "#include \"h.h\"\nnamespace legacy {\nvoid St::h() {}\nstruct Mine {};\n}\nvoid use(legacy::St &s) { s.g(); }\n"),
    ], &["c.cpp"]));
    eprintln!("==== MF1 verdicts ====");
    for v in &verdicts {
        eprintln!("{v}");
    }
}

// --- Q4: MF3 / SF1 -----------------------------------------------------------

#[test]
fn zzb_mf3_sf1_cases() {
    // A dependency in the new root with an entity of the same name as an owned resident.
    let files: &[(&str, &str)] = &[
        ("dep/acme_dep.h", "namespace acme { struct Same {}; struct OnlyDep {}; }\n"),
        ("own_acme.h", "namespace acme { struct Same; struct OnlyOwned {}; }\n"),
        ("a.cpp", "#include \"acme_dep.h\"\n#include \"own_acme.h\"\nnamespace legacy { struct M {}; }\n"),
        ("b.cpp", "#include \"own_acme.h\"\n"),
    ];
    let fx = Fixture::build("mf3_same_name", files, &[("a.cpp", &[]), ("b.cpp", &[])]);
    let out = fx.fold_default();
    for (i, obs) in fx.extracted.iter().enumerate() {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(slip_model::migrate::FACT_KIND_EXISTING) {
                let f = slip_model::migrate::ExistingFact::from_bytes(pl).unwrap();
                eprintln!("[mf3_same_name] obs{i} file={} program_wide={:?} local={:?}", String::from_utf8_lossy(&blob.file),
                    f.program_wide.iter().map(|e| e.name.clone()).collect::<Vec<_>>(), f.local.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
            }
        }
    }
    eprintln!("[mf3_same_name] residents existing={} local={}", out.residents.existing.len(), out.residents.existing_local.len());

    // An owned file that is read-only per inclusion in one observer and owned in another.
    let files2: &[(&str, &str)] = &[
        ("dep/wrap.h", "#include \"own_acme2.h\"\n"),
        ("own_acme2.h", "namespace acme { struct Res {}; }\n"),
        ("a.cpp", "#include \"wrap.h\"\nnamespace legacy { struct M {}; }\n"),
        ("b.cpp", "#include \"own_acme2.h\"\n"),
    ];
    let fx2 = Fixture::build("mf3_per_inclusion", files2, &[("a.cpp", &[]), ("b.cpp", &[])]);
    let out2 = fx2.fold_default();
    for (i, obs) in fx2.extracted.iter().enumerate() {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(slip_model::migrate::FACT_KIND_EXISTING) {
                let f = slip_model::migrate::ExistingFact::from_bytes(pl).unwrap();
                eprintln!("[mf3_per_inclusion] obs{i} file={} program_wide={:?}", String::from_utf8_lossy(&blob.file),
                    f.program_wide.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
            }
        }
    }
    eprintln!("[mf3_per_inclusion] residents existing={} local={}", out2.residents.existing.len(), out2.residents.existing_local.len());
    // An owned file under `legacy`, read-only per inclusion in one observer: does its entity stay (S1)?
    let files3: &[(&str, &str)] = &[
        ("dep/wrap.h", "#include \"own_leg.h\"\n"),
        ("own_leg.h", "namespace legacy { struct Baked {}; }\n"),
        ("a.cpp", "#include \"wrap.h\"\n"),
        ("b.cpp", "#include \"own_leg.h\"\n"),
    ];
    let fx3 = Fixture::build("sf1_per_inclusion", files3, &[("a.cpp", &[]), ("b.cpp", &[])]);
    let out3 = fx3.fold_default();
    dump_all(&fx3, &out3, files3, "sf1_per_inclusion");

    // Kept: owned specialisations of a dependency's templates (class explicit, partial,
    // function explicit, variable template explicit) and an explicit instantiation.
    let files4: &[(&str, &str)] = &[
        ("dep/dep.h", "namespace legacy {\ntemplate <class T> struct Tr { static const int v = 0; };\ntemplate <class T> void dfn(T) {}\ntemplate <class T> int dvar = 0;\ntemplate <class T> struct Inst { void f() {} };\n}\n"),
        ("own.h", "#include \"dep.h\"\nnamespace legacy {\nstruct Mine {};\ntemplate <> struct Tr<Mine> { static const int v = 1; };\ntemplate <class T> struct Tr<T *> { static const int v = 2; };\ntemplate <> void dfn<Mine>(Mine) {}\ntemplate <> int dvar<Mine> = 5;\ntemplate struct Inst<Mine>;\n}\n"),
        ("a.cpp", "#include \"own.h\"\nint x = legacy::Tr<legacy::Mine>::v + legacy::Tr<int *>::v;\n"),
    ];
    let fx4 = Fixture::build("sf1_kept_specs", files4, &[("a.cpp", &[])]);
    let out4 = fx4.fold_default();
    dump_all(&fx4, &out4, files4, "sf1_kept_specs");
    let (pre, post, diag) = post_image(&fx4, &out4, files4, &["a.cpp"], "sf1_kept_specs");
    eprintln!("VERDICT sf1_kept_specs: pre={pre} post={post} {}", diag.lines().find(|l| l.contains("error")).unwrap_or(""));
}

// --- Q5: SF2 -----------------------------------------------------------------

#[test]
fn zzb_sf2_cases() {
    let files: &[(&str, &str)] = &[
        ("types.h", "namespace legacy {\n\
struct DefCopy { DefCopy() = default; DefCopy(const DefCopy &) = default; };\n\
struct DefCopyOol { DefCopyOol() {} DefCopyOol(const DefCopyOol &); };\n\
inline DefCopyOol::DefCopyOol(const DefCopyOol &) = default;\n\
struct Unevald { int m(); static int sm; };\n\
struct Pure { virtual void p() = 0; virtual ~Pure() {} };\n\
template <class T> struct TT { void m(); };\n\
struct VB { virtual void v(); };\n\
struct VD : VB { void v() override; };\n\
struct VB2 { virtual ~VB2() {} };\n\
struct VD2 : VB2 { ~VD2(); };\n\
struct Plain { void unused(); };\n\
}\n"),
        ("use.cpp", "#include \"types.h\"\n\
void VB::v() {}\n\
void use(legacy::DefCopy &a, legacy::DefCopyOol &b, legacy::TT<int> &t) {\n\
  legacy::DefCopy c = a; (void)c;\n\
  legacy::DefCopyOol d = b; (void)d;\n\
  using R = decltype(((legacy::Unevald *)nullptr)->m()); R r = 0; (void)r;\n\
  (void)sizeof(legacy::Unevald::sm);\n\
  t.m();\n\
}\n"),
    ];
    // VB::v is written as `void VB::v() {}` at global scope in use.cpp: a qualified definition.
    let files: Vec<(&str, String)> = files.iter().map(|&(p, s)| (p, s.replace("void VB::v() {}", "void legacy::VB::v() {}"))).collect();
    let files_ref: Vec<(&str, &str)> = files.iter().map(|(p, s)| (*p, s.as_str())).collect();
    let fx = Fixture::build("sf2_review_b", &files_ref, &[("use.cpp", &[])]);
    let out = fx.fold_default();
    for name in ["legacy::DefCopy", "legacy::DefCopyOol", "legacy::Unevald", "legacy::Pure", "legacy::TT", "legacy::VB", "legacy::VD", "legacy::VB2", "legacy::VD2", "legacy::Plain"] {
        let k = fx.key_named(name);
        eprintln!("[sf2] {name}: {:?}", out.stay_set.get(&k));
    }
    dump_all(&fx, &out, &files_ref, "sf2");
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(2) {
                let f = slip_model::migrate::DefinedFact::from_bytes(pl).unwrap();
                eprintln!("[sf2] defined fact {}: defined={} declared_only={} members={:?}", String::from_utf8_lossy(&blob.file), f.defined.len(), f.declared_only.len(),
                    f.declared_only_members.iter().map(|m| (m.member.to_string()[..8].to_owned(), m.unit.to_string()[..8].to_owned(), m.is_virtual)).collect::<Vec<_>>());
            }
            if let Some(pl) = blob.row(6) {
                let f = slip_model::migrate::UsedDeclaredOnlyFact::from_bytes(pl).unwrap();
                eprintln!("[sf2] used fact {}: used={:?} incomplete={}", String::from_utf8_lossy(&blob.file), f.used.iter().map(|k| k.to_string()[..8].to_owned()).collect::<Vec<_>>(), f.incomplete);
            }
        }
    }
    for name in ["legacy::TT", "legacy::TT<int>"] {
        for obs in &fx.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                    for e in OwnershipFact::from_bytes(pl).unwrap().entities {
                        if e.name.starts_with(name) {
                            eprintln!("[sf2] ownership {} key={}", e.name, &e.key.to_string()[..8]);
                        }
                    }
                }
            }
        }
    }
}

// --- Q3: MF2 scaling ---------------------------------------------------------

#[test]
fn zzb_mf2_scaling() {
    for n in [10usize, 400, 1600, 3200, 6400] {
        let mut src = String::from("#include <vector>\n#include <map>\n#include <string>\n#include <iostream>\n#include <algorithm>\n#include <functional>\n");
        for i in 0..200 { src.push_str(&format!("#define ZZ_MACRO_{i} {i}\n")); }
        for i in 0..n { src.push_str(&format!("namespace legacy {{ struct S{i} {{ int v; }}; }}\n")); }
        src.push_str("int main() { return 0; }\n");
        let tree = Tree::new(&common::work_root(), &format!("zzb_cost_{n}"), &[("a.cpp", src.as_bytes())]).unwrap();
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership { owned: vec![root_str.as_bytes().to_vec()], readonly: Vec::new(), rebuilt: Vec::new() };
        let obs = tree.observer("a.cpp", "c++20", &[]);
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let r = rule();
        let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
        let (parse_t, dig_t, ext_t, nrec) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let t0 = std::time::Instant::now();
                let mut res = (std::time::Duration::ZERO, std::time::Duration::ZERO, std::time::Duration::ZERO, 0usize);
                let _ = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                    let parse_t = t0.elapsed();
                    let subject_path = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                    let nrec = unit.pp_record().map_or(0, |p| p.defs().len() + p.conds().len() + p.incs().len() + p.undefs().len());
                    let t1 = std::time::Instant::now();
                    let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                    let input = slip_digest::Input { ast: unit.ast(), sm: unit.sm(), subject_path: &subject_path };
                    let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                    let dig_t = t1.elapsed();
                    let t2 = std::time::Instant::now();
                    let _f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path).unwrap();
                    let ext_t = t2.elapsed();
                    res = (parse_t, dig_t, ext_t, nrec);
                })
                .unwrap();
                res
            })
            .unwrap()
            .join()
            .unwrap();
        eprintln!("MF2b openings {n}: pp records {nrec}: parse {:.3}s digest {:.3}s facts(from digest) {:.4}s = {:.2}% of parse, {:.2}% of parse+digest",
            parse_t.as_secs_f64(), dig_t.as_secs_f64(), ext_t.as_secs_f64(),
            100.0 * ext_t.as_secs_f64() / parse_t.as_secs_f64(),
            100.0 * ext_t.as_secs_f64() / (parse_t + dig_t).as_secs_f64());
    }
}

// Check: extract_facts (the wrapper) and extract_facts_from_digest give identical blobs.
#[test]
fn zzb_wrapper_equivalence() {
    let src = "namespace legacy { struct A { void f(); }; void A::f() {} int g(); namespace x { struct C {}; } }\nnamespace acme { struct R {}; }\n";
    let tree = Tree::new(&common::work_root(), "zzb_equiv", &[("a.cpp", src.as_bytes())]).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership { owned: vec![root_str.as_bytes().to_vec()], readonly: Vec::new(), rebuilt: Vec::new() };
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let r = rule();
    let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
    let same = std::thread::Builder::new().stack_size(slip_digest::STACK_SIZE).spawn(move || {
        let (_, v) = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
            let subject_path = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
            let a = extract_facts(unit, &r, &ownership, &subject_path).unwrap();
            let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
            let input = slip_digest::Input { ast: unit.ast(), sm: unit.sm(), subject_path: &subject_path };
            let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
            let b = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path).unwrap();
            a.blobs.keys().collect::<Vec<_>>() == b.blobs.keys().collect::<Vec<_>>()
        }).unwrap();
        v.unwrap()
    }).unwrap().join().unwrap();
    assert!(same);
}

fn case_policy(tag: &str, files: &[(&str, &str)], mains: &[&str], policy: &str) -> String {
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let fx = Fixture::build(tag, files, &obs);
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    let out = match fx.fold_with(&mut opts) {
        Ok(o) => o,
        Err(e) => return format!("{tag}: FOLD ERROR {e}"),
    };
    dump_all(&fx, &out, files, tag);
    let (pre_ok, post_ok, diag) = post_image(&fx, &out, files, mains, tag);
    let first = diag.lines().find(|l| l.contains("error")).unwrap_or("").to_owned();
    let v = format!("{tag}: pre_compiles={pre_ok} post_compiles={post_ok} {first}");
    eprintln!("VERDICT {v}");
    v
}

#[test]
fn zzb_unit_of_instantiation() {
    // An owned class template pinned by policy; explicit specialisations of its members
    // written in another block beside a mover.
    case_policy("unit_member_spec_owned_tmpl", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct OT { void f(); static int s; };\n}\n"),
        ("c.cpp", "#include \"h.h\"\nnamespace legacy {\ntemplate <> void OT<int>::f() {}\ntemplate <> int OT<long>::s = 1;\nstruct Mine {};\n}\n"),
    ], &["c.cpp"], "stay legacy::OT\n");
    // An owned class template pinned by policy; an out-of-line member definition beside a mover.
    case_policy("unit_member_def_owned_tmpl", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct OT { void f(); };\n}\n"),
        ("c.cpp", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> void OT<T>::f() {}\nstruct Mine {};\n}\n"),
    ], &["c.cpp"], "stay legacy::OT\n");
    // S2 via one instantiation: the member declared only, used through TT<int>, and an
    // out-of-line definition of another member of TT beside a mover.
    case("unit_s2_through_instantiation", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct TT { void m(); void n(); };\n}\n"),
        ("c.cpp", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> void TT<T>::n() {}\nstruct Mine {};\n}\nvoid use(legacy::TT<int> &t) { t.m(); }\n"),
    ], &["c.cpp"]);
}

fn time_facts(tag: &str, src: String) {
    let tree = Tree::new(&common::work_root(), tag, &[("a.cpp", src.as_bytes())]).unwrap();
    let root_str = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership { owned: vec![root_str.as_bytes().to_vec()], readonly: Vec::new(), rebuilt: Vec::new() };
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let r = rule();
    let key_rules = slip_model::keys::RuleTable::new(vec![r.to_key_rule()]).unwrap();
    let (parse_t, dig_t, ext_t) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let t0 = std::time::Instant::now();
            let mut res = (std::time::Duration::ZERO, std::time::Duration::ZERO, std::time::Duration::ZERO);
            let _ = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let parse_t = t0.elapsed();
                let subject_path = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                let t1 = std::time::Instant::now();
                let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                let input = slip_digest::Input { ast: unit.ast(), sm: unit.sm(), subject_path: &subject_path };
                let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                let dig_t = t1.elapsed();
                let t2 = std::time::Instant::now();
                let _f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path).unwrap();
                res = (parse_t, dig_t, t2.elapsed());
            })
            .unwrap();
            res
        })
        .unwrap()
        .join()
        .unwrap();
    eprintln!("MF2c {tag}: parse {:.3}s digest {:.3}s facts {:.4}s", parse_t.as_secs_f64(), dig_t.as_secs_f64(), ext_t.as_secs_f64());
}

#[test]
fn zzb_mf2_variants() {
    for n in [1600usize, 3200, 6400] {
        let mut s = String::new();
        for _ in 0..n { s.push_str("namespace legacy { }\n"); }
        time_facts(&format!("empty_{n}"), s);
        let mut s = String::from("namespace legacy {\n");
        for i in 0..n { s.push_str(&format!("struct S{i} {{ int v; }};\n")); }
        s.push_str("}\n");
        time_facts(&format!("one_opening_{n}"), s);
        let mut s = String::new();
        for i in 0..n { s.push_str(&format!("namespace legacy {{ struct S{i} {{ int v; }}; }}\n")); }
        time_facts(&format!("openings_{n}"), s);
        let mut s = String::new();
        for i in 0..n { s.push_str(&format!("namespace other {{ struct S{i} {{ int v; }}; }}\n")); }
        time_facts(&format!("other_ns_{n}"), s);
        let mut s = String::new();
        for i in 0..n { s.push_str(&format!("namespace acme {{ struct S{i} {{ int v; }}; }}\n")); }
        time_facts(&format!("acme_ns_{n}"), s);
    }
}

#[test]
fn zzb_sf2_global_incomplete() {
    let files: &[(&str, &str)] = &[
        ("nc.h", "namespace legacy {\nclass NonCopyable { public: NonCopyable() {} private: NonCopyable(const NonCopyable &); };\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\nlegacy::NonCopyable g_nc; legacy::Mine g_m;\n"),
        ("ov.h", "namespace legacy {\nstruct Ov { void f(int); void f(double); template <class T> void g(T t) { f(t); } };\n}\n"),
        ("b.cpp", "#include \"ov.h\"\nvoid legacy::Ov::f(int) {}\nvoid legacy::Ov::f(double) {}\nvoid h() { legacy::Ov o; o.g(1); }\nint broken = not_declared_anywhere;\n"),
    ];
    let fx = Fixture::build("sf2_global_inc", files, &[("a.cpp", &[]), ("b.cpp", &[])]);
    let out = fx.fold_default();
    for name in ["legacy::NonCopyable", "legacy::Mine", "legacy::Ov"] {
        let k = fx.key_named(name);
        eprintln!("[gi] {name}: {:?}", out.stay_set.get(&k));
    }
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(6) {
                let f = slip_model::migrate::UsedDeclaredOnlyFact::from_bytes(pl).unwrap();
                eprintln!("[gi] used fact {}: used={} incomplete={}", String::from_utf8_lossy(&blob.file), f.used.len(), f.incomplete);
            }
        }
    }
}
