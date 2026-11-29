//! Rendered end-to-end checks of the namespace migration's fold (`docs/wp/WP-175.md`
//! fix round 4, `09-namespace-migration.md` §4, §5, §7 U4): each case parses its
//! observers, folds to convergence under `--on-refusal pin` (refusal pins added as S6
//! pins, at most four rounds), renders the post image with a reference rewriter of
//! `09` §5.1 M1/M3 and R7 requalification of the use sites the case marks, and asks
//! `clang++` to accept the pre and the post image of every observer.
//!
//! A case marks a use site `$(spelling|qualified-name)` (or `$(qualified-name)`): the
//! pre image writes `spelling`; the post image writes the name on the side its
//! entity's unit ended on (the leading `legacy` respelled `acme` for a mover), with a
//! leading `::` when the spelling was unqualified. The rewriter refuses to edit a
//! block whose observers read it two ways unless it stays (`09` §5.3 WA2), so a fold
//! that lets such a block move fails here even without a compiler.

#![allow(dead_code, unused, clippy::all)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BlockDecision, BlockDisposition, BlockRefusalKind, FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP,
    MembersFact, MigrateRule, OwnershipFact, Policy, StayReason,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{BlobSink, ObserverFacts, extract_facts, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

#[derive(Default)]
struct Store {
    blobs: BTreeMap<Digest, Vec<u8>>,
}

impl BlobSink for Store {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.blobs.contains_key(id))
    }

    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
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

/// One use-site mark: its byte range in the pre image, the spelling written there, and
/// the qualified name of the entity it names.
struct Mark {
    lo: usize,
    hi: usize,
    spelling: String,
    name: String,
}

/// Strips `$(spelling|name)` marks from a case's source, returning the pre image and
/// the marks in pre-image offsets.
fn strip_marks(src: &str) -> (String, Vec<Mark>) {
    let mut out = String::new();
    let mut marks = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find("$(") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 2..];
        // The mark ends at its matching `)` (a name may carry a parameter list).
        let mut depth = 1usize;
        let j = after
            .char_indices()
            .find(|&(_, c)| {
                match c {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                depth == 0
            })
            .map(|(j, _)| j)
            .expect("unterminated mark");
        let body = &after[..j];
        let (spelling, name) = body.split_once('|').unwrap_or((body, body));
        let lo = out.len();
        out.push_str(spelling);
        marks.push(Mark {
            lo,
            hi: out.len(),
            spelling: spelling.to_owned(),
            name: name.to_owned(),
        });
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    (out, marks)
}

/// Per `(file, open_offset)`: the views `(namespace_path, in_included_root)` observed.
type Views = BTreeMap<(Vec<u8>, u64), BTreeSet<(Vec<Vec<u8>>, bool)>>;

struct Fixture {
    tree: Tree,
    store: Store,
    shards: BuiltShards,
    files_map: BTreeMap<Vec<u8>, Vec<u8>>,
    extracted: Vec<ObserverFacts>,
    /// `(relative path, pre image, marks)` per file.
    sources: Vec<(String, String, Vec<Mark>)>,
}

impl Fixture {
    fn build(name: &str, files: &[(&str, &str)], observers: &[(&str, &[&str])]) -> Fixture {
        let sources: Vec<(String, String, Vec<Mark>)> = files
            .iter()
            .map(|&(rel, src)| {
                let (pre, marks) = strip_marks(src);
                (rel.to_owned(), pre, marks)
            })
            .collect();
        let owned_files: Vec<(&str, &[u8])> =
            sources.iter().map(|(p, s, _)| (p.as_str(), s.as_bytes())).collect();
        let tree = Tree::new(&common::work_root(), name, &owned_files).expect("create tree");
        let root_str = tree.root().to_string_lossy().into_owned();
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: vec![format!("{root_str}/dep").into_bytes()],
            rebuilt: Vec::new(),
        };
        let mut files_map = BTreeMap::new();
        for (rel, src, _) in &sources {
            files_map.insert(format!("{root_str}/{rel}").into_bytes(), src.as_bytes().to_vec());
        }
        let mut store = Store::default();
        let mut items = Vec::new();
        let mut extracted = Vec::new();
        for &(main, extra_args) in observers {
            let obs = tree.observer(main, "c++20", extra_args);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            let r = rule();
            let own = ownership.clone();
            let obs_c = obs.clone();
            let (mut shard, facts) = std::thread::Builder::new()
                .stack_size(slip_digest::STACK_SIZE)
                .spawn(move || {
                    slip_kiln::parse_observer_with(
                        &obs_c,
                        slip_model::Phase::Map,
                        1,
                        opts,
                        |unit| {
                            let subject_path = |f: FileId| -> Vec<u8> {
                                unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec)
                            };
                            extract_facts(unit, &r, &own, &subject_path)
                        },
                    )
                })
                .expect("spawn thread")
                .join()
                .expect("join thread")
                .expect("parse observer");
            let facts = facts.expect("unit produced").expect("extract_facts succeeded");
            shard.facts = Some(publish_facts(&facts, &mut store).expect("publish_facts"));
            let bytes = shard.to_bytes();
            assert!(Shard::from_bytes(&bytes).unwrap().facts.is_some());
            items.push((obs.id, bytes));
            extracted.push(facts);
        }
        Fixture { tree, store, shards: BuiltShards { items }, files_map, extracted, sources }
    }

    fn path(&self, rel: &str) -> Vec<u8> {
        format!("{}/{rel}", self.tree.root().to_string_lossy()).into_bytes()
    }

    /// Display name -> pre-image key over every ownership fact (exact name first, then
    /// the name before its parameter list).
    fn names(&self) -> BTreeMap<String, Digest> {
        let mut m = BTreeMap::new();
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                    for ent in OwnershipFact::from_bytes(pl).unwrap().entities {
                        m.insert(ent.name, ent.key);
                    }
                }
            }
        }
        m
    }

    fn key(&self, name: &str) -> Digest {
        let names = self.names();
        if let Some(k) = names.get(name) {
            return *k;
        }
        let mut hits = names.iter().filter(|(n, _)| n.split('(').next() == Some(name));
        match (hits.next(), hits.next()) {
            (Some((_, k)), None) => *k,
            _ => panic!("no single entity named `{name}`; entities: {:?}", names.keys()),
        }
    }

    /// Per `(file, open_offset)`: the views `(namespace_path, in_included_root)` observed.
    fn views(&self) -> Views {
        let mut m: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
        for obs in &self.extracted {
            for (blob, _) in obs.blobs.values() {
                if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                    for op in MembersFact::from_bytes(pl).unwrap().openings {
                        m.entry((blob.file.clone(), op.open_offset))
                            .or_default()
                            .insert((op.namespace_path, op.in_included_root));
                    }
                }
            }
        }
        m
    }
}

