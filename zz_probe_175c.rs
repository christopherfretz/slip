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

// ---------------------------------------------------------------------------
// Re-check c: reference rewriter of 09 §5.1 M1/M3 (no M4, no requalification), with
// newlines around wraps (an `#include` must stay at line start), honouring the per-observer
// `in_included_root` (an included root opening is not renamed), and reporting refusals.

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

/// Per (file, open_offset): the set of `(namespace_path, in_included_root)` the observers report.
fn opening_views(fx: &Fixture) -> BTreeMap<(Vec<u8>, u64), std::collections::BTreeSet<(Vec<String>, bool)>> {
    let mut m: BTreeMap<(Vec<u8>, u64), std::collections::BTreeSet<(Vec<String>, bool)>> = BTreeMap::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                for op in MembersFact::from_bytes(pl).unwrap().openings {
                    m.entry((blob.file.clone(), op.open_offset)).or_default().insert((
                        op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect(),
                        op.in_included_root,
                    ));
                }
            }
        }
    }
    m
}

/// Rewrites one file's bytes by its block decisions. `rename_included` picks what to do with an
/// opening some observer sees as an included root and another as a root.
fn rewrite(bytes: &[u8], blocks: &[BlockDecision], included: &dyn Fn(u64) -> Option<bool>, rename_conflicting: bool) -> Vec<u8> {
    let mut edits: Vec<(usize, usize, Vec<u8>, usize)> = Vec::new();
    let header = |b: &BlockDecision| bytes[b.open_offset as usize..b.body_lo as usize].to_vec();
    let contains = |p: &BlockDecision, c: &BlockDecision| {
        p.open_offset != c.open_offset && p.body_lo <= c.open_offset && c.close_offset <= p.body_hi
    };
    for b in blocks {
        let is_file_root = !blocks.iter().any(|p| contains(p, b));
        let rename_root = match included(b.open_offset) {
            Some(true) => false,
            Some(false) => true,
            None => rename_conflicting,
        };
        if is_file_root && rename_root && b.disposition != BlockDisposition::AllStayers {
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
                let mut before = b"\n/*wrap<*/ ".to_vec();
                before.extend(mk(b"legacy"));
                before.push(b'\n');
                let mut after = b"\n/*>wrap*/ ".to_vec();
                after.extend(mk(b"acme"));
                after.push(b'\n');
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

fn clang(dir: &std::path::Path, main: &str, args: &[&str]) -> (bool, String) {
    let o = std::process::Command::new("clang++-19")
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .args(args)
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .arg(dir.join(main))
        .output()
        .expect("run clang++-19");
    (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
}

fn post_image(fx: &Fixture, out: &FoldOutput, files: &[(&str, &str)], obs: &[(&str, &[&str])], tag: &str, rename_conflicting: bool) -> (bool, bool, String, bool) {
    let views = opening_views(fx);
    let sub = if rename_conflicting { "zz_post_r" } else { "zz_post" };
    let pre = fx.tree.root().join("zz_pre");
    let post = fx.tree.root().join(sub);
    let mut diag = String::new();
    let mut conflict = false;
    for &(rel, src) in files {
        for d in [&pre, &post] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
        }
        std::fs::write(pre.join(rel), src).unwrap();
        let p = fx.path(rel);
        let included = |off: u64| -> Option<bool> {
            let v = views.get(&(p.clone(), off))?;
            let incs: std::collections::BTreeSet<bool> = v.iter().map(|x| x.1).collect();
            if incs.len() == 1 { incs.into_iter().next() } else { None }
        };
        if let Some(part) = out.file_parts.get(&p) {
            for b in &part.blocks {
                if views.get(&(p.clone(), b.open_offset)).is_some_and(|v| v.len() > 1) {
                    conflict = true;
                    eprintln!("[{tag}] OPENING VIEW CONFLICT {rel}@{}: {:?}", b.open_offset, views[&(p.clone(), b.open_offset)]);
                }
            }
        }
        let new = match out.file_parts.get(&p) {
            Some(part) => rewrite(src.as_bytes(), &part.blocks, &included, rename_conflicting),
            None => src.as_bytes().to_vec(),
        };
        if new != src.as_bytes() {
            eprintln!("[{tag}] post-image ({sub}) of {rel}:\n{}", String::from_utf8_lossy(&new));
        }
        std::fs::write(post.join(rel), new).unwrap();
    }
    let mut pre_ok = true;
    let mut post_ok = true;
    for (m, args) in obs {
        let (a, da) = clang(&pre, m, args);
        let (b, db) = clang(&post, m, args);
        if !a {
            eprintln!("[{tag}] PRE-IMAGE of {m} does not compile:\n{da}");
        }
        if !b {
            eprintln!("[{tag}] POST-IMAGE ({sub}) of {m} {args:?}:\n{db}");
        }
        pre_ok &= a;
        post_ok &= b;
        diag.push_str(&db);
    }
    (pre_ok, post_ok, diag, conflict)
}

fn names(fx: &Fixture) -> BTreeMap<Digest, (String, bool)> {
    let mut m = BTreeMap::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                for ent in OwnershipFact::from_bytes(pl).unwrap().entities {
                    m.insert(ent.key, (format!("{}{}", ent.name, if ent.dependency { " [dep]" } else { "" }), ent.dependency));
                }
            }
            if let Some(pl) = blob.row(slip_model::migrate::FACT_KIND_EXISTING) {
                let f = slip_model::migrate::ExistingFact::from_bytes(pl).unwrap();
                for ent in f.program_wide.into_iter().chain(f.local) {
                    m.entry(ent.key).or_insert((format!("{} [existing]", ent.name), false));
                }
            }
        }
    }
    m
}

