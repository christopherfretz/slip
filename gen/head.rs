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
        let keep = std::path::Path::new("/Volumes/AgentWork/slip-helper/.build/review-175/f/images").join(tag);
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