/// One refusal seen in a round: file (relative), kind, pinned names.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    file: String,
    kind: BlockRefusalKind,
    pins: Vec<Digest>,
}

struct Done {
    fx: Fixture,
    out: FoldOutput,
    /// Refusals per round (the last round has none).
    rounds: Vec<Vec<Seen>>,
}

impl Done {
    fn stays(&self, name: &str) -> bool {
        self.out.stay_set.contains(&self.fx.key(name))
    }

    fn reasons(&self, name: &str) -> Vec<StayReason> {
        self.out.stay_set.get(&self.fx.key(name)).map(<[StayReason]>::to_vec).unwrap_or_default()
    }

    fn blocks(&self, rel: &str) -> &[BlockDecision] {
        self.out.file_parts.get(&self.fx.path(rel)).map_or(&[], |p| p.blocks.as_slice())
    }

    fn dispositions(&self, rel: &str) -> Vec<BlockDisposition> {
        self.blocks(rel).iter().map(|b| b.disposition).collect()
    }

    /// Whether `rel` had a refusal of any kind in `round` (a header written by a macro
    /// refuses `macro_body` before `include_split` is reached).
    fn refused_any(&self, round: usize, rel: &str) -> bool {
        self.rounds.get(round).is_some_and(|r| r.iter().any(|s| s.file == rel))
    }

    fn refused(&self, round: usize, rel: &str, kind: BlockRefusalKind) -> bool {
        self.rounds.get(round).is_some_and(|r| r.iter().any(|s| s.file == rel && s.kind == kind))
    }

