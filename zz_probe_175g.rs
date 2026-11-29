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

#![allow(clippy::too_many_lines, reason = "each test lists its variants together")]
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
        Fixture::try_build(name, files, observers).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    /// [`Fixture::build`], with an extract that fails closed returned as `Err`.
    fn try_build(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
    ) -> Result<Fixture, String> {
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
            let facts = facts.expect("unit produced")?;
            shard.facts = Some(publish_facts(&facts, &mut store).expect("publish_facts"));
            let bytes = shard.to_bytes();
            assert!(Shard::from_bytes(&bytes).unwrap().facts.is_some());
            items.push((obs.id, bytes));
            extracted.push(facts);
        }
        Ok(Fixture { tree, store, shards: BuiltShards { items }, files_map, extracted, sources })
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
    for _ in 0..4 {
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
        // SF-F3 (FR6): in every round, a root refused at its own bounds has no runs
        // anywhere in its subtree (a refused round applies nothing, but a wrap there would
        // be the plan of the next round's unrefused blocks).
        for part in out.file_parts.values() {
            let bl = &part.blocks;
            for b in bl {
                let nested = bl.iter().any(|o| {
                    o.open_offset != b.open_offset
                        && o.body_lo <= b.open_offset
                        && b.close_offset <= o.body_hi
                });
                if nested
                    || !b.refusals.iter().any(|r| r.lo == b.open_offset && r.hi == b.close_offset)
                {
                    continue;
                }
                for c in bl
                    .iter()
                    .filter(|c| b.open_offset <= c.open_offset && c.close_offset <= b.close_offset)
                {
                    assert!(
                        c.runs.is_empty(),
                        "{tag}: runs at {} under a root refused at {}",
                        c.open_offset,
                        b.open_offset
                    );
                }
            }
        }
        let done = seen.is_empty();
        rounds.push(seen);
        if done {
            last = Some(out);
            break;
        }
        assert!(!fresh.is_empty(), "{tag}: refusals that pin nothing new: {rounds:?}");
        fresh.sort();
        fresh.dedup();
        pins.extend(fresh);
    }
    let out = last.unwrap_or_else(|| panic!("{tag}: no convergence in 4 rounds: {rounds:?}"));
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
        let keep = std::path::Path::new("/Volumes/AgentWork/slip-helper/.build/review-175/h/images_g").join(tag);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str()), (&keep.join("pre"), pre.as_str()), (&keep.join("post"), post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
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



fn two_tus<'a>(a: &'a [&'a str], b: &'a [&'a str]) -> Vec<(&'static str, &'a [&'a str])> {
    vec![("a.cpp", a), ("b.cpp", b)]
}
fn obs3<'a>(a: &'a [&'a str], b: &'a [&'a str], c: &'a [&'a str]) -> Vec<(&'static str, &'a [&'a str])> {
    vec![("a.cpp", a), ("b.cpp", b), ("c.cpp", c)]
}

fn fold_once(fx: &Fixture, policy: &str, pins: &[Digest]) -> Result<FoldOutput, String> {
    let mut opts = FoldOptions::new(rule());
    opts.policy = Policy::parse(policy).unwrap();
    opts.pins = pins.to_vec();
    fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts).map_err(|e| format!("{e}"))
}

fn raw(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> String {
    let fx = match Fixture::try_build(tag, files, obs) {
        Ok(fx) => fx,
        Err(e) => return format!("EXTRACT ERROR {e}\n"),
    };
    let names = fx.names();
    let by_key: BTreeMap<Digest, &String> = names.iter().map(|(n, k)| (*k, n)).collect();
    let mut s = String::new();
    let _ = writeln!(s, "names: {:?}", names.keys().collect::<Vec<_>>());
    for (oi, o) in fx.extracted.iter().enumerate() {
        for (blob, _) in o.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                let f = MembersFact::from_bytes(pl).unwrap();
                for op in &f.openings {
                    let ms: Vec<String> = op.members.iter().map(|m| format!("{}@{}..{}", by_key.get(&m.key).map_or("?".to_owned(), |n| (*n).clone()), m.lo, m.hi)).collect();
                    let _ = writeln!(s, "obs{oi} members {}@{}..{} body={}..{} path={:?} inc={} skipped={} {ms:?} barriers={:?}", String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap(), op.open_offset, op.close_offset, op.body_lo, op.body_hi, op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(), op.in_included_root, op.has_skipped_group, op.barriers.iter().map(|b| (b.lo, b.hi, b.kind)).collect::<Vec<_>>());
                }
                if !f.outside.is_empty() {
                    let _ = writeln!(s, "obs{oi} outside {}: {:?}", String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap(), f.outside.iter().map(|k| by_key.get(k).map_or("?".to_owned(), |n| (*n).clone())).collect::<Vec<_>>());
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

/// Runs one case; prints the verdict: OK / FAILCLOSED / WRONG (post image) / BADPROBE.
fn probe(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> String {
    // Extract fail-closed first.
    if let Err(e) = Fixture::try_build(&format!("{tag}_x"), files, obs) {
        eprintln!("PROBE {tag}: FAILCLOSED extract: {e}");
        return "FAILCLOSED".into();
    }
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(tag, files, obs, policy).summary()));
    let verdict = match res {
        Ok(s) => { eprintln!("PROBE {tag}: OK\n{s}"); "OK" }
        Err(e) => {
            let m = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned())).unwrap_or_default();
            let v = if m.contains("post image") { "WRONG" } else if m.contains(": fold: ") { "FAILCLOSED" } else if m.contains("pre image") { "BADPROBE" } else { "OTHER" };
            eprintln!("PROBE {tag}: {v}\n{m}");
            v
        }
    };
    eprintln!("RAW {tag}:\n{}", raw(&format!("{tag}_raw"), files, obs, policy));
    eprintln!("VERDICT {tag} {verdict}");
    verdict.into()
}

const MINE: &str = "namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";

// =====================================================================
// Q1 (a) an opening spread over three files.
#[test]
fn zzg_q1a_three_files() {
    // (1) the root itself: open.h opens legacy, mid.h opens detail, close.h closes both.
    let x1 = ("x.h", "#include \"open.h\"\n#include \"mid.h\"\nstruct Y { int v; };\n#include \"close.h\"\n");
    let a1 = format!("#include \"x.h\"\nint f(legacy::detail::Y &y) {{ return y.v; }}\n{}", MINE.replace("$(legacy::Mine)", "legacy::Mine"));
    probe("zzg_q1a_root_three", &[("open.h", "namespace legacy {\n"), ("mid.h", "namespace detail {\n"), ("close.h", "} }\n"), x1, ("a.cpp", &a1)], &[("a.cpp", &[][..])], "");
    // (2) inside a root in x.h: open.h opens v2, mid.h opens detail, close.h closes both.
    let x2 = ("x.h", "namespace legacy {\nstruct B { int v; };\n#include \"open.h\"\n#include \"mid.h\"\nstruct Y { int v; };\nint w();\n#include \"close.h\"\nstruct Z { int v; };\n}\n");
    let a2 = format!("#include \"x.h\"\nint f($(legacy::v2::detail::Y) &y) {{ return y.v + $(legacy::v2::detail::w)(); }}\nint fb($(legacy::B) &b) {{ return b.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_b", "stay legacy::B\n"), ("stay_z", "stay legacy::Z\n"), ("stay_y", "stay legacy::v2::detail::Y\n")] {
        let tag = format!("zzg_q1a_inside_three_{t}");
        probe(&tag, &[("open.h", "namespace v2 {\n"), ("mid.h", "namespace detail {\n"), ("close.h", "} }\n"), x2, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
    }
    // (3) mid.h included from open.h.
    let x3 = ("x.h", "namespace legacy {\nstruct B { int v; };\n#include \"open.h\"\nstruct Y { int v; };\nint w();\n#include \"close.h\"\nstruct Z { int v; };\n}\n");
    for (t, pol) in [("none", ""), ("stay_b", "stay legacy::B\n")] {
        let tag = format!("zzg_q1a_chained_three_{t}");
        probe(&tag, &[("open.h", "namespace v2 {\n#include \"mid.h\"\n"), ("mid.h", "namespace detail {\n"), ("close.h", "} }\n"), x3, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
    }
    // (4) mid.h also declares a unit and holds a whole nested opening.
    let a4 = format!("#include \"x.h\"\nint f($(legacy::v2::detail::Y) &y) {{ return y.v + $(legacy::v2::detail::w)() + $(legacy::v2::detail::D){{}}.v + $(legacy::v2::detail::inner::I){{}}.v; }}\nint fb($(legacy::B) &b) {{ return b.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_b", "stay legacy::B\n"), ("stay_i", "stay legacy::v2::detail::inner::I\n")] {
        let tag = format!("zzg_q1a_mid_decls_{t}");
        probe(&tag, &[("open.h", "namespace v2 {\n"), ("mid.h", "namespace detail {\nstruct D { int v; };\nnamespace inner { struct I { int v; }; }\n"), ("close.h", "} }\n"), x2, ("a.cpp", &a4)], &[("a.cpp", &[][..])], pol);
    }
}

// Q1 (b) a close in a header and an open in the main file (and the reverse).
#[test]
fn zzg_q1b_main_file() {
    let x = ("x.h", "namespace legacy {\nstruct X0 { int v; };\n}\n");
    let a = format!("#include \"x.h\"\nnamespace legacy {{\nstruct B {{ int v; }};\nnamespace v2 {{\nstruct Y {{ int v; }};\nint w();\n#include \"close.h\"\nstruct Z {{ int v; }};\n}}\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint fb($(legacy::B) &b) {{ return b.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\nint f0($(legacy::X0) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_b", "stay legacy::B\n"), ("stay_z", "stay legacy::Z\n"), ("stay_x0", "stay legacy::X0\n")] {
        probe(&format!("zzg_q1b_close_in_header_{t}"), &[("close.h", "}\n"), x, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    let a2 = format!("#include \"x.h\"\nnamespace legacy {{\nstruct B {{ int v; }};\n#include \"open.h\"\nstruct Y {{ int v; }};\nint w();\n}}\nstruct Z {{ int v; }};\n}}\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint fb($(legacy::B) &b) {{ return b.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_b", "stay legacy::B\n"), ("stay_z", "stay legacy::Z\n")] {
        probe(&format!("zzg_q1b_open_in_header_{t}"), &[("open.h", "namespace v2 {\n"), x, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
    }
}

// Q1 (c) through a `.inc` included in the middle of a body.
#[test]
fn zzg_q1c_inc() {
    // (1) body.inc opens v2 and declares Y; x.h closes it.
    let x1 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"body.inc\"\nint w();\n}\nstruct Z { int v; };\n}\n");
    let a1 = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n"), ("stay_y", "stay legacy::v2::Y\n")] {
        probe(&format!("zzg_q1c_inc_opens_{t}"), &[("body.inc", "namespace v2 {\nstruct Y { int v; };\n"), x1, ("a.cpp", &a1)], &[("a.cpp", &[][..])], pol);
    }
    // (2) body.inc closes the root and reopens it.
    let x2 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"body.inc\"\nstruct Z { int v; };\n}\n");
    let a2 = format!("#include \"x.h\"\nint fa(legacy::A &a) {{ return a.v; }}\nint fz(legacy::Z &z) {{ return z.v; }}\n{}", MINE.replace("$(legacy::Mine)", "legacy::Mine"));
    probe("zzg_q1c_inc_reopens_root", &[("body.inc", "}\nnamespace legacy {\n"), x2, ("a.cpp", &a2)], &[("a.cpp", &[][..])], "");
    // (3) body.inc closes v2, declares w, opens v3.
    let x3 = ("x.h", "namespace legacy {\nstruct A { int v; };\nnamespace v2 {\nstruct Y { int v; };\n#include \"body.inc\"\nstruct Z { int v; };\n}\nstruct T { int v; };\n}\n");
    let a3 = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::v3::Z) &z) {{ return z.v; }}\nint ft($(legacy::T) &t) {{ return t.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_t", "stay legacy::T\n")] {
        probe(&format!("zzg_q1c_inc_close_open_{t}"), &[("body.inc", "}\nint w();\nnamespace v3 {\n"), x3, ("a.cpp", &a3)], &[("a.cpp", &[][..])], pol);
    }
}

// Q1 (d) an open header included under `#if` in one TU only.
#[test]
fn zzg_q1d_cond_one_tu() {
    let x1 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#ifdef V2\n#include \"open.h\"\n#endif\nstruct Y { int v; };\nint w();\n#ifdef V2\n}\n#endif\nstruct Z { int v; };\n}\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n");
    let b = format!("#include \"x.h\"\nint g($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint ga($(legacy::A) &a) {{ return a.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n")] {
        probe(&format!("zzg_q1d_open_header_ifdef_{t}"), &[("open.h", "namespace v2 {\n"), x1, ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&[], &["-DV2"]), pol);
    }
    // v2 exists in both TUs: written in x.h in one, by open.h in the other.
    let x2 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#ifdef V2\n#include \"open.h\"\n#else\nnamespace v2 {\n#endif\nstruct Y { int v; };\nint w();\n}\nstruct Z { int v; };\n}\n");
    let a2 = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n");
    let b2 = format!("#include \"x.h\"\nint g($(legacy::v2::Y) &y) {{ return y.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n")] {
        probe(&format!("zzg_q1d_open_header_or_local_{t}"), &[("open.h", "namespace v2 {\n"), x2, ("a.cpp", &a2), ("b.cpp", &b2)], &two_tus(&[], &["-DV2"]), pol);
    }
    // Only one TU includes x.h through a header that defines V2 for it.
    let cfg = ("cfg.h", "#define V2 1\n");
    let b3 = format!("#include \"cfg.h\"\n#include \"x.h\"\nint g($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint ga($(legacy::A) &a) {{ return a.v; }}\n{MINE}");
    probe("zzg_q1d_cfg_header_stay_a", &[("open.h", "namespace v2 {\n"), cfg, x1, ("a.cpp", &a), ("b.cpp", &b3)], &two_tus(&[], &[]), "stay legacy::A\n");
}

// Q1 (e) BEGIN defined in one header and END in another.
#[test]
fn zzg_q1e_macros() {
    let begin = ("begin.h", "#define V2_BEGIN namespace v2 {\n");
    let end = ("end.h", "#define V2_END }\n");
    let x1 = ("x.h", "#include \"begin.h\"\n#include \"end.h\"\nnamespace legacy {\nstruct A { int v; };\nV2_BEGIN\nstruct Y { int v; };\nint w();\nV2_END\nstruct Z { int v; };\n}\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n"), ("stay_y", "stay legacy::v2::Y\n")] {
        probe(&format!("zzg_q1e_macros_used_in_x_{t}"), &[begin, end, x1, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    // The macros used in open.h / close.h.
    let x2 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"open.h\"\nstruct Y { int v; };\nint w();\n#include \"close.h\"\nstruct Z { int v; };\n}\n");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n")] {
        probe(&format!("zzg_q1e_macros_used_in_headers_{t}"), &[begin, end, ("open.h", "#include \"begin.h\"\nV2_BEGIN\n"), ("close.h", "#include \"end.h\"\nV2_END\n"), x2, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    // The root by macros used in one file (_LIBCPP_BEGIN_NAMESPACE_STD style): not foreign.
    let rb = ("rbegin.h", "#define LEGACY_BEGIN namespace legacy { inline namespace v1 {\n#define LEGACY_END } }\n");
    let x3 = ("x.h", "#include \"rbegin.h\"\nLEGACY_BEGIN\nstruct A { int v; };\nstruct Y { int v; };\nint w();\nLEGACY_END\n");
    let a3 = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
        probe(&format!("zzg_q1e_root_macro_one_file_{t}"), &[rb, x3, ("a.cpp", &a3)], &[("a.cpp", &[][..])], pol);
    }
}

// Q1 (f) a foreign opening at file scope next to a normal `legacy {` in the same file.
#[test]
fn zzg_q1f_file_scope() {
    let begin = ("begin.h", "namespace legacy {\n");
    let end = ("end.h", "}\n");
    let x1 = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\n#include \"end.h\"\nnamespace legacy {\nstruct Z { int v; };\nint w();\n}\n");
    let a1 = format!("#include \"x.h\"\nint f(legacy::Y &y) {{ return y.v + legacy::w(); }}\nint fz(legacy::Z &z) {{ return z.v; }}\n{}", MINE.replace("$(legacy::Mine)", "legacy::Mine"));
    probe("zzg_q1f_root_by_headers_next_to_normal", &[begin, end, x1, ("a.cpp", &a1)], &[("a.cpp", &[][..])], "");
    // A foreign v2 in one root next to a normal second root in the same file.
    let x2 = ("x.h", "namespace legacy {\n#include \"open.h\"\nstruct Y { int v; };\n#include \"close.h\"\n}\nnamespace legacy {\nstruct A { int v; };\nstruct B { int v; };\nint w();\n}\n");
    let a2 = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fb($(legacy::B) &b) {{ return b.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
        probe(&format!("zzg_q1f_second_root_{t}"), &[("open.h", "namespace v2 {\n"), ("close.h", "}\n"), x2, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
    }
    // A foreign non-`from` namespace around a `legacy` opening (always other::legacy).
    let x3 = ("x.h", "#include \"oopen.h\"\nnamespace legacy {\nstruct Y { int v; };\n}\n#include \"close.h\"\nnamespace legacy {\nstruct A { int v; };\nint w();\n}\n");
    let a3 = format!("#include \"x.h\"\nint f(other::legacy::Y &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\n{MINE}");
    probe("zzg_q1f_other_around_legacy", &[("oopen.h", "namespace other {\n"), ("close.h", "}\n"), x3, ("a.cpp", &a3)], &[("a.cpp", &[][..])], "");
}

// Q1 (g) `extern "C++" {` / `extern "C" {` spanning files.
#[test]
fn zzg_q1g_linkage() {
    for (lk, open) in [("cxx", "extern \"C++\" {\n"), ("c", "extern \"C\" {\n")] {
        let x1 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"lopen.h\"\nstruct Y { int v; };\nint w();\n#include \"lclose.h\"\nstruct Z { int v; };\n}\n");
        let a1 = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
        for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n"), ("stay_y", "stay legacy::Y\n")] {
            probe(&format!("zzg_q1g_{lk}_inside_root_{t}"), &[("lopen.h", open), ("lclose.h", "}\n"), x1, ("a.cpp", &a1)], &[("a.cpp", &[][..])], pol);
        }
        // Around the root at file scope.
        let x2 = ("x.h", "#include \"lopen.h\"\nnamespace legacy {\nstruct A { int v; };\nstruct Y { int v; };\nint w();\n}\n#include \"lclose.h\"\n");
        let a2 = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\n{MINE}");
        for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
            probe(&format!("zzg_q1g_{lk}_around_root_{t}"), &[("lopen.h", open), ("lclose.h", "}\n"), x2, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
        }
        // Holding a nested opening inside the root.
        let x3 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"lopen.h\"\nnamespace v2 {\nstruct Y { int v; };\nint w();\n}\n#include \"lclose.h\"\nstruct Z { int v; };\n}\n");
        let a3 = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
        for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
            probe(&format!("zzg_q1g_{lk}_holds_nested_{t}"), &[("lopen.h", open), ("lclose.h", "}\n"), x3, ("a.cpp", &a3)], &[("a.cpp", &[][..])], pol);
        }
    }
    // A class body spanning files inside the root.
    let x4 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"sopen.h\"\nint v;\n#include \"sclose.h\"\nint w();\nstruct Z { int v; };\n}\n");
    let a4 = format!("#include \"x.h\"\nint f($(legacy::S) &s) {{ return s.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_s", "stay legacy::S\n")] {
        probe(&format!("zzg_q1g_class_across_files_{t}"), &[("sopen.h", "struct S {\n"), ("sclose.h", "};\n"), x4, ("a.cpp", &a4)], &[("a.cpp", &[][..])], pol);
    }
}

// Q1 (h) files that end without a newline: the closing brace is the last byte.
#[test]
fn zzg_q1h_no_trailing_newline() {
    let x1 = ("x.h", "namespace legacy {\nstruct A { int v; };\nstruct Y { int v; };\nint w();\n}");
    let a1 = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
        probe(&format!("zzg_q1h_root_last_byte_{t}"), &[x1, ("a.cpp", &a1)], &[("a.cpp", &[][..])], pol);
    }
    let x2 = ("x.h", "namespace legacy {\nstruct A { int v; };\nnamespace v2 {\nstruct Y { int v; };\nint w();\n}}");
    let a2 = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::w)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
        probe(&format!("zzg_q1h_nested_last_byte_{t}"), &[x2, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
    }
    // The main file ends with the closing brace.
    let a3 = "#include \"x.h\"\nint fa($(legacy::A) &a) { return a.v; }\nnamespace legacy {\nstruct Mine {};\nint mw();\n}";
    probe("zzg_q1h_main_last_byte", &[("x.h", "namespace legacy {\nstruct A { int v; };\n}\n"), ("a.cpp", a3)], &[("a.cpp", &[][..])], "");
}

