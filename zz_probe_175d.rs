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
                let of = OwnershipFact::from_bytes(pl).unwrap();
                for ent in of.entities {
                    m.insert(ent.key, (format!("{}{}", ent.name, if ent.dependency { " [dep]" } else { "" }), ent.dependency));
                }
                for ent in of.local {
                    let f = String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap_or("").to_owned();
                    m.insert(slip_model::migrate::local_unit_key(&ent.key, &blob.file), (format!("{}@{}{}", ent.name, f, if ent.dependency { " [dep]" } else { "" }), ent.dependency));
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
    for lk in &out.stay_set.local_kept {
        eprintln!("[{tag}] local_kept {} in {}", name(&slip_model::migrate::local_unit_key(&lk.key, &lk.file)), String::from_utf8_lossy(&lk.file).rsplit('/').next().unwrap_or(""));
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

// ===================================================================================
// Re-check d (FR3): rounds with --on-refusal pin, then the rewriter on the final round.

fn run_rounds(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> String {
    let fx = Fixture::build(tag, files, obs);
    let mut pins: Vec<Digest> = Vec::new();
    let mut out_final = None;
    let mut history = String::new();
    for round in 1..=4 {
        let mut opts = FoldOptions::new(rule());
        opts.policy = Policy::parse(policy).unwrap();
        opts.pins = pins.clone();
        let out = match fx.fold_with(&mut opts) {
            Ok(o) => o,
            Err(e) => {
                let v = format!("{tag}: round {round} FOLD ERROR {e}");
                eprintln!("VERDICT {v}");
                return v;
            }
        };
        let mut new_pins: Vec<Digest> = Vec::new();
        let mut nref = 0;
        for p in out.file_parts.values() {
            for b in &p.blocks {
                for r in &b.refusals {
                    nref += 1;
                    if r.pins.is_empty() {
                        history.push_str(&format!(" r{round}:EMPTY-PIN-{:?}", r.kind));
                    }
                    for k in &r.pins {
                        if !pins.contains(k) && !new_pins.contains(k) {
                            new_pins.push(*k);
                        }
                    }
                }
            }
        }
        history.push_str(&format!(" r{round}:refusals={nref},newpins={}", new_pins.len()));
        eprintln!("[{tag}] ---- round {round}: refusals={nref} new pins={}", new_pins.len());
        dump_all(&fx, &out, files, &format!("{tag}#r{round}"));
        if nref == 0 {
            out_final = Some(out);
            break;
        }
        if new_pins.is_empty() {
            let v = format!("{tag}: NO CONVERGENCE{history}");
            eprintln!("VERDICT {v}");
            return v;
        }
        pins.extend(new_pins);
    }
    let Some(out) = out_final else {
        let v = format!("{tag}: NO CONVERGENCE in 4 rounds{history}");
        eprintln!("VERDICT {v}");
        return v;
    };
    let (pre_ok, post_ok, diag, conflict) = post_image(&fx, &out, files, obs, tag, false);
    let mut extra = String::new();
    if conflict {
        let (_, post_r, diag_r, _) = post_image(&fx, &out, files, obs, tag, true);
        let first_r = diag_r.lines().find(|l| l.contains("error")).unwrap_or("").to_owned();
        let first_r = first_r.rsplit("zz_post_r/").next().unwrap_or("").to_owned();
        extra = format!(" VIEW-CONFLICT post_if_renamed={post_r} {first_r}");
    }
    let first = diag.lines().find(|l| l.contains("error")).unwrap_or("").to_owned();
    let first = first.rsplit("zz_post/").next().unwrap_or("").to_owned();
    let v = format!("{tag}: pre={pre_ok} post={post_ok}{history}{extra} {first}");
    eprintln!("VERDICT {v}");
    v
}

const DEP_S: &str = "namespace legacy {\ntemplate <class T> struct S { void m() {} static int sm; template <class U> void mt(U) {} };\ntemplate <class T> int S<T>::sm = 0;\ntemplate <class T> void ft(T) {}\ntemplate <class T> T vv = T();\nnamespace n {\ntemplate <class T> struct NS { void m() {} };\ntemplate <class T> void nf(T) {}\n}\ntemplate <class T> struct O { struct I { void g() {} static int s; template <class U> void h(U) {} }; };\ntemplate <class T> int O<T>::I::s = 0;\n}\n";

#[test]
fn zzd_q1_explicit_inst() {
    // extern template at member level (dependency templates, S1).
    run_rounds("ei_extern_member_level", &[
        ("dep/dep.h", DEP_S),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nextern template struct S<int>;\nextern template void S<long>::m();\nextern template int S<long>::sm;\nextern template void ft<int>(int);\nextern template int vv<int>;\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    // extern template / template at namespace scope of a nested namespace.
    run_rounds("ei_nested_ns_dep", &[
        ("dep/dep.h", DEP_S),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\nnamespace n {\nextern template struct NS<int>;\ntemplate void nf<int>(int);\nextern template void NS<long>::m();\nstruct In {};\n}\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    run_rounds("ei_nested_ns_owned_stay", &[
        ("h.h", "namespace legacy {\nnamespace n {\ntemplate <class T> struct NS { void m() {} };\n}\n}\n"),
        ("c.cpp", "#include \"h.h\"\nnamespace legacy {\nnamespace n {\nextern template struct NS<int>;\nstruct In {};\n}\nstruct Mine {};\n}\nvoid u() { legacy::n::NS<int> x; x.m(); }\n"),
    ], &one("c.cpp"), "stay legacy::n::NS\n");
    run_rounds("ei_nested_ns_owned_move", &[
        ("h.h", "namespace legacy {\nnamespace n {\ntemplate <class T> struct NS { void m() {} };\n}\n}\n"),
        ("c.cpp", "#include \"h.h\"\nnamespace legacy {\nnamespace n {\nextern template struct NS<int>;\nstruct In {};\n}\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    // explicit instantiation of members of a nested class of a class template.
    run_rounds("ei_nested_class_member", &[
        ("dep/dep.h", DEP_S),
        ("c.cpp", "#include \"dep.h\"\nnamespace legacy {\ntemplate void O<int>::I::g();\ntemplate int O<int>::I::s;\ntemplate struct O<long>::I;\ntemplate void O<char>::I::h<int>(int);\nextern template void O<short>::I::g();\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    // the same shapes in an #include at member level, and in a macro.
    run_rounds("ei_in_include_and_macro", &[
        ("dep/dep.h", DEP_S),
        ("ei.inc", "extern template void O<int>::I::g();\ntemplate long vv<long>;\n"),
        ("c.cpp", "#include \"dep.h\"\n#define EI(T) template void S<T>::m();\nnamespace legacy {\n#include \"ei.inc\"\nEI(char)\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
    // an explicit instantiation written at file scope with a qualified name.
    run_rounds("ei_global_qualified_dep", &[
        ("dep/dep.h", DEP_S),
        ("c.cpp", "#include \"dep.h\"\ntemplate struct legacy::S<short>;\nextern template void legacy::O<int>::I::g();\nnamespace legacy {\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "");
}

#[test]
fn zzd_q1_specs() {
    // partial specialisation pinned by S2 (through an instantiation), primary in another file.
    run_rounds("pspec_s2_primary_elsewhere", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct P {};\nstruct Mine {};\n}\n"),
        ("s.h", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> struct P<T *> { void miss(); };\nstruct Mine2 {};\n}\n"),
        ("m.cpp", "#include \"s.h\"\nvoid u(legacy::P<int *> &p) { p.miss(); }\n"),
    ], &one("m.cpp"), "");
    // the reverse: the primary pinned (policy), the partial specialisation in another file.
    run_rounds("pspec_primary_pinned", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct P {};\nstruct Mine {};\n}\n"),
        ("s.h", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> struct P<T *> { int v; };\nstruct Mine2 {};\n}\n"),
        ("m.cpp", "#include \"s.h\"\nint u(legacy::P<int *> &p) { return p.v; }\n"),
    ], &one("m.cpp"), "stay legacy::P\n");
    // the partial specialisation pinned by S1 (read-only text), the primary owned.
    run_rounds("pspec_s1_pins_primary", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct P {};\nstruct Mine {};\n}\n"),
        ("dep/s.h", "namespace legacy {\ntemplate <class T> struct P<T *> { int v; };\n}\n"),
        ("o.h", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> struct P<T &> { int w; };\nstruct Mine3 {};\n}\n"),
        ("m.cpp", "#include \"o.h\"\n#include \"s.h\"\nint u(legacy::P<int *> &p, legacy::P<int &> &q) { return p.v + q.w; }\n"),
    ], &one("m.cpp"), "");
    // explicit specialisation of a member function of a class template, declared only and used.
    run_rounds("member_spec_declared_only", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct S { void m() {} };\nstruct Mine {};\n}\n"),
        ("s.cpp", "#include \"h.h\"\nnamespace legacy {\ntemplate <> void S<int>::m();\nstruct Mine2 {};\n}\nvoid u(legacy::S<int> &s) { s.m(); }\n"),
    ], &one("s.cpp"), "");
    // the same, defined, the class template pinned by policy.
    run_rounds("member_spec_defined_pinned", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct S { void m() {} };\nstruct Mine {};\n}\n"),
        ("s.cpp", "#include \"h.h\"\nnamespace legacy {\ntemplate <> void S<int>::m() {}\nstruct Mine2 {};\n}\n"),
    ], &one("s.cpp"), "stay legacy::S\n");
    // variable template partial specialisation, extern (external linkage), declared only.
    run_rounds("vt_partial_extern", &[
        ("h.h", "namespace legacy {\ntemplate <class T> extern int vt;\nstruct Mine {};\n}\n"),
        ("s.h", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> extern int vt<T *>;\nstruct Mine2 {};\n}\n"),
        ("m.cpp", "#include \"s.h\"\nint u() { return legacy::vt<int *>; }\n"),
    ], &one("m.cpp"), "");
    // constexpr variable template (internal linkage) with a partial specialisation elsewhere.
    run_rounds("vt_partial_constexpr_pinned", &[
        ("h.h", "namespace legacy {\ntemplate <class T> constexpr int cv = 0;\nstruct Mine {};\n}\n"),
        ("s.h", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> constexpr int cv<T *> = 1;\nstruct Mine2 {};\n}\n"),
        ("m.cpp", "#include \"s.h\"\nstatic_assert(legacy::cv<int *> == 1);\n"),
    ], &one("m.cpp"), "stay legacy::cv\n");
    run_rounds("vt_partial_inline_constexpr_pinned", &[
        ("h.h", "namespace legacy {\ntemplate <class T> inline constexpr int cv = 0;\nstruct Mine {};\n}\n"),
        ("s.h", "#include \"h.h\"\nnamespace legacy {\ntemplate <class T> inline constexpr int cv<T *> = 1;\nstruct Mine2 {};\n}\n"),
        ("m.cpp", "#include \"s.h\"\nstatic_assert(legacy::cv<int *> == 1);\n"),
    ], &one("m.cpp"), "stay legacy::cv\n");
    // a primary with many dependents: one S1 specialisation pins primary and every sibling.
    let mut many = String::from("#include \"h.h\"\nnamespace legacy {\n");
    for i in 0..20 { many.push_str(&format!("struct T{i} {{}};\ntemplate <> struct Tr<T{i}> {{ static const int v = {i}; }};\n")); }
    many.push_str("}\n");
    let many: &'static str = Box::leak(many.into_boxed_str());
    run_rounds("s7_many_dependents", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct Tr {};\n}\n"),
        ("dep/d.h", "namespace legacy {\ntemplate <> struct Tr<int> { static const int v = -1; };\n}\n"),
        ("s.h", many),
        ("m.cpp", "#include \"s.h\"\n#include \"d.h\"\nstatic_assert(legacy::Tr<int>::v == -1 && legacy::Tr<legacy::T3>::v == 3);\n"),
    ], &one("m.cpp"), "");
}

#[test]
fn zzd_q1_friends() {
    // hidden friend defined (at namespace scope) in one TU, declared only in the class in another.
    run_rounds("hf_defined_one_tu", &[
        ("h.h", "namespace legacy {\nstruct Mine { friend void hf(Mine &); };\n}\n"),
        ("a.cpp", "#include \"h.h\"\nnamespace legacy {\nvoid hf(Mine &) {}\n}\n"),
        ("b.cpp", "#include \"h.h\"\nvoid u(legacy::Mine &m) { hf(m); }\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])], "");
    // a friend redeclared at namespace scope, declared only everywhere (S2), in a separate block.
    run_rounds("hf_ns_redeclared_declared_only", &[
        ("h.h", "namespace legacy {\nstruct Mine { friend constexpr int hf(Mine); };\n}\n"),
        ("f.h", "#include \"h.h\"\nnamespace legacy {\nconstexpr int hf(Mine);\nstruct Other {};\n}\n"),
        ("b.cpp", "#include \"f.h\"\nvoid u(legacy::Mine m) { hf(m); }\n"),
    ], &one("b.cpp"), "");
    // the class pinned, the friend function defined at namespace scope in another block (moves?).
    run_rounds("friend_class_pinned_fn_moves", &[
        ("h.h", "namespace legacy {\nstruct Mine { friend constexpr int hf(Mine); };\n}\n"),
        ("f.h", "#include \"h.h\"\nnamespace legacy {\nconstexpr int hf(Mine) { return 7; }\nstruct Other {};\n}\n"),
        ("b.cpp", "#include \"f.h\"\nstatic_assert(hf(legacy::Mine{}) == 7);\n"),
    ], &one("b.cpp"), "stay legacy::Mine\n");
    // the function pinned, the class moves.
    run_rounds("friend_fn_pinned_class_moves", &[
        ("h.h", "namespace legacy {\nstruct Mine { friend constexpr int hf(Mine); };\n}\n"),
        ("f.h", "#include \"h.h\"\nnamespace legacy {\nconstexpr int hf(Mine) { return 7; }\nstruct Other {};\n}\n"),
        ("b.cpp", "#include \"f.h\"\nstatic_assert(hf(legacy::Mine{}) == 7);\n"),
    ], &one("b.cpp"), "stay legacy::hf(legacy::Mine)\n");
    // friend function template, declared only, used.
    run_rounds("friend_fn_template_declared_only", &[
        ("h.h", "namespace legacy {\nstruct Mine { template <class T> friend void ft(Mine &, T); };\nstruct Other {};\n}\n"),
        ("b.cpp", "#include \"h.h\"\nvoid u(legacy::Mine &m) { ft(m, 1); }\n"),
    ], &one("b.cpp"), "");
    run_rounds("friend_fn_template_defined", &[
        ("h.h", "namespace legacy {\nstruct Mine { template <class T> friend void ft(Mine &, T) {} };\nstruct Other {};\n}\n"),
        ("b.cpp", "#include \"h.h\"\nvoid u(legacy::Mine &m) { ft(m, 1); }\n"),
    ], &one("b.cpp"), "");
    // friend of a class template, declared only, used.
    run_rounds("friend_in_class_template_declared_only", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct TM { friend void tf(TM &); };\nstruct Other {};\n}\n"),
        ("b.cpp", "#include \"h.h\"\nvoid u(legacy::TM<int> &m) { tf(m); }\n"),
    ], &one("b.cpp"), "");
}

#[test]
fn zzd_q1_views() {
    // WA2 with three observers: member level, file scope, inside a nested namespace.
    run_rounds("wa2_three_obs", &[
        ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
        ("h1.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine { legacy::Y y; };\n}\n"),
        ("h3.h", "namespace legacy {\nnamespace n {\n#include \"x.h\"\nstruct In { legacy::Y y; };\n}\nstruct Mine3 {};\n}\n"),
        ("m.cpp", "#include \"h1.h\"\n"),
        ("n.cpp", "#include \"x.h\"\nnamespace legacy { struct Z { Y y; }; }\n"),
        ("k.cpp", "#include \"h3.h\"\nlegacy::n::legacy::Y g;\n"),
    ], &[("m.cpp", &[][..]), ("n.cpp", &[][..]), ("k.cpp", &[][..])], "");
    run_rounds("wa2_three_obs_stayer", &[
        ("x.h", "namespace legacy {\nvoid sfn();\nstruct Y {};\n}\n"),
        ("h1.h", "namespace legacy {\n#include \"x.h\"\nstruct Mine {};\n}\n"),
        ("h3.h", "namespace legacy {\nnamespace n {\n#include \"x.h\"\nstruct In {};\n}\nstruct Mine3 {};\n}\n"),
        ("m.cpp", "#include \"h1.h\"\nvoid u1() { legacy::legacy::sfn(); }\n"),
        ("n.cpp", "#include \"x.h\"\nvoid u2() { legacy::sfn(); }\n"),
        ("k.cpp", "#include \"h3.h\"\nvoid u3() { legacy::n::legacy::sfn(); }\n"),
    ], &[("m.cpp", &[][..]), ("n.cpp", &[][..]), ("k.cpp", &[][..])], "");
    // one TU includes x.h twice: at file scope and at member level (no include guard).
    run_rounds("wa2_one_tu_two_views", &[
        ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
        ("m.cpp", "#include \"x.h\"\nnamespace legacy {\n#include \"x.h\"\nstruct Mine { Y a; legacy::Y b; };\n}\nlegacy::Y g1;\nlegacy::legacy::Y g2;\n"),
    ], &one("m.cpp"), "");
    // the same header included at file scope and inside a foreign (non --from) namespace.
    run_rounds("view_inside_foreign_ns", &[
        ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
        ("m.cpp", "#include \"x.h\"\nlegacy::Y g1;\n"),
        ("n.cpp", "namespace other {\n#include \"x.h\"\n}\nother::legacy::Y g2;\n"),
    ], &[("m.cpp", &[][..]), ("n.cpp", &[][..])], "");
    run_rounds("view_inside_foreign_ns_one_tu", &[
        ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
        ("m.cpp", "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\nlegacy::Y g1;\nother::legacy::Y g2;\n"),
    ], &one("m.cpp"), "");
    // an owned header included twice in one TU under different macros.
    run_rounds("twice_one_tu_macros", &[
        ("x.h", "namespace legacy {\n#ifdef FIRST\nvoid sfn();\n#else\nstruct Y {};\n#endif\n}\n"),
        ("m.cpp", "#define FIRST\n#include \"x.h\"\n#undef FIRST\n#include \"x.h\"\nvoid u() { legacy::sfn(); legacy::Y y; (void)y; }\n"),
    ], &one("m.cpp"), "");
    run_rounds("twice_one_tu_macros_no_cond", &[
        ("x.h", "namespace legacy {\nDECL\n}\n"),
        ("m.cpp", "#define DECL void sfn();\n#include \"x.h\"\n#undef DECL\n#define DECL struct Y {};\n#include \"x.h\"\nvoid u() { legacy::sfn(); legacy::Y y; (void)y; }\n"),
    ], &one("m.cpp"), "");
    run_rounds("xmacro_member_level_twice", &[
        ("list.def", "X(fa)\nX(fb)\n"),
        ("h.h", "namespace legacy {\n#define X(n) void n();\n#include \"list.def\"\n#undef X\n#define X(n) struct n##_t {};\n#include \"list.def\"\n#undef X\n}\n"),
        ("m.cpp", "#include \"h.h\"\nvoid u() { legacy::fa(); legacy::fb_t t; (void)t; }\n"),
    ], &one("m.cpp"), "");
}

#[test]
fn zzd_q1_local() {
    // one TU-local entity whose first declaration differs between TUs (read-only in one).
    run_rounds("local_first_decl_differs", &[
        ("dep/h1.h", "namespace legacy {\nnamespace {\nstruct U;\n}\n}\n"),
        ("h2.h", "namespace legacy {\nnamespace {\nstruct U { int x; };\n}\nstruct Mine {};\n}\n"),
        ("a.cpp", "#include \"h1.h\"\n#include \"h2.h\"\nint ua() { legacy::U u{}; return u.x; }\n"),
        ("b.cpp", "#include \"h2.h\"\nint ub() { legacy::U u{}; return u.x; }\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])], "");
    // the same name TU-local in two TUs: a read-only one in a.cpp, an owned one in b.cpp.
    run_rounds("local_same_name_ro_vs_owned", &[
        ("dep/dep.h", "namespace legacy {\nnamespace { struct U { int x; }; }\n}\n"),
        ("a.cpp", "#include \"dep.h\"\nnamespace legacy {\nstruct A { U u; };\n}\n"),
        ("b.cpp", "namespace legacy {\nnamespace { struct U { int y; }; }\nstruct B { U u; };\n}\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])], "");
    // an owned header with a TU-local, included by two TUs: one blob, one key; pinned in one TU.
    run_rounds("local_header_two_tus", &[
        ("h.h", "namespace legacy {\nstatic int helper() { return 1; }\nstruct Mine {};\n}\n"),
        ("dep/d.h", "namespace legacy {\nstatic int helper();\n}\n"),
        ("a.cpp", "#include \"d.h\"\n#include \"h.h\"\nint ua() { return legacy::helper(); }\n"),
        ("b.cpp", "#include \"h.h\"\nint ub() { return legacy::helper(); }\n"),
    ], &[("a.cpp", &[][..]), ("b.cpp", &[][..])], "");
}

#[test]
fn zzd_q2_unit_unknown() {
    // explicit specialisation written at file scope with a qualified name; primary pinned.
    run_rounds("uu_global_explicit_spec_pinned", &[
        ("h.h", "namespace legacy {\ntemplate <class T> struct P {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\ntemplate <> struct legacy::P<int> { int v; };\nnamespace legacy {\nstruct Mine {};\n}\n"),
    ], &one("c.cpp"), "stay legacy::P\n");
    run_rounds("uu_global_explicit_fn_spec_s2", &[
        ("h.h", "namespace legacy {\ntemplate <class T> void fs(T) {}\n}\n"),
        ("c.cpp", "#include \"h.h\"\ntemplate <> void legacy::fs<int>(int);\nnamespace legacy {\nstruct Mine {};\n}\nvoid u() { legacy::fs(1); }\n"),
    ], &one("c.cpp"), "");
    // a namespace member defined at file scope with a qualified name, pinned by policy.
    run_rounds("uu_global_qualified_def", &[
        ("h.h", "namespace legacy {\nvoid g();\nstruct Mine {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid legacy::g() {}\n"),
    ], &one("c.cpp"), "stay legacy::g()\n");
    // a block-scope extern declaration (declares legacy::hook), declared only and used.
    run_rounds("uu_block_scope_extern", &[
        ("h.h", "namespace legacy {\ninline void g() { extern void hook(); hook(); }\nstruct Mine {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\n"),
    ], &one("c.cpp"), "");
    // a root opening written wholly by a macro, declaring a stayer.
    run_rounds("uu_macro_root_opening", &[
        ("h.h", "#define DECL_NS(n) namespace legacy { void n(); }\nDECL_NS(sfn)\nnamespace legacy {\nstruct Mine {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::sfn(); }\n"),
    ], &one("c.cpp"), "");
    // a root opening inside extern "C++".
    run_rounds("uu_extern_cxx_opening", &[
        ("h.h", "extern \"C++\" {\nnamespace legacy {\nvoid sfn();\nstruct Mine {};\n}\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::sfn(); }\n"),
    ], &one("c.cpp"), "");
    // WA3 shapes under #include and macros.
    run_rounds("uu_wa3_include", &[
        ("ft.inc", "template <class T> void ft(T);\nextern template void ft<int>(int);\ntemplate <class T> extern T vt;\n"),
        ("h.h", "namespace legacy {\n#include \"ft.inc\"\nstruct Mine {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nint u() { legacy::ft(1); return legacy::vt<int>; }\n"),
    ], &one("c.cpp"), "");
    run_rounds("uu_wa3_macro", &[
        ("h.h", "#define DECL_FT(n) template <class T> void n(T); extern template void n<int>(int);\n#define DECL_VT(n) template <class T> extern T n;\nnamespace legacy {\nDECL_FT(ft)\nDECL_VT(vt)\nstruct Mine {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nint u() { legacy::ft(1); return legacy::vt<int>; }\n"),
    ], &one("c.cpp"), "");
    run_rounds("uu_wa3_macro_ro", &[
        ("dep/mac.h", "#define DECL_FT(n) template <class T> void n(T); extern template void n<int>(int);\n"),
        ("h.h", "#include \"mac.h\"\nnamespace legacy {\nDECL_FT(ft)\nstruct Mine {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::ft(1); }\n"),
    ], &one("c.cpp"), "");
    // friend class / elaborated type specifier first declarations, pinned by policy.
    run_rounds("uu_friend_class_policy", &[
        ("h.h", "namespace legacy {\nstruct Mine { friend class Bar; };\n}\n"),
        ("c.cpp", "#include \"h.h\"\n"),
    ], &one("c.cpp"), "stay legacy::Bar\n");
    run_rounds("uu_elaborated_policy", &[
        ("h.h", "namespace legacy {\nvoid take(struct Fwd *);\nstruct Mine {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\n"),
    ], &one("c.cpp"), "stay legacy::Fwd\n");
    // the pre-image key repair: a function whose signature names a mapped type, declared only.
    run_rounds("uu_mapped_signature_s2", &[
        ("h.h", "namespace legacy {\nstruct Mine {};\nvoid hash_value(const Mine &);\nstruct Other {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::hash_value(legacy::Mine{}); }\n"),
    ], &one("c.cpp"), "");
    run_rounds("uu_mapped_signature_overloads", &[
        ("h.h", "namespace legacy {\nstruct Mine {};\nstruct Mine2 {};\nvoid hv(const Mine &);\nvoid hv(const Mine2 &);\ninline void hv(int) {}\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::hv(legacy::Mine{}); }\n"),
    ], &one("c.cpp"), "stay legacy::hv(const legacy::Mine2 &)\n");
    run_rounds("uu_mapped_signature_two_files", &[
        ("a.h", "namespace legacy {\nstruct Mine {};\nvoid hv(const Mine &);\n}\n"),
        ("b.h", "#include \"a.h\"\nnamespace legacy {\nvoid hv(const Mine &);\nstruct Other {};\n}\n"),
        ("c.cpp", "#include \"b.h\"\nvoid u() { legacy::hv(legacy::Mine{}); }\n"),
    ], &one("c.cpp"), "");
}

#[test]
fn zzd_q3_order() {
    let files: &[(&str, &str)] = &[
        ("h.h", "#pragma once\nnamespace legacy {\ntemplate <class T> struct P {};\ntemplate <class T> struct Q {};\nstruct Mine {};\n}\n"),
        ("s1.h", "#pragma once\n#include \"h.h\"\nnamespace legacy {\ntemplate <> struct P<int> { void miss(); };\ntemplate <class T> struct Q<T *> {};\nstruct M1 {};\n}\n"),
        ("s2.h", "#pragma once\n#include \"h.h\"\nnamespace legacy {\ntemplate <> struct P<long> {};\ntemplate <> struct Q<int> {};\nstruct M2 {};\n}\n"),
        ("a.cpp", "#include \"s1.h\"\nvoid ua(legacy::P<int> &p) { p.miss(); }\n"),
        ("b.cpp", "#include \"s2.h\"\n#include \"s1.h\"\n"),
        ("c.cpp", "#include \"s2.h\"\nlegacy::Q<int> qi;\n"),
    ];
    let obs: Vec<(&str, &[&str])> = ["a.cpp", "b.cpp", "c.cpp"].iter().map(|m| (*m, &[][..])).collect();
    let mut fx = Fixture::build("q3_order", files, &obs);
    let base = fx.shards.items.clone();
    let perms: [[usize; 3]; 4] = [[0, 1, 2], [2, 1, 0], [1, 2, 0], [0, 2, 1]];
    let mut roots = Vec::new();
    for (i, p) in perms.iter().enumerate() {
        fx.shards.items = p.iter().map(|&k| base[k].clone()).collect();
        let out = fx.fold_default();
        if i == 0 { dump_all(&fx, &out, files, "q3_order"); }
        let st: Vec<_> = out.stay_set.entries.iter().map(|e| (e.key, e.reasons.clone())).collect();
        eprintln!("[q3_order_{i}] root={} stay={} steps={}", out.root_digest, st.len(), out.fixed_point_steps);
        roots.push((out.root_digest, st));
    }
    let same = roots.windows(2).all(|w| w[0] == w[1]);
    eprintln!("VERDICT q3_order: identical={same}");
}

#[test]
fn zzd_extra() {
    // a header included twice in one TU; the first inclusion's member (an S1 class's owned
    // definition) is at the same span as the second's (a mover).
    run_rounds("twice_one_tu_s1_lost", &[
        ("dep/d.h", "namespace legacy {\nstruct D;\n}\n"),
        ("x.h", "namespace legacy {\nDECL\n}\n"),
        ("m.cpp", "#include \"d.h\"\n#define DECL struct D { int v; };\n#include \"x.h\"\n#undef DECL\n#define DECL struct Y {};\n#include \"x.h\"\nint f(legacy::D &d) { return d.v; }\n"),
    ], &one("m.cpp"), "");
    run_rounds("twice_one_tu_s1_kept_order", &[
        ("dep/d.h", "namespace legacy {\nstruct D;\n}\n"),
        ("x.h", "namespace legacy {\nDECL\n}\n"),
        ("m.cpp", "#include \"d.h\"\n#define DECL struct Y {};\n#include \"x.h\"\n#undef DECL\n#define DECL struct D { int v; };\n#include \"x.h\"\nint f(legacy::D &d) { return d.v; }\n"),
    ], &one("m.cpp"), "");
    // the pre-image key repair for a declaration written by a macro (two in one invocation).
    run_rounds("uu_mapped_signature_macro", &[
        ("h.h", "#define DECL2(T) void hv1(const T &); void hv2(const T &);\nnamespace legacy {\nstruct Mine {};\nDECL2(Mine)\nstruct Other {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::hv1(legacy::Mine{}); }\n"),
    ], &one("c.cpp"), "stay legacy::hv2(const legacy::Mine &)\n");
    run_rounds("uu_mapped_signature_ro_macro", &[
        ("dep/mac.h", "#define DECL2(T) void hv1(const T &); void hv2(const T &);\n"),
        ("h.h", "#include \"mac.h\"\nnamespace legacy {\nstruct Mine {};\nDECL2(Mine)\nstruct Other {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::hv1(legacy::Mine{}); }\n"),
    ], &one("c.cpp"), "stay legacy::hv2(const legacy::Mine &)\n");
    // constrained overloads with one display name, signature naming a mapped type.
    run_rounds("uu_mapped_signature_constrained", &[
        ("h.h", "namespace legacy {\nstruct Mine {};\ntemplate <class T> concept A = sizeof(T) == 1;\ntemplate <class T> concept B = sizeof(T) == 4;\ntemplate <class T> requires A<T> void cf(const Mine &, T);\ntemplate <class T> requires B<T> void cf(const Mine &, T);\nstruct Other {};\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { legacy::cf(legacy::Mine{}, 'c'); }\n"),
    ], &one("c.cpp"), "");
}

#[test]
fn zzd_mut() {
    // D4: a friend redeclared at namespace scope (declared only) is not hidden; S2 must pin it.
    run_rounds("mut_d4_friend_redeclared", &[
        ("h.h", "namespace legacy {\nstruct Mine { friend void ff(Mine); };\nvoid ff(Mine);\n}\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { ff(legacy::Mine{}); }\n"),
    ], &one("c.cpp"), "");
    // D7: an explicit instantiation and a declaration written by one macro expansion.
    run_rounds("mut_d7_macro_ei_and_decl", &[
        ("q.h", "namespace legacy {\ntemplate <class T> struct Q {};\n}\n"),
        ("m.cpp", "#include \"q.h\"\n#define M template struct Q<int>; struct Z {};\nnamespace legacy {\nM\n}\n"),
    ], &one("m.cpp"), "stay legacy::Q\n");
    // D8: an explicit instantiation two includes below a member-level #include.
    run_rounds("mut_d8_two_level_include", &[
        ("p.h", "namespace legacy {\ntemplate <class T> struct P {};\n}\n"),
        ("b.h", "template struct P<int>;\n"),
        ("a.h", "#include \"b.h\"\n"),
        ("m.cpp", "#include \"p.h\"\nnamespace legacy {\n#include \"a.h\"\nstruct Z {};\n}\n"),
    ], &one("m.cpp"), "stay legacy::P\n");
    run_rounds("mut_d4_friend_redeclared_ro", &[
        ("dep/ffdecl.h", "namespace legacy {\nvoid ff(struct Mine);\n}\n"),
        ("h.h", "namespace legacy {\nstruct Mine { friend void ff(Mine); };\n}\n#include \"ffdecl.h\"\n"),
        ("c.cpp", "#include \"h.h\"\nvoid u() { ff(legacy::Mine{}); }\n"),
    ], &one("c.cpp"), "");
    run_rounds("mut_d7_macro_member_ei", &[
        ("q.h", "namespace legacy {\ntemplate <class T> struct Q { void m() {} };\n}\n"),
        ("m.cpp", "#include \"q.h\"\n#define M template void Q<int>::m(); struct Z {};\nnamespace legacy {\nM\n}\n"),
    ], &one("m.cpp"), "stay legacy::Q\n");
    run_rounds("mut_d8_two_level_member_ei", &[
        ("p.h", "namespace legacy {\ntemplate <class T> struct P { void m() {} };\n}\n"),
        ("b.h", "template void P<int>::m();\n"),
        ("a.h", "#include \"b.h\"\n"),
        ("m.cpp", "#include \"p.h\"\nnamespace legacy {\n#include \"a.h\"\nstruct Z {};\n}\n"),
    ], &one("m.cpp"), "stay legacy::P\n");
}