fn dump_all(fx: &Fixture, out: &FoldOutput, files: &[(&str, &str)], tag: &str) {
    let nm = names(fx);
    let name = |k: &Digest| nm.get(k).map_or_else(|| format!("{k}"), |x| x.0.clone());
    for e in &out.stay_set.entries {
        eprintln!("[{tag}] stay {} {:?} kept={}", name(&e.key), e.reasons, out.stay_set.kept.binary_search(&e.key).is_ok());
    }
    for k in &out.residents.existing {
        eprintln!("[{tag}] resident {}", name(k));
    }
    for r in &out.residents.existing_local {
        eprintln!("[{tag}] local resident {} in {}", name(&r.key), String::from_utf8_lossy(&r.file));
    }
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                for ent in OwnershipFact::from_bytes(pl).unwrap().entities {
                    eprintln!("[{tag}]   own-entity {} dep={} path={:?} file={}", ent.name, ent.dependency,
                        ent.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(),
                        String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap_or(""));
                }
            }
        }
    }
    for &(rel, _) in files {
        let p = fx.path(rel);
        if let Some(part) = out.file_parts.get(&p) {
            for b in &part.blocks {
                eprintln!(
                    "[{tag}] {rel} block open={} body=[{},{}) close={} disp={:?} runs={:?} refusals={:?}",
                    b.open_offset, b.body_lo, b.body_hi, b.close_offset, b.disposition,
                    b.runs.iter().map(|r| (r.lo, r.hi, r.keys.len())).collect::<Vec<_>>(),
                    b.refusals.iter().map(|r| (r.lo, r.hi, r.kind, r.pins.iter().map(|k| name(k)).collect::<Vec<_>>())).collect::<Vec<_>>()
                );
            }
        }
        for obs in &fx.extracted {
            for (blob, _) in obs.blobs.values() {
                if blob.file == p {
                    if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                        for op in MembersFact::from_bytes(pl).unwrap().openings {
                            eprintln!(
                                "[{tag}]   fact {rel} path={:?} open={} incl_root={} members={:?} barriers={:?} skipped={}",
                                op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(),
                                op.open_offset, op.in_included_root,
                                op.members.iter().map(|m| (m.lo, m.hi, name(&m.key), out.stay_set.contains(&m.key))).collect::<Vec<_>>(),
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

fn run_case(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> String {
    let fx = Fixture::build(tag, files, obs);
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    let out = match fx.fold_with(&mut opts) {
        Ok(o) => o,
        Err(e) => {
            let v = format!("{tag}: FOLD ERROR {e}");
            eprintln!("VERDICT {v}");
            return v;
        }
    };
    dump_all(&fx, &out, files, tag);
    let refused: Vec<String> = out.file_parts.values().flat_map(|p| p.blocks.iter()).flat_map(|b| b.refusals.iter())
        .map(|r| format!("{:?}(pins={})", r.kind, r.pins.len())).collect();
    let (pre_ok, post_ok, diag, conflict) = post_image(&fx, &out, files, obs, tag, false);
    let mut extra = String::new();
    if conflict {
        let (_, post_r, diag_r, _) = post_image(&fx, &out, files, obs, tag, true);
        let first_r = diag_r.lines().find(|l| l.contains("error")).unwrap_or("").to_owned();
        extra = format!(" VIEW-CONFLICT post_if_renamed={post_r} {first_r}");
    }
    let first = diag.lines().find(|l| l.contains("error")).unwrap_or("").to_owned();
    let first = first.rsplit("zz_post/").next().unwrap_or("").to_owned();
    let v = format!("{tag}: pre={pre_ok} post={post_ok} refusals={refused:?}{extra} {first}");
    eprintln!("VERDICT {v}");
    v
}

fn one(m: &'static str) -> Vec<(&'static str, &'static [&'static str])> {
    vec![(m, &[][..])]
}

// --- Q1: W1 (#include at member level) -----------------------------------------

#[test]
fn zzc_w1() {
    // re-check 1's probes (W1), with the newline-correct rewriter.
    run_case("b1_other_file_owned", &[
        ("inner.h", "namespace a {\nvoid sfn();\n}\n"),
        ("h.h", "namespace legacy {\n#include \"inner.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("b1_other_file_readonly", &[
        ("dep/inner_ro.h", "namespace a {\nstruct RoThing { void f(); };\n}\n"),
        ("h.h", "namespace legacy {\n#include \"inner_ro.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::a::RoThing &r) { r.f(); }\n"),
    ], &one("m.cpp"), "");
    // (1a) an owned header with its own root opening, included at member level: legacy::legacy.
    run_case("inc_own_root_mixed", &[
        ("x.h", "namespace legacy {\nvoid sfn();\nstruct Y {};\n}\n"),
        ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::legacy::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("inc_own_root_allmove", &[
        ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
        ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine { legacy::Y y; };\n}\n"),
        ("m.cpp", "#include \"h.h\"\n"),
    ], &one("m.cpp"), "");
    run_case("inc_own_root_allstay", &[
        ("x.h", "namespace legacy {\nvoid sfn();\n}\n"),
        ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::legacy::sfn(); }\n"),
    ], &one("m.cpp"), "");
    // (1b) the same header at member level in one observer and at file scope in another.
    run_case("inc_own_root_two_obs", &[
        ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
        ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine { legacy::Y y; };\n}\n"),
        ("m.cpp", "#include \"h.h\"\n"),
        ("n.cpp", "#include \"x.h\"\nnamespace legacy { struct Z { Y y; }; }\n"),
    ], &[("m.cpp", &[][..]), ("n.cpp", &[][..])], "");
    run_case("inc_own_root_two_obs_stayer", &[
        ("x.h", "namespace legacy {\nvoid sfn();\n}\n"),
        ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::legacy::sfn(); }\n"),
        ("n.cpp", "#include \"x.h\"\nvoid use2() { legacy::sfn(); }\n"),
    ], &[("m.cpp", &[][..]), ("n.cpp", &[][..])], "");
    // (1b') a header without its own root, at member level in one observer, file scope in another.
    run_case("inc_plain_two_obs", &[
        ("x.h", "namespace d {\nvoid sfn();\nstruct Y {};\n}\n"),
        ("h.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::d::sfn(); }\n"),
        ("n.cpp", "#include \"x.h\"\nvoid use2() { d::sfn(); }\n"),
    ], &[("m.cpp", &[][..]), ("n.cpp", &[][..])], "");
    // (1c) a member-level #include inside a macro-written opening.
    run_case("inc_in_macro_nested_opening", &[
        ("inner.h", "void sfn();\n"),
        ("h.h", "#define BEGIN_A namespace a {\n#define END_A }\nnamespace legacy {\nBEGIN_A\n#include \"inner.h\"\nEND_A\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("inc_in_macro_root_opening", &[
        ("inner.h", "namespace a { void sfn(); }\n"),
        ("h.h", "#define LEG_BEGIN namespace legacy {\n#define LEG_END }\nLEG_BEGIN\n#include \"inner.h\"\nstruct Mine {};\nLEG_END\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("inc_in_macro_nested_allstay", &[
        ("inner.h", "void sfn();\n"),
        ("h.h", "#define BEGIN_A namespace a {\n#define END_A }\nnamespace legacy {\nBEGIN_A\n#include \"inner.h\"\nEND_A\nvoid sfn2();\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); legacy::sfn2(); }\n"),
    ], &one("m.cpp"), "");
    // (1d) #include of a file whose only content is a macro that declares a stayer.
    run_case("inc_macro_only_invocation", &[
        ("decl.inc", "DECL_S(sfn)\n"),
        ("h.h", "#define DECL_S(n) void n();\nnamespace legacy {\n#include \"decl.inc\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("inc_macro_only_invocation_ro_macro", &[
        ("dep/mac.h", "#define DECL_S(n) void n();\n"),
        ("decl.inc", "DECL_S(sfn)\n"),
        ("h.h", "#include \"mac.h\"\nnamespace legacy {\n#include \"decl.inc\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("inc_macro_only_opens_ns", &[
        ("decl.inc", "DECL_IN_A(sfn)\n"),
        ("h.h", "#define DECL_IN_A(n) namespace a { void n(); }\nnamespace legacy {\n#include \"decl.inc\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("inc_macro_only_mixed", &[
        ("decl.inc", "DECL_BOTH(sfn, Mv)\n"),
        ("h.h", "#define DECL_BOTH(n, m) void n(); struct m {};\nnamespace legacy {\n#include \"decl.inc\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("inc_define_only", &[
        ("mac.inc", "#define DECL_S(n) void n();\n"),
        ("h.h", "namespace legacy {\n#include \"mac.inc\"\nDECL_S(sfn)\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::sfn(); }\n"),
    ], &one("m.cpp"), "");
    // an #include whose file is empty for this observer but not for another (-D).
    run_case("inc_cfg_two_obs", &[
        ("cfg.h", "#ifdef CFG\nvoid sfn();\n#endif\n"),
        ("h.h", "namespace legacy {\n#include \"cfg.h\"\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\n#ifdef CFG\nvoid use() { legacy::sfn(); }\n#endif\n"),
    ], &[("m.cpp", &[][..]), ("m.cpp", &["-DCFG"][..])], "");
    // b1_macro_opens_split of re-check 1 (OPEN_A/CLOSE_A, N3) with refusals printed.
    run_case("b1_macro_opens_split", &[
        ("h.h", "#define OPEN_A namespace a {\n#define CLOSE_A }\nnamespace legacy {\nOPEN_A\nvoid sfn();\nCLOSE_A\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &one("m.cpp"), "");
}

// --- Q1: W2/W3 -------------------------------------------------------------------

#[test]
fn zzc_w2_w3() {
    run_case("b1_macro_opens", &[
        ("h.h", "#define DECL_IN_A(n) namespace a { void n(); }\nnamespace legacy {\nDECL_IN_A(sfn)\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::a::sfn(); }\n"),
    ], &one("m.cpp"), "");
    run_case("b1_unnamed_nested", &[
        ("dep/dep.h", "namespace legacy { namespace { struct U { void f(); }; } }\n"),
        ("h.h", "namespace legacy {\nnamespace {\nvoid U::f() {}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
    ], &one("m.cpp"), "");
    // (1e) unnamed inside inline inside nested named, S1 stayer.
    run_case("unnamed_inline_nested_s1", &[
        ("dep/dep.h", "namespace legacy { namespace n { inline namespace v1 { namespace { struct U { void f(); }; } } } }\n"),
        ("h.h", "namespace legacy {\nnamespace n {\ninline namespace v1 {\nnamespace {\nvoid U::f() {}\n}\nstruct In {};\n}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
    ], &one("m.cpp"), "");
    // S2 stayer beside the unnamed namespace, inside the inline namespace.
    run_case("unnamed_inline_nested_s2", &[
        ("h.h", "namespace legacy {\nnamespace n {\ninline namespace v1 {\nvoid sfn();\nnamespace {\nstruct U {};\n}\n}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::n::sfn(); }\n"),
    ], &one("m.cpp"), "");
    // S2 stayer as an extern "C++" member inside the unnamed namespace is impossible (internal
    // linkage); a declared-only member of a class in the unnamed namespace must NOT pin.
    run_case("unnamed_inline_nested_internal_member", &[
        ("h.h", "namespace legacy {\nnamespace n {\ninline namespace v1 {\nnamespace {\nstruct U { void g(); };\n}\ninline void call() { U u; (void)u; }\n}\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\n"),
    ], &one("m.cpp"), "");
    // (1f) owned internal-linkage entities: where do they land?
    run_case("internal_linkage_owned", &[
        ("h.h", "namespace legacy {\nstatic int counter = 0;\nstatic void helper() {}\nstatic void sdecl();\ninline void callit() { sdecl(); helper(); (void)counter; }\nnamespace { int anon_v = 1; struct AU {}; }\nconst int kc = 3;\nstruct Mine {};\n}\nnamespace acme {\nstatic int res_s = 0;\nnamespace { int res_anon = 0; }\nstruct Res {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\n"),
        ("n.cpp", "#include \"h.h\"\nint read_kc() { return legacy::kc; }\n"),
    ], &[("m.cpp", &[][..]), ("n.cpp", &[][..])], "");
    // internal-linkage entity of a read-only header beside owned code; and an owned
    // definition of a read-only internal-linkage declared function.
    run_case("internal_linkage_ro", &[
        ("dep/dep.h", "namespace legacy {\nstatic void ro_helper();\nnamespace { struct RU { int f(); }; }\n}\n"),
        ("h.h", "namespace legacy {\nstatic void ro_helper() {}\nint RU::f() { return 0; }\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"dep.h\"\n#include \"h.h\"\n"),
    ], &one("m.cpp"), "");
    // stay legacy::* on an internal-linkage owned entity at namespace scope.
    run_case("internal_linkage_policy_wildcard", &[
        ("h.h", "namespace legacy {\nnamespace c {\nstatic int cs = 0;\nnamespace { int ca = 0; }\n}\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\n"),
    ], &one("m.cpp"), "stay legacy::c::*\n");
}

// --- Q1: W4 / Q2: rows_of -------------------------------------------------------------

#[test]
fn zzc_w4() {
    run_case("w4_nested_class_member_use", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct OT { struct In { void g(); }; };\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::OT<int>::In &i) { i.g(); }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_member_template_use", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct MT { template <class U> void g(U); };\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::MT<int> &m) { m.g(1.0); }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_partial_spec_inst", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct P {};\ntemplate <class T> struct P<T *> { void m(); };\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::P<int *> &p) { p.m(); }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_partial_spec_inst_separate_blocks", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct P {};\n}\nnamespace legacy {\ntemplate <class T> struct P<T *> { void m(); };\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::P<int *> &p) { p.m(); }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_static_member_defined", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct TS { static int s; };\ntemplate <class T> int TS<T>::s = 0;\ninline int rd() { return TS<int>::s; }\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\n"),
    ], &one("m.cpp"), "");
    run_case("w4_static_member_declared_only", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct TS { static int s; };\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nint rd() { return legacy::TS<int>::s; }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_alias_template", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct TT { void m(); };\ntemplate <class T> using AT = TT<T>;\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::AT<int> &a) { a.m(); }\n"),
    ], &one("m.cpp"), "");
    // namespace-scope function / variable template, declared only, used through an instantiation.
    run_case("w4_function_template_declared_only", &[
        ("h.h", "namespace legacy {\ntemplate <class T> void ft(T);\nextern template void ft<int>(int);\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::ft(1); }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_variable_template_declared_only", &[
        ("h.h", "namespace legacy {\ntemplate <class T> extern T vt;\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nint use() { return legacy::vt<int>; }\n"),
    ], &one("m.cpp"), "");
    // explicit specialisations pinned by S2 while the primary moves (09 S7 'iff').
    run_case("w4_explicit_class_spec_s2", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct EP {};\ntemplate <> struct EP<int> { void missing(); };\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::EP<int> &e) { e.missing(); }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_explicit_class_spec_s2_separate", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct EP {};\n}\n"),
        ("s.h", "#include \"h.h\"\nnamespace legacy {\ntemplate <> struct EP<int> { void missing(); };\n}\n"),
        ("m.cpp", "#include \"s.h\"\nvoid use(legacy::EP<int> &e) { e.missing(); }\n"),
    ], &one("m.cpp"), "");
    run_case("w4_explicit_function_spec_s2", &[
        ("h.h", "namespace legacy {\ntemplate <class T> void fs(T) {}\ntemplate <> void fs<int>(int);\nstruct Mine {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use() { legacy::fs(1); }\n"),
    ], &one("m.cpp"), "");
    // a hidden friend declared only and used (S2 on a non-member inside a class).
    run_case("hidden_friend_declared_only", &[
        ("h.h", "namespace legacy {\nstruct Mine { friend void hf(Mine &); };\nstruct Other {};\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid use(legacy::Mine &m) { hf(m); }\n"),
    ], &one("m.cpp"), "");
}

#[test]
fn zzc_rows_of() {
    // explicit instantiations written in an owned block of a dependency's templates (S1):
    // these declare nothing (Kiln §19.1) — are they members?
    run_case("rows_explicit_inst_function", &[
        ("dep/dep.h", "namespace legacy {\ntemplate <class T> void ft(T) {}\n}\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate void ft<int>(int);\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    run_case("rows_explicit_inst_member", &[
        ("dep/dep.h", "namespace legacy {\ntemplate <class T> struct S { void m() {} static int sm; };\ntemplate <class T> int S<T>::sm = 0;\n}\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate void S<long>::m();\ntemplate int S<long>::sm;\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    run_case("rows_explicit_inst_variable", &[
        ("dep/dep.h", "namespace legacy {\ntemplate <class T> T vv = T();\n}\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate int vv<int>;\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    run_case("rows_explicit_inst_class", &[
        ("dep/dep.h", "namespace legacy {\ntemplate <class T> struct S { void m() {} };\n}\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate struct S<long>;\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    // the same, of an owned template the policy keeps.
    run_case("rows_explicit_inst_function_owned_stay", &[
        ("h.h", "namespace legacy {\ntemplate <class T> void ft(T) {}\n}\n"),
        ("c.cpp", "#include \"h.h\"\nnamespace legacy {\ntemplate void ft<int>(int);\nstruct Mine {};\n}\nvoid u() { legacy::ft(1); }\n"),
    ], &one("c.cpp"), "stay legacy::ft\n");
    // member template, out-of-line definition, of a dependency's class template.
    run_case("rows_member_template_ool_dep", &[
        ("dep/dep.h", "namespace legacy {\ntemplate <class T> struct DT { template <class U> void g(U); };\nstruct D { template <class U> void h(U); };\n}\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate <class T> template <class U> void DT<T>::g(U) {}\ntemplate <class U> void D::h(U) {}\ntemplate <> void D::h<int>(int) {}\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    // a repeated explicit specialisation declaration (two rows under one DeclId).
    run_case("rows_repeated_spec_decl", &[
        ("dep/dep.h", "namespace legacy {\ntemplate <class T> struct Q {};\n}\n"),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate <> struct Q<int>;\nstruct Mine {};\ntemplate <> struct Q<int>;\nstruct Mine2 {};\ntemplate <> struct Q<int> {};\n}\n"),
    ], &one("c.cpp"), "");
}

// --- Q4: SF2' ---------------------------------------------------------------------

fn fold_err(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])]) {
    let fx = Fixture::build(tag, files, obs);
    for (i, (d, bytes)) in fx.shards.items.iter().enumerate() {
        let s = Shard::from_bytes(bytes).unwrap();
        eprintln!("[{tag}] shard {i} {d}: status={:?} errors={} warnings? msg={:?}", s.outcome.status, s.outcome.errors, s.outcome.message);
    }
    match fx.fold_with(&mut FoldOptions::new(rule())) {
        Ok(out) => {
            dump_all(&fx, &out, files, tag);
            eprintln!("VERDICT {tag}: FOLD OK");
        }
        Err(e) => eprintln!("VERDICT {tag}: FOLD ERROR <<{e}>> {e:?}"),
    }
}

#[test]
fn zzc_sf2() {
    fold_err("sf2_global_incomplete", &[
        ("nc.h", "namespace legacy {\nclass NonCopyable { public: NonCopyable() {} private: NonCopyable(const NonCopyable &); };\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\nlegacy::NonCopyable g_nc; legacy::Mine g_m;\n"),
        ("b.cpp", "int broken = not_declared_anywhere;\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])]);
    // a warning only: must fold.
    fold_err("sf2_warning_only", &[
        ("nc.h", "namespace legacy {\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\n#warning this is a warning\nint f() { int x; return x; }\n"),
    ], &[("a.cpp", &[][..])]);
    // #error: a user error diagnostic.
    fold_err("sf2_hash_error", &[
        ("nc.h", "namespace legacy {\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\n#error stop here\n"),
    ], &[("a.cpp", &[][..])]);
    // a missing include (fatal error).
    fold_err("sf2_missing_include", &[
        ("nc.h", "namespace legacy {\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\n#include \"does_not_exist.h\"\n"),
    ], &[("a.cpp", &[][..])]);
    // an error in a read-only header only.
    fold_err("sf2_error_in_readonly", &[
        ("dep/bad.h", "int bad = undeclared_in_dep;\n"),
        ("nc.h", "namespace legacy {\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"bad.h\"\n#include \"nc.h\"\n"),
    ], &[("a.cpp", &[][..])]);
    // two observers see the same declared-only member; one complete, one incomplete
    // (an unresolved dependent member call; no error diagnostic).
    fold_err("sf2_same_member_one_incomplete", &[
        ("nc.h", "namespace legacy {\nstruct Ov { void f(int); void f(double); template <class T> void g(T t) { f(t); } };\nstruct NC { NC() {} private: NC(const NC &); };\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\nvoid h() { legacy::NC n; (void)n; }\n"),
        ("b.cpp", "#include \"nc.h\"\ntemplate <class T> int dep_conv(T &t) { return t.operator int(); }\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])]);
    fold_err("sf2_same_member_one_incomplete_ba", &[
        ("nc.h", "namespace legacy {\nstruct Ov { void f(int); void f(double); template <class T> void g(T t) { f(t); } };\nstruct NC { NC() {} private: NC(const NC &); };\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\nvoid h() { legacy::NC n; (void)n; }\n"),
        ("b.cpp", "#include \"nc.h\"\ntemplate <class T> int dep_conv(T &t) { return t.operator int(); }\n"),
    ], &[("b.cpp", &[][..]), ("a.cpp", &[][..])]);
    // the complete observer alone: NC must not be pinned.
    fold_err("sf2_same_member_complete_only", &[
        ("nc.h", "namespace legacy {\nstruct Ov { void f(int); void f(double); template <class T> void g(T t) { f(t); } };\nstruct NC { NC() {} private: NC(const NC &); };\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"nc.h\"\nvoid h() { legacy::NC n; (void)n; }\n"),
    ], &[("a.cpp", &[][..])]);
}

// --- Q3: MF2' ---------------------------------------------------------------------

#[test]
fn zzc_mf2_scaling() {
    for n in [10usize, 1600, 6400] {
        let mut src = String::from("#include <vector>\n#include <map>\n#include <string>\n#include <iostream>\n#include <algorithm>\n#include <functional>\n");
        for i in 0..200 { src.push_str(&format!("#define ZZ_MACRO_{i} {i}\n")); }
        for i in 0..n { src.push_str(&format!("namespace legacy {{ struct S{i} {{ int v; }}; }}\n")); }
        src.push_str("int main() { return 0; }\n");
        let tree = Tree::new(&common::work_root(), &format!("zzc_cost_{n}"), &[("a.cpp", src.as_bytes())]).unwrap();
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
                let mut res = (std::time::Duration::ZERO, std::time::Duration::ZERO, std::time::Duration::MAX);
                let _ = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                    let parse_t = t0.elapsed();
                    let subject_path = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                    let t1 = std::time::Instant::now();
                    let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                    let input = slip_digest::Input { ast: unit.ast(), sm: unit.sm(), subject_path: &subject_path };
                    let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                    let dig_t = t1.elapsed();
                    let mut best = std::time::Duration::MAX;
                    for _ in 0..3 {
                        let t2 = std::time::Instant::now();
                        let _f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path).unwrap();
                        best = best.min(t2.elapsed());
                    }
                    res = (parse_t, dig_t, best);
                })
                .unwrap();
                res
            })
            .unwrap()
            .join()
            .unwrap();
        eprintln!("MF2c openings {n}: parse {:.3}s digest {:.3}s facts(best of 3) {:.4}s = {:.2}% of parse, {:.2}% of parse+digest",
            parse_t.as_secs_f64(), dig_t.as_secs_f64(), ext_t.as_secs_f64(),
            100.0 * ext_t.as_secs_f64() / parse_t.as_secs_f64(),
            100.0 * ext_t.as_secs_f64() / (parse_t + dig_t).as_secs_f64());
    }
}

#[test]
fn zzc_mf2_nostd() {
    for n in [1600usize, 6400, 25600] {
        let mut src = String::new();
        for i in 0..200 { src.push_str(&format!("#define ZZ_MACRO_{i} {i}\n")); }
        for i in 0..n { src.push_str(&format!("namespace legacy {{ struct S{i} {{ int v; }}; }}\n")); }
        src.push_str("int main() { return 0; }\n");
        let tree = Tree::new(&common::work_root(), &format!("zzc_nostd_{n}"), &[("a.cpp", src.as_bytes())]).unwrap();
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
                let mut res = (std::time::Duration::ZERO, std::time::Duration::ZERO, std::time::Duration::MAX);
                let _ = slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                    let parse_t = t0.elapsed();
                    let subject_path = |f: FileId| -> Vec<u8> { unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec) };
                    let t1 = std::time::Instant::now();
                    let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                    let input = slip_digest::Input { ast: unit.ast(), sm: unit.sm(), subject_path: &subject_path };
                    let d = slip_digest::digest(&input, &digest_options(&key_rules, &ro));
                    let dig_t = t1.elapsed();
                    let mut best = std::time::Duration::MAX;
                    for _ in 0..3 {
                        let t2 = std::time::Instant::now();
                        let _f = extract_facts_from_digest(unit, &d, &r, &ownership, &subject_path).unwrap();
                        best = best.min(t2.elapsed());
                    }
                    res = (parse_t, dig_t, best);
                })
                .unwrap();
                res
            })
            .unwrap()
            .join()
            .unwrap();
        eprintln!("MF2c-nostd openings {n}: parse {:.3}s digest {:.3}s facts(best of 3) {:.4}s = {:.2}% of parse, {:.2}% of parse+digest",
            parse_t.as_secs_f64(), dig_t.as_secs_f64(), ext_t.as_secs_f64(),
            100.0 * ext_t.as_secs_f64() / parse_t.as_secs_f64(),
            100.0 * ext_t.as_secs_f64() / (parse_t + dig_t).as_secs_f64());
    }
}

#[test]
fn zzc_internal_key_collision() {
    // a read-only static helper in one observer, an unrelated owned static helper of the same
    // name in another: one key for two TU-local entities?
    run_case("internal_same_name_two_tus", &[
        ("dep/dep.h", "namespace legacy {\nstatic void helper() {}\n}\n"),
        ("a.cpp", "#include \"dep.h\"\nvoid ua() { legacy::helper(); }\n"),
        ("b.cpp", "namespace legacy {\nstatic void helper() {}\nstruct Mine { void g() { helper(); } };\n}\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])], "");
    // two owned static helpers of one name in two TUs; the policy keeps one by name.
    run_case("internal_same_name_policy", &[
        ("a.cpp", "namespace legacy {\nstatic int helper() { return 1; }\nstruct A { int g() { return helper(); } };\n}\n"),
        ("b.cpp", "namespace legacy {\nstatic int helper() { return 2; }\nstruct B { int g() { return helper(); } };\n}\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])], "stay legacy::helper()\n");
}