// =====================================================================
// Q2: the shared span and the exemption.
#[test]
fn zzg_q2_exemption() {
    // (a) a function template's explicit specialisation at file scope in a.cpp.
    let x = ("x.h", "namespace legacy {\ntemplate <class T> int f() { return 0; }\nstruct Y { int v; };\nint w();\n}\n");
    let a = format!("#include \"x.h\"\ntemplate <> int $(legacy::f)<int>() {{ return 1; }}\nint u($(legacy::Y) &y) {{ return y.v + $(legacy::f)<int>() + $(legacy::w)(); }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_f", "stay legacy::f\n"), ("stay_y", "stay legacy::Y\n")] {
        probe(&format!("zzg_q2a_fn_spec_file_scope_{t}"), &[x, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    // (b) a partial specialisation of a legacy class template in another namespace's file.
    let xp = ("x.h", "namespace legacy {\ntemplate <class T> struct P { int v; };\nint w();\n}\n");
    let other = ("other.h", "#include \"x.h\"\nnamespace other { struct O { int v; }; }\nnamespace legacy {\ntemplate <class T> struct P<T *> { int q; };\n}\n");
    let a = format!("#include \"other.h\"\nint u() {{ return $(legacy::P)<int>{{}}.v + $(legacy::P)<int *>{{}}.q + $(legacy::w)() + other::O{{}}.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_p", "stay legacy::P\n")] {
        probe(&format!("zzg_q2b_partial_spec_other_file_{t}"), &[xp, other, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    // (b') qualified at file scope.
    let other2 = ("other.h", "#include \"x.h\"\nnamespace other { struct O { int v; }; }\ntemplate <class T> struct $(legacy::P)<T *> { int q; };\n");
    for (t, pol) in [("none", ""), ("stay_p", "stay legacy::P\n")] {
        probe(&format!("zzg_q2b_partial_spec_qualified_{t}"), &[xp, other2, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    // (c) a deduction guide declared in the main file for a header's class template.
    let xd = ("x.h", "namespace legacy {\ntemplate <class T> struct P { T v; P(T a, int) : v(a) {} };\nstruct Y { int v; };\nint w();\n}\n");
    let a = format!("#include \"x.h\"\nnamespace legacy {{\ntemplate <class T> P(T, int) -> P<T>;\n}}\nint u($(legacy::Y) &y) {{ $(legacy::P) p(1, 2); return p.v + y.v + $(legacy::w)(); }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_p", "stay legacy::P\n"), ("stay_y", "stay legacy::Y\n")] {
        probe(&format!("zzg_q2c_guide_main_file_{t}"), &[xd, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    // (d) an explicit specialisation whose body spans files, in a block that otherwise stays.
    let xs = ("x.h", "namespace legacy {\ntemplate <class T> struct P { T v; };\n}\n");
    let ys = ("y.h", "#include \"x.h\"\nnamespace legacy {\nint w();\n#include \"sopen.h\"\nint v;\n#include \"sclose.h\"\n}\n");
    let a = format!("#include \"y.h\"\nint u() {{ return $(legacy::P)<int>{{}}.v + $(legacy::P)<long>{{}}.v + $(legacy::w)(); }}\n{MINE}");
    probe("zzg_q2d_spec_body_across_files", &[xs, ys, ("sopen.h", "template <> struct P<int> {\n"), ("sclose.h", "};\n"), ("a.cpp", &a)], &[("a.cpp", &[][..])], "");
    // (d') the same with the specialisation's whole text in an included header (W1).
    let ys2 = ("y.h", "#include \"x.h\"\nnamespace legacy {\nint w();\n#include \"spec.h\"\n}\n");
    probe("zzg_q2d_spec_in_included_header", &[xs, ys2, ("spec.h", "template <> struct P<int> {\nint v;\n};\n"), ("a.cpp", &a)], &[("a.cpp", &[][..])], "");
    // (e) foreign units at one shared span with a policy pin on one of them and a mover
    // that is also declared elsewhere (a forward declaration in another opening).
    let x = ("x.h", "namespace legacy {\nnamespace v2 { struct Y; }\nstruct B { int v; };\n#include \"open.h\"\nstruct Y { int v; };\nstruct M { int v; };\n#include \"close.h\"\n}\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y, $(legacy::v2::M) &m) {{ return y.v + m.v; }}\nint fb($(legacy::B) &b) {{ return b.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_y", "stay legacy::v2::Y\n"), ("stay_b", "stay legacy::B\n")] {
        probe(&format!("zzg_q2e_shared_span_fwd_{t}"), &[("open.h", "namespace v2 {\n"), ("close.h", "}\n"), x, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
    // (e') the foreign namespace's members also reopened normally in another header.
    let z = ("z.h", "namespace legacy {\nnamespace v2 {\nstruct Q { int v; };\n}\nstruct C { int v; };\n}\n");
    let a = format!("#include \"x.h\"\n#include \"z.h\"\nint f($(legacy::v2::Y) &y, $(legacy::v2::M) &m) {{ return y.v + m.v + $(legacy::v2::Q){{}}.v + $(legacy::C){{}}.v; }}\nint fb($(legacy::B) &b) {{ return b.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_c", "stay legacy::C\n"), ("stay_q", "stay legacy::v2::Q\n")] {
        probe(&format!("zzg_q2e_reopened_elsewhere_{t}"), &[("open.h", "namespace v2 {\n"), ("close.h", "}\n"), x, z, ("a.cpp", &a)], &[("a.cpp", &[][..])], pol);
    }
}

// =====================================================================
// Q4: SF-F1.
#[test]
fn zzg_q4_sff1() {
    // (a) the reviewer's three-TU shape.
    let x = ("x.h", "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#if defined(V2) && defined(EARLY)\n}\n#endif\nstruct Z { int v; };\n#if defined(V2) && !defined(EARLY)\n}\n#endif\nstruct W { int v; };\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\nint fw($(legacy::W) &w) { return w.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\n");
    let c = ("c.cpp", "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nint hz($(legacy::v2::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    for (t, pol) in [("none", ""), ("stay_w", "stay legacy::W\n"), ("stay_y", "stay legacy::Y\n"), ("stay_v2z", "stay legacy::v2::Z\n")] {
        probe(&format!("zzg_q4a_three_tu_{t}"), &[x, a, b, c], &obs3(&[], &["-DV2", "-DEARLY"], &["-DV2"]), pol);
    }
    // (b) the root's own close placed by configuration: in one reading `detail` is a
    // file-scope namespace (not under from), in the other `legacy::detail`.
    let x = ("x.h", "namespace legacy {\nstruct Y { int v; };\n#ifdef EARLY\n}\n#endif\nnamespace detail {\nstruct W { int v; };\n}\n#ifndef EARLY\n}\n#endif\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + detail::W{{}}.v; }}\n");
    let b = format!("#include \"x.h\"\nint g($(legacy::Y) &y) {{ return y.v + $(legacy::detail::W){{}}.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_y", "stay legacy::Y\n"), ("stay_w", "stay legacy::detail::W\n")] {
        probe(&format!("zzg_q4b_root_close_by_config_{t}"), &[x, ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&["-DEARLY"], &[]), pol);
    }
    // (b') the same with a stayer that exists only in the early reading's file scope
    // region and a mover nested only in the late reading.
    let x = ("x.h", "namespace legacy {\nstruct Y { int v; };\n#ifdef EARLY\n}\n#endif\nnamespace detail {\nstruct W { int v; };\nint w2();\n}\n#ifndef EARLY\n}\n#endif\nnamespace legacy {\nstruct T { int v; };\n}\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + detail::W{{}}.v + detail::w2() + $(legacy::T){{}}.v; }}\n");
    let b = format!("#include \"x.h\"\nint g($(legacy::Y) &y) {{ return y.v + $(legacy::detail::W){{}}.v + $(legacy::detail::w2)() + $(legacy::T){{}}.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_t", "stay legacy::T\n")] {
        probe(&format!("zzg_q4b2_root_close_s2_nested_{t}"), &[x, ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&["-DEARLY"], &[]), pol);
    }
    // (c) the close in x.h in one reading and in a header in the other (crossing a file).
    let x = ("x.h", "namespace legacy {\nstruct A { int v; };\nnamespace v2 {\nstruct Y { int v; };\n#ifdef EARLY\n}\n#else\n#include \"close.h\"\n#endif\nstruct Z { int v; };\n}\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\nint fa($(legacy::A) &a) {{ return a.v; }}\n");
    let b = format!("#include \"x.h\"\nint g($(legacy::v2::Y) &y) {{ return y.v; }}\nint gz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n")] {
        probe(&format!("zzg_q4c_close_in_header_one_reading_{t}"), &[("close.h", "}\n"), x, ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&["-DEARLY"], &[]), pol);
    }
    // (d) the `{` placed by configuration (body_lo differs at one open_offset).
    let x = ("x.h", "namespace legacy {\nnamespace v2\n#ifdef A\n{ struct Q { int v; };\n#else\n{\n#endif\nstruct Y { int v; };\n}\nstruct Z { int v; };\n}\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::v2::Q){{}}.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n");
    let b = format!("#include \"x.h\"\nint g($(legacy::v2::Y) &y) {{ return y.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_z", "stay legacy::Z\n"), ("stay_q", "stay legacy::v2::Q\n")] {
        probe(&format!("zzg_q4d_brace_by_config_{t}"), &[x, ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&["-DA"], &[]), pol);
    }
}

// =====================================================================
// Q5: the open point: `#ifdef O` / `namespace other {` / `#endif` around `namespace legacy {`.
#[test]
fn zzg_q5_open_point() {
    let x = ("x.h", "#ifdef O\nnamespace other {\n#endif\nnamespace legacy {\nstruct Y { int v; };\n}\n#ifdef O\n}\n#endif\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v; }}\n{MINE}");
    let b = "#include \"x.h\"\nint g(other::legacy::Y &y) { return y.v; }\n";
    probe("zzg_q5_minimal", &[x, ("a.cpp", &a), ("b.cpp", b)], &two_tus(&[], &["-DO"]), "");
    // With a stayer (S2) and a policy.
    let x = ("x.h", "#ifdef O\nnamespace other {\n#endif\nnamespace legacy {\nstruct Y { int v; };\nint w();\nstruct Z { int v; };\n}\n#ifdef O\n}\n#endif\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    let b = "#include \"x.h\"\nint g(other::legacy::Y &y) { return y.v + other::legacy::w(); }\n";
    for (t, pol) in [("s2", ""), ("policy_z", "stay legacy::Z\n")] {
        probe(&format!("zzg_q5_mixed_{t}"), &[x, ("a.cpp", &a), ("b.cpp", b)], &two_tus(&[], &["-DO"]), pol);
    }
    // The macro form.
    let x = ("x.h", "#ifdef O\n#define OTHER_BEGIN namespace other {\n#define OTHER_END }\n#else\n#define OTHER_BEGIN\n#define OTHER_END\n#endif\nOTHER_BEGIN\nnamespace legacy {\nstruct Y { int v; };\n}\nOTHER_END\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v; }}\n{MINE}");
    probe("zzg_q5_macro", &[x, ("a.cpp", &a), ("b.cpp", b.replace(" + other::legacy::w()", "").as_str())], &two_tus(&[], &["-DO"]), "");
    // One TU, the header included twice (once under O).
    let x = ("x.h", "#ifdef O\nnamespace other {\n#endif\nnamespace legacy {\nstruct Y { int v; };\n}\n#ifdef O\n}\n#endif\n");
    let m = format!("#include \"x.h\"\n#define O\n#include \"x.h\"\nint f($(legacy::Y) &y, other::legacy::Y &oy) {{ return y.v + oy.v; }}\n{MINE}");
    probe("zzg_q5_one_tu_twice", &[x, ("a.cpp", &m)], &[("a.cpp", &[][..])], "");
    // The inverse: a file-scope `legacy` in one reading and a nested `legacy::legacy`... (O
    // names a namespace under from: `namespace legacy { namespace legacy {`).
    let x = ("x.h", "#ifdef O\nnamespace legacy {\n#endif\nnamespace legacy {\nstruct Y { int v; };\n}\n#ifdef O\n}\n#endif\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v; }}\n{MINE}");
    let b = "#include \"x.h\"\nint g($(legacy::legacy::Y) &y) { return y.v; }\n";
    probe("zzg_q5_nested_root_name", &[x, ("a.cpp", &a), ("b.cpp", b)], &two_tus(&[], &["-DO"]), "");
}

// =====================================================================
// Q6: H2 (improper nesting without conflicting bounds).
#[test]
fn zzg_q6_h2() {
    let x = ("x.h", "namespace legacy {\n#ifdef A\nnamespace a {\n#endif\n#ifdef B\nnamespace b {\n#endif\nstruct Y { int v; };\n#ifdef A\n}\n#endif\nstruct T { int v; };\n#ifdef B\n}\n#endif\nstruct U { int v; };\n}\n");
    let a = format!("#include \"x.h\"\nint f($(legacy::a::Y) &y) {{ return y.v; }}\nint ft($(legacy::T) &t) {{ return t.v; }}\n");
    let b = format!("#include \"x.h\"\nint g($(legacy::b::Y) &y) {{ return y.v; }}\nint gt($(legacy::b::T) &t) {{ return t.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_ay", "stay legacy::a::Y\n"), ("stay_by", "stay legacy::b::Y\n"), ("stay_u", "stay legacy::U\n")] {
        probe(&format!("zzg_q6_overlap_{t}"), &[x, ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&["-DA"], &["-DB"]), pol);
    }
}

// =====================================================================
// Round 2.
#[test]
fn zzg_r2_linkage_more() {
    // extern "C" with a policy stayer (a struct) inside the cross-file block.
    let x1 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"lopen.h\"\nstruct Y { int v; };\nstruct Q { int v; };\n#include \"lclose.h\"\nstruct Z { int v; };\n}\n");
    let a1 = format!("#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Q) &q) {{ return y.v + q.v; }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (lk, open) in [("cxx", "extern \"C++\" {\n"), ("c", "extern \"C\" {\n")] {
        for (t, pol) in [("stay_q", "stay legacy::Q\n"), ("stay_a", "stay legacy::A\n"), ("stay_z", "stay legacy::Z\n"), ("none", "")] {
            probe(&format!("zzg_r2_{lk}_struct_{t}"), &[("lopen.h", open), ("lclose.h", "}\n"), x1, ("a.cpp", &a1)], &[("a.cpp", &[][..])], pol);
        }
    }
    // The cross-file linkage block inside a nested opening.
    let x2 = ("x.h", "namespace legacy {\nnamespace d {\nstruct A { int v; };\n#include \"lopen.h\"\nstruct Y { int v; };\nstruct Q { int v; };\n#include \"lclose.h\"\n}\nstruct Z { int v; };\n}\n");
    let a2 = format!("#include \"x.h\"\nint f($(legacy::d::Y) &y, $(legacy::d::Q) &q) {{ return y.v + q.v; }}\nint fa($(legacy::d::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("stay_q", "stay legacy::d::Q\n"), ("stay_z", "stay legacy::Z\n")] {
        probe(&format!("zzg_r2_cxx_in_nested_{t}"), &[("lopen.h", "extern \"C++\" {\n"), ("lclose.h", "}\n"), x2, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
    }
    // In a header included in the middle of the block (the block spans x.h and l.inc).
    let x3 = ("x.h", "namespace legacy {\nstruct A { int v; };\nextern \"C++\" {\nstruct Y { int v; };\n#include \"l.inc\"\nstruct Z { int v; };\n}\n");
    let a3 = format!("#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Q) &q) {{ return y.v + q.v; }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("stay_y", "stay legacy::Y\n"), ("stay_a", "stay legacy::A\n")] {
        probe(&format!("zzg_r2_cxx_closed_in_inc_{t}"), &[("l.inc", "struct Q { int v; };\n}\n"), x3, ("a.cpp", &a3)], &[("a.cpp", &[][..])], pol);
    }
}

#[test]
fn zzg_r2_foreign_more() {
    // A foreign namespace inside a nested opening (the barrier on a non-root opening).
    let x1 = ("x.h", "namespace legacy {\nnamespace detail {\nstruct A { int v; };\n#include \"open.h\"\nstruct Y { int v; };\nint w();\n#include \"close.h\"\n}\nstruct Z { int v; };\nstruct T { int v; };\n}\n");
    let a1 = format!("#include \"x.h\"\nint f($(legacy::detail::v2::Y) &y) {{ return y.v + $(legacy::detail::v2::w)(); }}\nint fa($(legacy::detail::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z, $(legacy::T) &t) {{ return z.v + t.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_z", "stay legacy::Z\n"), ("stay_a", "stay legacy::detail::A\n")] {
        probe(&format!("zzg_r2_foreign_in_nested_{t}"), &[("open.h", "namespace v2 {\n"), ("close.h", "}\n"), x1, ("a.cpp", &a1)], &[("a.cpp", &[][..])], pol);
    }
    // inner.h (included in x.h's root) holds the pair and then a whole nested opening.
    let inner = ("inner.h", "#include \"open.h\"\nstruct Y { int v; };\n#include \"close.h\"\nnamespace d {\nstruct D { int v; };\nint dw();\n}\n");
    let x2 = ("x.h", "namespace legacy {\nstruct A { int v; };\n#include \"inner.h\"\nstruct Z { int v; };\n}\n");
    let a2 = format!("#include \"x.h\"\nint f($(legacy::v2::Y) &y, $(legacy::d::D) &d) {{ return y.v + d.v + $(legacy::d::dw)(); }}\nint fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE}");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
        probe(&format!("zzg_r2_inner_holds_pair_{t}"), &[("open.h", "namespace v2 {\n"), ("close.h", "}\n"), inner, x2, ("a.cpp", &a2)], &[("a.cpp", &[][..])], pol);
    }
    // Control: the conditional `other` in the includer (MF2 covers it).
    let y = ("y.h", "namespace legacy {\nstruct Y { int v; };\n}\n");
    let x3 = ("x.h", "#ifdef O\nnamespace other {\n#endif\n#include \"y.h\"\n#ifdef O\n}\n#endif\n");
    let a3 = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v; }}\n{MINE}");
    let b3 = "#include \"x.h\"\nint g(other::legacy::Y &y) { return y.v; }\n";
    probe("zzg_r2_q5_control_includer", &[y, x3, ("a.cpp", &a3), ("b.cpp", b3)], &two_tus(&[], &["-DO"]), "");
}

#[test]
fn zzg_r3_minimal() {
    let x = ("x.h", "namespace legacy {\n#include \"lopen.h\"\nstruct Y { int v; };\nstruct Q { int v; };\n#include \"lclose.h\"\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Q) &q) { return y.v + q.v; }\n");
    probe("zzg_r3_wg1_minimal", &[("lopen.h", "extern \"C++\" {\n"), ("lclose.h", "}\n"), x, a], &[("a.cpp", &[][..])], "stay legacy::Q\n");
    // WG2 minimal: an explicit specialisation whose body spans two headers.
    let xs = ("x.h", "namespace legacy {\ntemplate <class T> struct P { T v; };\n}\n");
    let ys = ("y.h", "#include \"x.h\"\nnamespace legacy {\nint w();\n#include \"sopen.h\"\nint v;\n#include \"sclose.h\"\n}\n");
    let a = ("a.cpp", "#include \"y.h\"\nint u() { return $(legacy::P)<int>{}.v + $(legacy::w)(); }\n");
    probe("zzg_r3_wg2_minimal", &[xs, ys, ("sopen.h", "template <> struct P<int> {\n"), ("sclose.h", "};\n"), a], &[("a.cpp", &[][..])], "");
}

#[test]
fn zzg_r4_controls() {
    // Single-file linkage block inside the root with a stayer inside it (control for WG1).
    let x = ("x.h", "namespace legacy {\nextern \"C++\" {\nstruct Y { int v; };\nstruct Q { int v; };\n}\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Q) &q) { return y.v + q.v; }\n");
    probe("zzg_r4_linkage_one_file", &[x, a], &[("a.cpp", &[][..])], "stay legacy::Q\n");
    // A single-file linkage block whose body includes a header.
    let x = ("x.h", "namespace legacy {\nextern \"C++\" {\n#include \"body.h\"\n}\n}\n");
    probe("zzg_r4_linkage_includes_body", &[x, ("body.h", "struct Y { int v; };\nstruct Q { int v; };\n"), a], &[("a.cpp", &[][..])], "stay legacy::Q\n");
}

#[test]
fn zzg_r5_linkage_movers() {
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n");
    // Braced linkage block, movers only.
    probe("zzg_r5_braced_cxx_movers", &[("x.h", "namespace legacy {\nextern \"C++\" {\nstruct Y { int v; };\n}\nstruct Z { int v; };\n}\n"), a], &[("a.cpp", &[][..])], "");
    probe("zzg_r5_braced_c_movers", &[("x.h", "namespace legacy {\nextern \"C\" {\nstruct Y { int v; };\n}\nstruct Z { int v; };\n}\n"), a], &[("a.cpp", &[][..])], "");
    // Braced, a mover inside and a stayer outside.
    probe("zzg_r5_braced_cxx_stay_z", &[("x.h", "namespace legacy {\nextern \"C++\" {\nstruct Y { int v; };\n}\nstruct Z { int v; };\n}\n"), ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Z) &z) { return y.v + z.v; }\n")], &[("a.cpp", &[][..])], "stay legacy::Z\n");
    // Unbraced: `extern "C++" struct ...` is not valid; a function declaration with C linkage and a definition.
    probe("zzg_r5_unbraced_c_fn", &[("x.h", "namespace legacy {\nextern \"C\" int cf();\nstruct Y { int v; };\n}\n"), ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n")], &[("a.cpp", &[][..])], "");
    probe("zzg_r5_unbraced_cxx_fn_def", &[("x.h", "namespace legacy {\nextern \"C++\" inline int cf() { return 1; }\nstruct Y { int v; };\n}\n"), ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v + $(legacy::cf)(); }\n")], &[("a.cpp", &[][..])], "");
}

#[test]
fn zzg_r6_keyword_in_header() {
    // R1's gap: the `namespace NAME` keyword in a header, the braces in the includer.
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::detail::Q) &q) { return y.v + q.v; }\n");
    let x = ("x.h", "namespace legacy {\n#include \"kw.h\"\n{\nstruct Q { int v; };\n}\nstruct Y { int v; };\n}\n");
    for (t, pol) in [("none", ""), ("stay_q", "stay legacy::detail::Q\n"), ("stay_y", "stay legacy::Y\n")] {
        probe(&format!("zzg_r6_kw_nested_{t}"), &[("kw.h", "namespace detail\n"), x, a], &[("a.cpp", &[][..])], pol);
    }
    let a2 = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n");
    probe("zzg_r6_kw_root", &[("kw.h", "namespace legacy\n"), ("x.h", "#include \"kw.h\"\n{\nstruct Y { int v; };\n}\n"), a2], &[("a.cpp", &[][..])], "");
}