    fn summary(&self) -> String {
        let names = self.fx.names();
        let by_key: BTreeMap<Digest, &String> = names.iter().map(|(n, k)| (*k, n)).collect();
        let mut s = String::new();
        for e in &self.out.stay_set.entries {
            let n = by_key.get(&e.key).map_or_else(|| format!("{}", e.key), |n| (*n).clone());
            let _ = writeln!(s, "stay {n} {:?}", e.reasons);
        }
        for (i, r) in self.rounds.iter().enumerate() {
            let _ = writeln!(s, "round {}: {r:?}", i + 1);
        }
        for (rel, _, _) in &self.fx.sources {
            for b in self.blocks(rel) {
                let _ = writeln!(
                    s,
                    "{rel}@{} {:?} runs={:?}",
                    b.open_offset,
                    b.disposition,
                    b.runs.iter().map(|r| (r.lo, r.hi)).collect::<Vec<_>>()
                );
            }
        }
        s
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

fn clang(cc: &Path, dir: &Path, main: &str, args: &[&str]) -> (bool, String) {
    let o = std::process::Command::new(cc)
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .args(args)
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .arg(dir.join(main))
        .output()
        .expect("run clang++");
    (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// The first occurrence of `legacy` in `hay` as a whole word not preceded by `::`.
fn find_root_word(hay: &[u8]) -> Option<usize> {
    let w = b"legacy";
    (0..hay.len().saturating_sub(w.len() - 1)).find(|&i| {
        &hay[i..i + w.len()] == w
            && (i == 0
                || !(hay[i - 1].is_ascii_alphanumeric() || matches!(hay[i - 1], b'_' | b':')))
            && hay.get(i + w.len()).is_none_or(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
    })
}

/// The reference rewriter: M1 renames a moving root opening, M3 wraps each stayer run of a
/// `Mixed` block by closing and reopening its chain of openings, and the marks are
/// requalified (R7). Panics on a block its observers read two ways that does not stay.
fn render(done: &Done, rel: &str, pre: &str, marks: &[Mark]) -> String {
    let fx = &done.fx;
    let p = fx.path(rel);
    let views = fx.views();
    let bytes = pre.as_bytes();
    let blocks = done.blocks(rel);
    let mut edits: Vec<(usize, usize, Vec<u8>, u8)> = Vec::new();
    let header = |b: &BlockDecision| bytes[b.open_offset as usize..b.body_lo as usize].to_vec();
    let contains = |o: &BlockDecision, c: &BlockDecision| {
        o.open_offset != c.open_offset && o.body_lo <= c.open_offset && c.close_offset <= o.body_hi
    };
    for b in blocks {
        let v = views.get(&(p.clone(), b.open_offset)).cloned().unwrap_or_default();
        let incs: BTreeSet<bool> = v.iter().map(|x| x.1).collect();
        assert!(
            v.len() <= 1 || b.disposition == BlockDisposition::AllStayers,
            "{rel}@{}: a block read two ways ({v:?}) must stay, not {:?}\n{}",
            b.open_offset,
            b.disposition,
            done.summary()
        );
        let is_root = !blocks.iter().any(|o| contains(o, b));
        let included = incs.contains(&true);
        if is_root && !included && b.disposition != BlockDisposition::AllStayers {
            let h = header(b);
            if let Some(i) = find_root_word(&h) {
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
                        && !included
                        && let Some(i) = find_root_word(&h)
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
    for m in marks {
        let moved = !done.out.stay_set.contains(&fx.key(&m.name));
        let full = m.name.split('(').next().unwrap_or(&m.name);
        // The declarator / use spelling: the name without any template arguments the
        // spelling leaves out.
        let base =
            if m.spelling.contains('<') { full } else { full.split('<').next().unwrap_or(full) };
        let name = if moved { base.replacen("legacy", "acme", 1) } else { base.to_owned() };
        let qualified = m.spelling.starts_with("legacy") || m.spelling.starts_with("::");
        let text = if qualified { name } else { format!("::{name}") };
        edits.push((m.lo, m.hi - m.lo, text.into_bytes(), 3));
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then(b.3.cmp(&a.3)));
    let mut out = bytes.to_vec();
    for (off, del, ins, _) in edits {
        out.splice(off..off + del, ins);
    }
    String::from_utf8(out).unwrap()
}

/// Folds `files` to convergence (refusal pins added as S6 pins) and checks the pre and
/// post images with clang when one is on `PATH`.
fn run(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> Done {
    let fx = Fixture::build(tag, files, obs);
    let mut pins: Vec<Digest> = Vec::new();
    let mut rounds = Vec::new();
    let mut last = None;
    let mut outs: Vec<FoldOutput> = Vec::new();
    for _ in 0..max_rounds() {
        let mut opts = FoldOptions::new(rule());
        opts.policy = Policy::parse(policy).unwrap();
        opts.pins.clone_from(&pins);
        let out = fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts)
            .unwrap_or_else(|e| panic!("{tag}: fold: {e}"));
        let mut seen = Vec::new();
        let mut fresh = Vec::new();
        for (file, part) in &out.file_parts {
            let rel = String::from_utf8_lossy(file)
                .strip_prefix(&format!("{}/", fx.tree.root().to_string_lossy()))
                .unwrap_or_default()
                .to_owned();
            for b in &part.blocks {
                for r in &b.refusals {
                    assert!(!r.pins.is_empty(), "{tag}: refusal without pins in {rel}");
                    seen.push(Seen { file: rel.clone(), kind: r.kind, pins: r.pins.clone() });
                    fresh.extend(r.pins.iter().filter(|k| !pins.contains(k)).copied());
                }
            }
        }
        check_no_runs_under_refused_root(tag, &out);
        let done = seen.is_empty();
        rounds.push(seen);
        if done {
            last = Some(out);
            break;
        }
        outs.push(out);
        assert!(!fresh.is_empty(), "{tag}: refusals that pin nothing new: {rounds:?}");
        fresh.sort();
        fresh.dedup();
        pins.extend(fresh);
    }
    let out = last.unwrap_or_else(|| panic!("{tag}: no convergence in max rounds: {rounds:?}"));
    let kinds: Vec<Vec<BlockRefusalKind>> =
        rounds.iter().map(|r| r.iter().map(|s| s.kind).collect()).collect();
    eprintln!("render {tag}: {} round(s), refusals per round {kinds:?}", rounds.len());
    let done = Done { fx, out, rounds };
    check_images(tag, &done, obs);
    done
}

fn check_images(tag: &str, done: &Done, obs: &[(&str, &[&str])]) {
    let root = done.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    let mut posts = Vec::new();
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(done, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
        let keep = std::path::Path::new("/Volumes/AgentWork/slip-helper/.build/review-175/h/images_f").join(tag);
        for (sub, text) in [("pre", pre.as_str()), ("post", post.as_str())] {
            let p = keep.join(sub).join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }
    let Some(cc) = compiler() else {
        assert!(std::env::var_os("SLIP_REQUIRE_ALL").is_none_or(|v| v != "1"), "no clang++");
        eprintln!("{tag}: no clang++ on PATH; images not compiled");
        return;
    };
    for &(main, args) in obs {
        let (ok, diag) = clang(&cc, &pre_dir, main, args);
        assert!(ok, "{tag}: the pre image of {main} does not compile:\n{diag}");
        let (ok, diag) = clang(&cc, &post_dir, main, args);
        assert!(
            ok,
            "{tag}: the post image of {main} does not compile:\n{diag}\n{}\n{}",
            posts.join("\n"),
            done.summary()
        );
    }
}

fn one(m: &'static str) -> Vec<(&'static str, &'static [&'static str])> {
    vec![(m, &[][..])]
}

const IS: BlockRefusalKind = BlockRefusalKind::IncludeSplit;
const STAY: BlockDisposition = BlockDisposition::AllStayers;

fn max_rounds() -> usize {
    std::env::var("ZZ_MAX_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(16)
}

/// Q5: in every round, a root opening that carries a block-level `include_split` or
/// `macro_body` refusal at its own bounds has no runs anywhere in its subtree.
fn check_no_runs_under_refused_root(tag: &str, out: &FoldOutput) {
    if std::env::var_os("ZZ_NO_RUNS_CHECK").is_none() {
        return;
    }
    for (file, part) in &out.file_parts {
        let bl = &part.blocks;
        for b in bl {
            let is_root = !bl.iter().any(|o| o.open_offset != b.open_offset && o.body_lo <= b.open_offset && b.close_offset <= o.body_hi);
            if !is_root { continue; }
            let at_root = b.refusals.iter().any(|r| r.lo == b.open_offset && r.hi == b.close_offset);
            if !at_root { continue; }
            for c in bl {
                if c.open_offset >= b.open_offset && c.close_offset <= b.close_offset {
                    assert!(c.runs.is_empty(), "{tag}: runs under a refused root in {}@{}", String::from_utf8_lossy(file), c.open_offset);
                }
            }
        }
    }
}

thread_local! {
    static LINKS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Folds once and returns the raw output.
fn fold_once(fx: &Fixture, policy: &str, pins: &[Digest]) -> Result<FoldOutput, String> {
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    opts.pins = pins.to_vec();
    fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts).map_err(|e| format!("{e}"))
}

fn dump_views(fx: &Fixture) -> String {
    let mut s = String::new();
    for ((f, o), v) in fx.views() {
        let _ = writeln!(s, "view {}@{o}: {v:?}", String::from_utf8_lossy(&f).rsplit('/').next().unwrap());
    }
    s
}

fn raw(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> String {
    let fx = Fixture::build(tag, files, obs);
    let names = fx.names();
    let by_key: BTreeMap<Digest, &String> = names.iter().map(|(n, k)| (*k, n)).collect();
    let mut s = dump_views(&fx);
    for o in &fx.extracted {
        for (blob, _) in o.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                let f = MembersFact::from_bytes(pl).unwrap();
                for op in &f.openings {
                    let ms: Vec<String> = op.members.iter().map(|m| format!("{}@{}..{}", by_key.get(&m.key).map_or("?".to_owned(), |n| (*n).clone()), m.lo, m.hi)).collect();
                    let _ = writeln!(s, "members {}@{}..{} path={:?} inc={} skipped={} {ms:?} barriers={:?}", String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap(), op.open_offset, op.close_offset, op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(), op.in_included_root, op.has_skipped_group, op.barriers.iter().map(|b| (b.lo, b.hi, b.kind)).collect::<Vec<_>>());
                }
            }
        }
    }
    match fold_once(&fx, policy, &[]) {
        Ok(out) => {
            for e in &out.stay_set.entries {
                let _ = writeln!(s, "stay {} {:?}", by_key.get(&e.key).map_or("?".to_owned(), |n| (*n).clone()), e.reasons);
            }
            for (f, p) in &out.file_parts {
                for b in &p.blocks {
                    let _ = writeln!(s, "block {}@{} {:?} runs={:?} refusals={:?}", String::from_utf8_lossy(f).rsplit('/').next().unwrap(), b.open_offset, b.disposition, b.runs.iter().map(|r| (r.lo, r.hi)).collect::<Vec<_>>(), b.refusals.iter().map(|r| (r.kind, r.lo, r.hi, r.pins.iter().map(|k| by_key.get(k).map_or("?".to_owned(), |n| (*n).clone())).collect::<Vec<_>>())).collect::<Vec<_>>());
                }
            }
        }
        Err(e) => { let _ = writeln!(s, "FOLD ERROR {e}"); }
    }
    s
}

/// Runs one case, catching a panic; prints the verdict and summary.
fn probe(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> bool {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(tag, files, obs, policy).summary()));
    match res {
        Ok(s) => { eprintln!("PROBE {tag}: OK\n{s}"); true }
        Err(e) => {
            let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_default();
            eprintln!("PROBE {tag}: FAILED\n{m}");
            eprintln!("RAW {tag}:\n{}", raw(&format!("{tag}_raw"), files, obs, policy));
            false
        }
    }
}

fn obs3<'a>(a: &'a [&'a str], b: &'a [&'a str], c: &'a [&'a str]) -> Vec<(&'static str, &'a [&'a str])> {
    vec![("a.cpp", a), ("b.cpp", b), ("c.cpp", c)]
}
fn obs2<'a>(a: &'a [&'a str], b: &'a [&'a str]) -> Vec<(&'static str, &'a [&'a str])> {
    vec![("a.cpp", a), ("b.cpp", b)]
}
fn finish(name: &str, res: Vec<(String, bool)>) {
    let bad: Vec<&String> = res.iter().filter(|(_, ok)| !ok).map(|(t, _)| t).collect();
    eprintln!("SUMMARY {name}: {} cases, failed {:?}", res.len(), bad);
    assert!(bad.is_empty(), "{name}: failed {bad:?}");
}

// ===================================================================================
// Q1 (a): three readings; the nested opening present in two of them under different names.
const X3: &str = "namespace legacy {\n#if V == 1\nnamespace v1 {\n#elif V == 2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#if V == 1 || V == 2\n}\n#endif\nstruct Z { int v; };\n}\n";

#[test]
fn zzf_q1a_three_readings_two_names() {
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v1::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\n");
    let c = ("c.cpp", "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    let obs = obs3(&["-DV=0"], &["-DV=1"], &["-DV=2"]);
    let mut res = Vec::new();
    for (tag, pol) in [
        ("zzf_q1a_stay_root_y", "stay legacy::Y\n"),
        ("zzf_q1a_stay_v1_y", "stay legacy::v1::Y\n"),
        ("zzf_q1a_stay_v2_y", "stay legacy::v2::Y\n"),
        ("zzf_q1a_stay_z_narrowing", "stay legacy::Z\n"),
        ("zzf_q1a_stay_all_three_y", "stay legacy::Y\nstay legacy::v1::Y\nstay legacy::v2::Y\n"),
        ("zzf_q1a_no_stayer", ""),
    ] {
        res.push((tag.to_owned(), probe(tag, &[("x.h", X3), a, b, c], &obs, pol)));
    }
    finish("q1a", res);
}

// Q1 (b): nested opening in one reading only, holding no stayer, adjacent to stayers.
#[test]
fn zzf_q1b_adjacent_stayers() {
    let mut res = Vec::new();
    let shapes: [(&str, &str); 4] = [
        ("zzf_q1b_cond_open", "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct T { int v; };\n}\n"),
        ("zzf_q1b_whole_cond_ns", "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 { struct Y { int v; }; }\n#endif\nstruct T { int v; };\n}\n"),
        ("zzf_q1b_same_line_macro", "#include \"cfg.h\"\nnamespace legacy {\nstruct S { int v; }; NS_OPEN struct Y { int v; }; NS_CLOSE struct T { int v; };\n}\n"),
        ("zzf_q1b_empty_cond_ns", "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 {\n}\n#endif\nstruct T { int v; };\n}\n"),
    ];
    let cfg = ("cfg.h", "#ifdef V2\n#define NS_OPEN namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    for (tag, x) in shapes {
        let has_y = !tag.contains("empty");
        let ya = if has_y { "int f($(legacy::Y) &y) { return y.v; }\n" } else { "" };
        let yb = if has_y { if tag.contains("whole") { "int g($(legacy::v2::Y) &y) { return y.v; }\n" } else { "int g($(legacy::v2::Y) &y) { return y.v; }\n" } } else { "" };
        let ya = if tag.contains("whole") { "" } else { ya };
        let a = format!("#include \"x.h\"\n{ya}int fs($(legacy::S) &s) {{ return s.v; }}\nint ft($(legacy::T) &t) {{ return t.v; }}\n");
        let b = format!("#include \"x.h\"\n{yb}int gs($(legacy::S) &s) {{ return s.v; }}\nnamespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n");
        let files = vec![("x.h", x), cfg, ("a.cpp", a.as_str()), ("b.cpp", b.as_str())];
        res.push((tag.to_owned(), probe(tag, &files, &obs2(&[], &["-DV2"]), "stay legacy::S\nstay legacy::T\n")));
    }
    finish("q1b", res);
}

// Q1 (c): the both-pinned shape across three TUs.
#[test]
fn zzf_q1c_both_pinned_three_tus() {
    let mut res = Vec::new();
    let x = "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct Z {};\n}\n";
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n$(legacy::Z) gz;\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n");
    let c = ("c.cpp", "#include \"x.h\"\nint h($(legacy::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_q1c_ifdef_3tus".to_owned(), probe("zzf_q1c_ifdef_3tus", &[("x.h", x), a, b, c], &obs3(&[], &["-DV2"], &[]), "stay legacy::Y\nstay legacy::v2::Y\n")));
    let a3 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b3 = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v1::Y) &y) { return y.v; }\n");
    let c3 = ("c.cpp", "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_q1c_three_names_all_pinned".to_owned(), probe("zzf_q1c_three_names_all_pinned", &[("x.h", X3), a3, b3, c3], &obs3(&["-DV=0"], &["-DV=1"], &["-DV=2"]), "stay legacy::Y\nstay legacy::v1::Y\nstay legacy::v2::Y\n")));
    finish("q1c", res);
}

// Q1 (d): ABSL-style: the inline namespace's name differs per configuration, a stayer in
// one configuration only.
#[test]
fn zzf_q1d_absl_name_per_config() {
    let cfg = ("cfg.h", "#if V == 1\n#define ABSL_NAMESPACE_BEGIN inline namespace lts_1 {\n#define ABSL_NAMESPACE_END }\n#elif V == 2\n#define ABSL_NAMESPACE_BEGIN inline namespace lts_2 {\n#define ABSL_NAMESPACE_END }\n#else\n#define ABSL_NAMESPACE_BEGIN\n#define ABSL_NAMESPACE_END\n#endif\n");
    let mut res = Vec::new();
    for (tag, x, pol, cuse) in [
        ("zzf_q1d_s2_in_v2_only", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\n#if V == 2\nint only2();\n#endif\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "", "int c2() { return $(legacy::only2)(); }\n"),
        ("zzf_q1d_policy_in_v2_only", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\n#if V == 2\nstruct Only2 { int v; };\n#endif\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "stay legacy::Only2\n", "int c2($(legacy::Only2) &o) { return o.v; }\n"),
        ("zzf_q1d_stayer_after_only", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "stay legacy::Z\n", ""),
        ("zzf_q1d_all_movers", "#include \"cfg.h\"\nnamespace legacy {\nABSL_NAMESPACE_BEGIN\nstruct Y { int v; };\nABSL_NAMESPACE_END\nstruct Z { int v; };\n}\n", "", ""),
    ] {
        let a = "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n".to_owned();
        let b = a.replace("int f(", "int g(").replace("int fz(", "int gz(");
        let c = format!("#include \"x.h\"\nint h($(legacy::Y) &y) {{ return y.v; }}\n{cuse}namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n");
        let files = vec![("x.h", x), cfg, ("a.cpp", a.as_str()), ("b.cpp", b.as_str()), ("c.cpp", c.as_str())];
        res.push((tag.to_owned(), probe(tag, &files, &obs3(&["-DV=0"], &["-DV=1"], &["-DV=2"]), pol)));
    }
    finish("q1d", res);
}

// Q1 (e): a conditional opening whose closing brace is in a different conditional.
#[test]
fn zzf_q1e_close_in_other_conditional() {
    let mut res = Vec::new();
    // Two readings, the close under `#ifndef V2 #else`.
    let x2 = "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifndef V2\n#else\n}\n#endif\nstruct Z { int v; };\n}\n";
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [("zzf_q1e_else_close_stay_y", "stay legacy::Y\n"), ("zzf_q1e_else_close_stay_z", "stay legacy::Z\n")] {
        res.push((tag.to_owned(), probe(tag, &[("x.h", x2), a, b], &obs2(&[], &["-DV2"]), pol)));
    }
    // Three readings: the close before or after `Z` by configuration.
    let x3 = "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#if defined(V2) && defined(EARLY)\n}\n#endif\nstruct Z { int v; };\n#if defined(V2) && !defined(EARLY)\n}\n#endif\nstruct W { int v; };\n}\n";
    let a3 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\nint fw($(legacy::W) &w) { return w.v; }\n");
    let b3 = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\n");
    let c3 = ("c.cpp", "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nint hz($(legacy::v2::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [("zzf_q1e_moving_close_stay_w", "stay legacy::W\n"), ("zzf_q1e_moving_close_stay_y", "stay legacy::Y\n"), ("zzf_q1e_moving_close_none", "")] {
        res.push((tag.to_owned(), probe(tag, &[("x.h", x3), a3, b3, c3], &obs3(&[], &["-DV2", "-DEARLY"], &["-DV2"]), pol)));
    }
    finish("q1e", res);
}

// Q1 (f): nesting that differs through `#include` of a header that opens a namespace.
#[test]
fn zzf_q1f_include_opens_namespace() {
    let mut res = Vec::new();
    let open = ("open.h", "namespace v2 {\n");
    let close = ("close.h", "}\n");
    let x = ("x.h", "namespace legacy {\n#ifdef V2\n#include \"open.h\"\n#endif\nstruct Y { int v; };\n#ifdef V2\n#include \"close.h\"\n#endif\nstruct Z { int v; };\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [("zzf_q1f_open_close_headers_stay_y", "stay legacy::Y\n"), ("zzf_q1f_open_close_headers_stay_z", "stay legacy::Z\n"), ("zzf_q1f_open_close_headers_stay_v2y", "stay legacy::v2::Y\n")] {
        res.push((tag.to_owned(), probe(tag, &[open, close, x, a, b], &obs2(&[], &["-DV2"]), pol)));
    }
    // A conditionally included header that holds a whole nested namespace, vs the same
    // declaration inline.
    let inner = ("inner.h", "namespace v2 {\nstruct Y { int v; };\n}\n");
    let xi = ("x.h", "namespace legacy {\n#ifdef V2\n#include \"inner.h\"\n#else\nstruct Y { int v; };\n#endif\nstruct Z { int v; };\n}\n");
    for (tag, pol) in [("zzf_q1f_inner_header_stay_y", "stay legacy::Y\n"), ("zzf_q1f_inner_header_stay_z", "stay legacy::Z\n"), ("zzf_q1f_inner_header_stay_v2y", "stay legacy::v2::Y\n")] {
        res.push((tag.to_owned(), probe(tag, &[inner, xi, a, b], &obs2(&[], &["-DV2"]), pol)));
    }
    finish("q1f", res);
}

// ===================================================================================
// Q2: the narrowing (a span every reading reads as a mover does not flag).
#[test]
fn zzf_q2_narrowing() {
    let mut res = Vec::new();
    let cfg = ("cfg.h", "#ifdef V2\n#define NS_OPEN namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    let cases: Vec<(&str, String, String, String, &str)> = vec![
        // (a) the conditional opening's directive region holds the stayer in reading A.
        ("zzf_q2a_stayer_in_else_of_opening",
         "namespace legacy {\n#ifdef V2\nnamespace v2 { struct Y2 { int v; };\n#else\nstruct S { int v; };\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\n".into(), "stay legacy::S\n"),
        // (a') a stayer just before and just after the conditional opening on its lines.
        ("zzf_q2a_stayers_touching_opening",
         "namespace legacy {\nstruct S { int v; };\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\nint ft($(legacy::T) &t) { return t.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gs($(legacy::S) &s) { return s.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        // (b) a stayer outside the span, in the same block, in one reading only.
        ("zzf_q2b_stayer_one_reading_after",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\nint only2();\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint c2() { return $(legacy::only2)(); }\n".into(), ""),
        ("zzf_q2b_stayer_one_reading_inside",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\nint only2();\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint c2() { return $(legacy::v2::only2)(); }\n".into(), ""),
        ("zzf_q2b_stayer_reading_a_only_root",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#else\nint only1();\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint c1() { return $(legacy::only1)(); }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\n".into(), ""),
        // (c) a policy stayer and an S2 stayer around the conditional mover.
        ("zzf_q2c_policy_and_s2",
         "namespace legacy {\nstruct P { int v; };\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\nint s2();\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fp($(legacy::P) &p) { return p.v + $(legacy::s2)(); }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gp($(legacy::P) &p) { return p.v + $(legacy::s2)(); }\n".into(), "stay legacy::P\n"),
        // (d) a reading in which the conditional span is empty.
        ("zzf_q2d_span_empty_in_a",
         "namespace legacy {\nstruct S { int v; };\nNS_OPEN\n#ifdef V2\nstruct Y { int v; };\n#endif\nNS_CLOSE\nstruct T { int v; };\n}\n".into(),
         "int fs($(legacy::S) &s) { return s.v; }\nint ft($(legacy::T) &t) { return t.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gs($(legacy::S) &s) { return s.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        ("zzf_q2d_decl_macro_empty_in_a",
         "namespace legacy {\nstruct S { int v; };\nNS_OPEN\nDECL\nNS_CLOSE\nstruct T { int v; };\n}\n".into(),
         "int fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint gt($(legacy::T) &t) { return t.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        // (e) nested inline namespaces two levels deep, in one reading.
        ("zzf_q2e_inline_two_levels",
         "namespace legacy {\nstruct S { int v; };\n#ifdef V2\ninline namespace a { inline namespace b {\n#endif\nstruct Y { int v; };\n#ifdef V2\n} }\n#endif\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::Y) &y) { return y.v; }\nint gt($(legacy::T) &t) { return t.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        ("zzf_q2e_inline_two_levels_partial",
         "namespace legacy {\nstruct S { int v; };\ninline namespace a {\n#ifdef V2\ninline namespace b {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint fs($(legacy::S) &s) { return s.v; }\n".into(),
         "int g($(legacy::Y) &y) { return y.v; }\nint gt($(legacy::T) &t) { return t.v; }\n".into(), "stay legacy::S\nstay legacy::T\n"),
        // (f) a nested opening present in both readings around the conditional one; the stayer in it.
        ("zzf_q2f_stayer_in_unconditional_nested",
         "namespace legacy {\nstruct M { int v; };\n#ifdef V2\nnamespace v2 {\n#endif\nnamespace detail {\nint s2();\nstruct E { int v; };\n}\n#ifdef V2\n}\n#endif\n}\n".into(),
         "int f($(legacy::M) &m) { return m.v + $(legacy::detail::s2)(); }\n".into(),
         "int g($(legacy::M) &m) { return m.v + $(legacy::v2::detail::s2)(); }\n".into(), ""),
        // (g) mover after a closed nested block inside the conditional opening (the
        // innermost walk), with a stayer in the conditional opening in reading B only.
        ("zzf_q2g_walk_ancestors",
         "namespace legacy {\n#ifdef V2\nnamespace v2 {\nnamespace d { struct Dd { int v; }; }\nint only2();\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct T { int v; };\n}\n".into(),
         "int f($(legacy::Y) &y) { return y.v; }\nint ft($(legacy::T) &t) { return t.v; }\n".into(),
         "int g($(legacy::v2::Y) &y) { return y.v; }\nint c2() { return $(legacy::v2::only2)(); }\n".into(), ""),
    ];
    for (tag, x, ua, ub, pol) in cases {
        let decl = if tag.contains("decl_macro") { "#ifdef V2\n#define DECL struct Y { int v; };\n#else\n#define DECL\n#endif\n" } else { "" };
        let xh = format!("#include \"cfg.h\"\n{decl}{x}");
        let a = format!("#include \"x.h\"\n{ua}");
        let b = format!("#include \"x.h\"\n{ub}namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n");
        let files = vec![("x.h", xh.as_str()), cfg, ("a.cpp", a.as_str()), ("b.cpp", b.as_str())];
        res.push((tag.to_owned(), probe(tag, &files, &obs2(&[], &["-DV2"]), pol)));
    }
    finish("q2", res);
}

// Q2 one TU: the header included twice under different NS_OPEN, redeclarable members.
#[test]
fn zzf_q2_one_tu_narrowing() {
    let mut res = Vec::new();
    for (tag, open) in [("zzf_q2_one_tu_typedef", "namespace inner {"), ("zzf_q2_one_tu_typedef_inline", "inline namespace inner {")] {
        let m = format!(
            "#define NS_OPEN\n#define NS_CLOSE\n#include \"x.h\"\n#undef NS_OPEN\n#undef NS_CLOSE\n\
             #define NS_OPEN {open}\n#define NS_CLOSE }}\n#include \"x.h\"\n\
             int u() {{ return $(legacy::before)(); }}\n\
             namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n"
        );
        let x = "namespace legacy {\nint before();\nNS_OPEN\ntypedef int YT;\nNS_CLOSE\nint after();\n}\n";
        res.push((tag.to_owned(), probe(tag, &[("x.h", x), ("m.cpp", m.as_str())], &one("m.cpp"), "")));
    }
    finish("q2_one_tu", res);
}

// ===================================================================================
// Q3: SF-E1 as broadened; cascades and rounds.
#[test]
fn zzf_q3_sfe1() {
    let mut res = Vec::new();
    // A nested block whose views disagree and holds only a stayer, inside a mixed root with
    // a mover elsewhere: the refusal moves to the root and pins the mover.
    let x = "namespace legacy {\nstruct M { int v; };\n#ifdef V2\ninline namespace v2 {\n#endif\nnamespace detail {\nint s2();\n}\n#ifdef V2\n}\n#endif\n}\n";
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::M) &m) { return m.v + $(legacy::detail::s2)(); }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::M) &m) { return m.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_q3_nested_views_root_mover".to_owned(), probe("zzf_q3_nested_views_root_mover", &[("x.h", x), a, b], &obs2(&[], &["-DV2"]), "")));
    // The SF-E1 shape with a use of a mover in the kept text (non-`--from` view).
    let m = "#define DECL\n#include \"x.h\"\n#undef DECL\n#define DECL struct Y { int v; };\nnamespace other {\n#include \"x.h\"\n}\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\nint g(other::legacy::Y &y) { return y.v; }\n";
    res.push(("zzf_q3_sfe1_other_view_mover".to_owned(), probe("zzf_q3_sfe1_other_view_mover", &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", m)], &one("m.cpp"), "")));
    // Same header, also a second TU that sees a mover at file scope.
    let m2 = "#define DECL struct Y { int v; };\n#include \"x.h\"\nint g($(legacy::Y) &y) { return y.v; }\n";
    res.push(("zzf_q3_sfe1_other_view_plus_tu".to_owned(), probe("zzf_q3_sfe1_other_view_plus_tu", &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", m), ("n.cpp", m2)], &[("m.cpp", &[][..]), ("n.cpp", &[][..])], "")));
    finish("q3", res);
}

/// The largest round count: a chain of headers in which the pins of one header's root
/// refusal make a stayer of the next header's conditional region.
#[test]
fn zzf_q3_round_chain() {
    let mut res = Vec::new();
    for n in [2usize, 3, 4, 6] {
        let tag = format!("zzf_q3_chain_{n}");
        let mut files: Vec<(String, String)> = Vec::new();
        let mut a = String::new();
        let mut b = String::new();
        for k in 0..n {
            // h{k}.h: a forward declaration of Q{k} (defined in h{k-1}.h) inside the
            // conditional region, and a mover Q{k+1} defined here.
            let fwd = if k == 0 { "struct Y0 { int v; };\n".to_owned() } else { format!("struct Q{k};\n") };
            let h = format!("namespace legacy {{\n#ifdef V2\nnamespace v2 {{\n#endif\n{fwd}#ifdef V2\n}}\n#endif\nstruct Q{} {{ int v; }};\n}}\n", k + 1);
            files.push((format!("h{k}.h"), h));
            let _ = write!(a, "#include \"h{k}.h\"\nint fq{k}($(legacy::Q{}) &q) {{ return q.v; }}\n", k + 1);
            let _ = write!(b, "#include \"h{k}.h\"\n");
        }
        a.push_str("int fy($(legacy::Y0) &y) { return y.v; }\n");
        b.push_str("namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
        files.push(("a.cpp".to_owned(), a));
        files.push(("b.cpp".to_owned(), b));
        let fr: Vec<(&str, &str)> = files.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
        res.push((tag.clone(), probe(&tag, &fr, &obs2(&[], &["-DV2"]), "stay legacy::Y0\n")));
    }
    finish("q3_chain", res);
}

// ===================================================================================
// Re-check e's two probe inputs, corrected.
#[test]
fn zzf_e_inputs_corrected() {
    let mut res = Vec::new();
    let dep = ("dep/d.h", "namespace legacy {\nstruct Y;\n}\n");
    let xm = ("x.h", "#include \"cfg.h\"\nnamespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n");
    let cfg = ("cfg.h", "#ifdef V2\n#define NS_OPEN inline namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    let xi = ("x.h", "namespace legacy {\n#ifdef V2\ninline namespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n");
    let a = ("a.cpp", "#include \"d.h\"\n#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n");
    // Corrected: the inline member is spelled `legacy::v2::Y` and named `legacy::Y`.
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y|legacy::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, files) in [("zzf_e_two_tus_macro_inline", vec![dep, xm, cfg, a, b]), ("zzf_e_two_tus_ifdef_inline", vec![dep, xi, a, b])] {
        res.push((tag.to_owned(), probe(tag, &files, &obs2(&[], &["-DV2"]), "")));
    }
    // Corrected: the one-TU inline form names neither `Y` (ambiguous in the pre image).
    let m = "#include \"d.h\"\n#define NS_OPEN\n#define NS_CLOSE\n#include \"x.h\"\n#undef NS_OPEN\n#undef NS_CLOSE\n\
             #define NS_OPEN inline namespace inner {\n#define NS_CLOSE }\n#include \"x.h\"\n\
             int g($(legacy::inner::Y|legacy::Y) &y) { return y.v; }\n\
             namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";
    let x1 = ("x.h", "namespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n");
    res.push(("zzf_e_inline_macro_ns".to_owned(), probe("zzf_e_inline_macro_ns", &[dep, x1, ("m.cpp", m)], &one("m.cpp"), "")));
    finish("e_inputs", res);
}

// ===================================================================================
// WF1: an opening written across files (`#include "open.h"` ... `#include "close.h"`).
#[test]
fn zzf_wf1_cross_file_opening() {
    let mut res = Vec::new();
    let open = ("open.h", "namespace v2 {\n");
    let close = ("close.h", "}\n");
    let x_unc = ("x.h", "namespace legacy {\n#include \"open.h\"\nstruct Y { int v; };\nint w();\n#include \"close.h\"\nstruct Z { int v; };\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::v2::Y) &y) { return y.v + $(legacy::v2::w)(); }\nint fz($(legacy::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (tag, pol) in [
        ("zzf_wf1_unconditional_s2_inside", ""),
        ("zzf_wf1_unconditional_policy_y", "stay legacy::v2::Y\n"),
        ("zzf_wf1_unconditional_policy_z", "stay legacy::Z\n"),
    ] {
        res.push((tag.to_owned(), probe(tag, &[open, close, x_unc, a], &one("a.cpp"), pol)));
    }
    // The root opening itself written by included headers.
    let begin = ("begin.h", "namespace legacy {\n");
    let end = ("end.h", "}\n");
    let x_root = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\n#include \"end.h\"\n");
    let a2 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_wf1_root_by_headers_no_stayer".to_owned(), probe("zzf_wf1_root_by_headers_no_stayer", &[begin, end, x_root, a2], &one("a.cpp"), "")));
    let x_root2 = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\nint w();\n#include \"end.h\"\n");
    let a3 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v + $(legacy::w)(); }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    res.push(("zzf_wf1_root_by_headers_s2".to_owned(), probe("zzf_wf1_root_by_headers_s2", &[begin, end, x_root2, a3], &one("a.cpp"), "")));
    finish("wf1", res);
}
