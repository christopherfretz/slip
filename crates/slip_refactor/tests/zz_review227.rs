//! review-227 probes (zz, not landed): a copy of relocate_render.rs with the probes at its end.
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

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slip_kiln::ParseOptions;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BarrierKind, BlockDecision, BlockDisposition, BlockRefusalKind, FACT_KIND_MEMBERS,
    FACT_KIND_OWNERSHIP, MembersFact, MigrateRule, OwnershipFact, Policy, StayReason,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{FoldOptions, FoldOutput, fold};
use slip_refactor::relocate::{BlobSink, ObserverFacts, extract_facts, publish_facts};

thread_local! {
    static ZZ_RULE: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

fn rule() -> MigrateRule {
    ZZ_RULE.with(|r| r.borrow().clone()).map_or_else(
        || MigrateRule::parse("legacy", "acme").unwrap(),
        |(a, b)| MigrateRule::parse(&a, &b).unwrap(),
    )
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
    /// The ownership the map ran with; the fold checks completeness against it.
    ownership: Ownership,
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
        Ok(Fixture {
            tree,
            store,
            shards: BuiltShards { items },
            files_map,
            extracted,
            sources,
            ownership,
        })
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
        // `$(spelling|=text)`: the post image writes `text` whatever the plan (a
        // spelling a rule would write, checked to compile or not).
        if let Some(lit) = m.name.strip_prefix('=') {
            edits.push((m.lo, m.hi - m.lo, lit.as_bytes().to_vec(), 3));
            continue;
        }
        // `$(spelling|~file:needle:name)`: a name that is no unit's (an enumerator):
        // moved iff no member recorded at the first offset of `needle` in `file` stays.
        if let Some(spec) = m.name.strip_prefix('~') {
            let mut it = spec.splitn(3, ':');
            let (f, needle, full) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
            let src = &fx.sources.iter().find(|(r, _, _)| r == f).expect("~ file").1;
            let o = src.find(needle).expect("~ needle") as u64;
            let fp = fx.path(f);
            let mut keys = Vec::new();
            for obs in &fx.extracted {
                for (blob, _) in obs.blobs.values() {
                    if blob.file != fp {
                        continue;
                    }
                    if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                        for op in MembersFact::from_bytes(pl).unwrap().openings {
                            keys.extend(
                                op.members.iter().filter(|u| u.lo <= o && o < u.hi).map(|u| u.key),
                            );
                        }
                    }
                }
            }
            assert!(!keys.is_empty(), "~ mark {spec}: no member at {o}");
            let stays = keys.iter().any(|k| done.out.stay_set.contains(k));
            let name = if stays { full.to_owned() } else { full.replacen("legacy", "acme", 1) };
            let qualified = m.spelling.starts_with("legacy") || m.spelling.starts_with("::");
            let text = if qualified { name } else { format!("::{name}") };
            edits.push((m.lo, m.hi - m.lo, text.into_bytes(), 3));
            continue;
        }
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
    let done = converge(tag, files, obs, policy);
    check_images(tag, &done, obs);
    done
}

/// [`run`] without the image check.
fn converge(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> Done {
    let fx = Fixture::build(tag, files, obs);
    let mut pins: Vec<Digest> = Vec::new();
    let mut rounds = Vec::new();
    let mut last = None;
    for _ in 0..4 {
        let mut opts = FoldOptions::new(rule(), fx.ownership.clone());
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
    Done { fx, out, rounds }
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

// ===================================================================================
// MF1 (WB1, WB2): one header, several inclusions in one TU.

/// WB1: `x.h` included at file scope and again nested in `namespace legacy`: two views of
/// one text and two entities (`legacy::Y`, `legacy::legacy::Y`) refuse `include_split`;
/// pinned, the header stays and the includer's block splits around its `#include`.
#[test]
fn render_mf1_wb1_file_scope_and_nested_views() {
    let r = run(
        "wb1",
        &[
            ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
            (
                "m.cpp",
                "#include \"x.h\"\nnamespace legacy {\n#include \"x.h\"\n\
                 struct Mine { $(Y|legacy::legacy::Y) a; };\n}\n\
                 $(legacy::Y) g1;\n$(legacy::legacy::Y) g2;\n$(legacy::Mine) g3;\n",
            ),
        ],
        &one("m.cpp"),
        "",
    );
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert!(r.stays("legacy::Y") && r.stays("legacy::legacy::Y"), "{}", r.summary());
    assert!(!r.stays("legacy::Mine"), "{}", r.summary());
    assert_eq!(r.dispositions("x.h"), [STAY], "{}", r.summary());
}

/// WB2 and its order variant: `x.h` written by a macro, included twice; the first or the
/// second inclusion defines `D`, first declared in a dependency (S1). The block holds `D`
/// and `Y` whatever the order: one text, a stayer and a mover, refused and pinned.
#[test]
fn render_mf1_wb2_s1_member_either_order() {
    let mut stays = Vec::new();
    for (tag, first, second) in [
        ("wb2_d_first", "struct D { int v; };", "struct Y {};"),
        ("wb2_d_second", "struct Y {};", "struct D { int v; };"),
    ] {
        let m = format!(
            "#include \"d.h\"\n#define DECL {first}\n#include \"x.h\"\n#undef DECL\n\
             #define DECL {second}\n#include \"x.h\"\n\
             int f($(legacy::D) &d) {{ return d.v; }}\n$(legacy::Y) gy;\n"
        );
        let r = run(
            tag,
            &[
                ("dep/d.h", "namespace legacy {\nstruct D;\n}\n"),
                ("x.h", "namespace legacy {\nDECL\n}\n"),
                ("m.cpp", &m),
            ],
            &one("m.cpp"),
            "",
        );
        assert_eq!(r.reasons("legacy::D"), [StayReason::S1Dependency], "{tag}: {}", r.summary());
        assert!(r.refused_any(0, "x.h"), "{tag}: {}", r.summary());
        assert_eq!(r.dispositions("x.h"), [STAY], "{tag}: {}", r.summary());
        stays.push((r.stays("legacy::D"), r.stays("legacy::Y")));
    }
    assert_eq!(stays[0], stays[1], "the result does not depend on the order");
}

/// MF3's twice-included header (`DECL` = `void sfn();`, then `struct Y {};`): no longer
/// `unit_unknown`; `sfn` stays by S2, so `Y` (same text) is refused and pinned.
#[test]
fn render_mf1_twice_included_macro_header() {
    let r = run(
        "mf1_twice_macro",
        &[
            ("x.h", "namespace legacy {\nDECL\n}\n"),
            (
                "m.cpp",
                "#define DECL void sfn();\n#include \"x.h\"\n#undef DECL\n\
                 #define DECL struct Y {};\n#include \"x.h\"\n\
                 void u() { $(legacy::sfn)(); $(legacy::Y) y; (void)y; }\n",
            ),
        ],
        &one("m.cpp"),
        "",
    );
    assert_eq!(r.reasons("legacy::sfn"), [StayReason::S2DeclaredOnly], "{}", r.summary());
    assert!(r.refused_any(0, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::Y"), "{}", r.summary());
}

/// MF1 variants: three inclusions with three macro contexts (each order); an inclusion
/// through a second header; one inclusion under `#ifdef` and one not; the header's own
/// `#ifdef`. Every inclusion's members are recorded, so the S2 stayer always pins the rest.
#[test]
fn render_mf1_variants() {
    let decls = ["void sfn();", "struct Y {};", "enum E { e0 };"];
    for (o, order) in
        [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]].iter().enumerate()
    {
        let mut m = String::new();
        for &i in order {
            let _ = write!(m, "#define DECL {}\n#include \"x.h\"\n#undef DECL\n", decls[i]);
        }
        m.push_str("void u() { $(legacy::sfn)(); $(legacy::Y) y; (void)y; $(legacy::E) ev{}; (void)ev; }\n");
        let tag = format!("mf1_three_{o}");
        let r = run(
            &tag,
            &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", &m)],
            &one("m.cpp"),
            "",
        );
        assert!(r.refused_any(0, "x.h"), "{tag}: {}", r.summary());
        assert!(r.stays("legacy::Y") && r.stays("legacy::E"), "{tag}: {}", r.summary());
    }
    for (o, (a, b)) in
        [("void sfn();", "struct Y {};"), ("struct Y {};", "void sfn();")].iter().enumerate()
    {
        let tag = format!("mf1_second_header_{o}");
        let m = format!(
            "#define DECL {a}\n#include \"x.h\"\n#undef DECL\n#define DECL {b}\n\
             #include \"w.h\"\nvoid u() {{ $(legacy::sfn)(); $(legacy::Y) y; (void)y; }}\n"
        );
        let r = run(
            &tag,
            &[
                ("x.h", "namespace legacy {\nDECL\n}\n"),
                ("w.h", "#include \"x.h\"\n"),
                ("m.cpp", &m),
            ],
            &one("m.cpp"),
            "",
        );
        assert!(r.refused_any(0, "x.h") && r.stays("legacy::Y"), "{tag}: {}", r.summary());
    }
    for (o, (a, b)) in
        [("void sfn();", "struct Y {};"), ("struct Y {};", "void sfn();")].iter().enumerate()
    {
        let tag = format!("mf1_ifdef_{o}");
        let m = format!(
            "#define WANT\n#define DECL {a}\n#ifdef WANT\n#include \"x.h\"\n#endif\n#undef DECL\n\
             #define DECL {b}\n#include \"x.h\"\n\
             void u() {{ $(legacy::sfn)(); $(legacy::Y) y; (void)y; }}\n"
        );
        let r = run(
            &tag,
            &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", &m)],
            &one("m.cpp"),
            "",
        );
        assert!(r.refused_any(0, "x.h") && r.stays("legacy::Y"), "{tag}: {}", r.summary());
    }
    for (o, first) in [true, false].iter().enumerate() {
        let tag = format!("mf1_header_ifdef_{o}");
        let (a, b) =
            if *first { ("#define FIRST\n", "#undef FIRST\n") } else { ("", "#define FIRST\n") };
        let m = format!(
            "{a}#include \"x.h\"\n{b}#include \"x.h\"\n\
             void u() {{ $(legacy::sfn)(); $(legacy::Y) y; (void)y; }}\n"
        );
        let r = run(
            &tag,
            &[
                (
                    "x.h",
                    "namespace legacy {\n#ifdef FIRST\nvoid sfn();\n#else\nstruct Y {};\n#endif\n}\n",
                ),
                ("m.cpp", &m),
            ],
            &one("m.cpp"),
            "",
        );
        // Two member texts, one per branch: the block splits, no refusal is needed.
        assert!(r.stays("legacy::sfn") && !r.stays("legacy::Y"), "{tag}: {}", r.summary());
    }
}

/// MF1 variants: `#pragma once` and an include guard make the second inclusion empty;
/// one view, one text per member, no refusal; the S2 stayer and the mover split.
#[test]
fn render_mf1_second_inclusion_empty() {
    for (tag, x) in [
        ("mf1_pragma_once", "#pragma once\nnamespace legacy {\nvoid sfn();\nstruct Y {};\n}\n"),
        (
            "mf1_guard",
            "#ifndef X_H\n#define X_H\nnamespace legacy {\nvoid sfn();\nstruct Y {};\n}\n#endif\n",
        ),
    ] {
        let r = run(
            tag,
            &[
                ("x.h", x),
                (
                    "m.cpp",
                    "#include \"x.h\"\n#include \"x.h\"\n\
                     void u() { $(legacy::sfn)(); $(legacy::Y) y; (void)y; }\n",
                ),
            ],
            &one("m.cpp"),
            "",
        );
        assert!(r.rounds[0].is_empty(), "{tag}: {}", r.summary());
        assert!(r.stays("legacy::sfn") && !r.stays("legacy::Y"), "{tag}: {}", r.summary());
        assert_eq!(r.dispositions("x.h"), [BlockDisposition::Mixed], "{tag}: {}", r.summary());
    }
}

/// One text read two ways across observers with no macro or `#include` to explain it: a
/// TU-local `helper` first declared by a dependency in `a.cpp` (S1) and by the owned
/// header in `b.cpp` (a mover). No wrap splits one text: `include_split`, pinned.
#[test]
fn render_mf1_one_text_two_readings_across_observers() {
    let r = run(
        "mf1_one_text_two_tus",
        &[
            ("h.h", "namespace legacy {\nstatic int helper() { return 1; }\nstruct Mine {};\n}\n"),
            ("dep/d.h", "namespace legacy {\nstatic int helper();\n}\n"),
            (
                "a.cpp",
                "#include \"d.h\"\n#include \"h.h\"\nint ua() { return legacy::helper(); }\n",
            ),
            (
                "b.cpp",
                "#include \"h.h\"\nint ub() { return legacy::helper(); }\n$(legacy::Mine) gm;\n",
            ),
        ],
        &[("a.cpp", &[][..]), ("b.cpp", &[][..])],
        "",
    );
    assert!(r.refused(0, "h.h", IS), "{}", r.summary());
    assert!(!r.stays("legacy::Mine"), "{}", r.summary());
    assert_eq!(r.dispositions("h.h"), [BlockDisposition::Mixed], "{}", r.summary());
}

// ===================================================================================
// MF2 (WB3): a view that the fold never sees (an owned header included inside a
// namespace outside `--from`).

/// WB3, two-TU and one-TU forms, and the variants: under an inline namespace, under an
/// unnamed namespace, nested two deep, and in a read-only TU. Each view outside `--from`
/// is recorded, so the block is read two ways and refuses `include_split` until it stays.
#[test]
fn render_mf2_views_outside_from() {
    let x = ("x.h", "namespace legacy {\nstruct Y {};\n}\n");
    let m = ("m.cpp", "#include \"x.h\"\n$(legacy::Y) g1;\n");
    let cases: [(&str, (&str, &str), &str); 5] = [
        (
            "mf2_other",
            ("n.cpp", "namespace other {\n#include \"x.h\"\n}\nother::legacy::Y g2;\n"),
            "n.cpp",
        ),
        (
            "mf2_inline",
            ("n.cpp", "inline namespace v1 {\n#include \"x.h\"\n}\nv1::legacy::Y g2;\n"),
            "n.cpp",
        ),
        ("mf2_unnamed", ("n.cpp", "namespace {\n#include \"x.h\"\n}\nlegacy::Y g2;\n"), "n.cpp"),
        (
            "mf2_two_deep",
            (
                "n.cpp",
                "namespace o1 {\nnamespace o2 {\n#include \"x.h\"\n}\n}\no1::o2::legacy::Y g2;\n",
            ),
            "n.cpp",
        ),
        (
            "mf2_readonly_tu",
            ("dep/n.cpp", "namespace other {\n#include \"x.h\"\n}\nother::legacy::Y g2;\n"),
            "dep/n.cpp",
        ),
    ];
    for (tag, n, main) in cases {
        let r = run(tag, &[x, m, n], &[("m.cpp", &[][..]), (main, &[][..])], "");
        assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
        assert_eq!(r.dispositions("x.h"), [STAY], "{tag}: {}", r.summary());
        assert_eq!(r.reasons("legacy::Y"), [StayReason::S6Pin], "{tag}: {}", r.summary());
    }
    let r = run(
        "mf2_one_tu",
        &[
            x,
            (
                "m.cpp",
                "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\n\
                 $(legacy::Y) g1;\nother::legacy::Y g2;\n",
            ),
        ],
        &one("m.cpp"),
        "",
    );
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert_eq!(r.dispositions("x.h"), [STAY], "{}", r.summary());
    // Only ever included inside `other`: not a block of the migration at all.
    let r = run(
        "mf2_only_other",
        &[x, ("n.cpp", "namespace other {\n#include \"x.h\"\n}\nother::legacy::Y g2;\n")],
        &one("n.cpp"),
        "",
    );
    assert!(r.blocks("x.h").is_empty() && r.rounds[0].is_empty(), "{}", r.summary());
}

// ===================================================================================
// MF3: units written only at file scope with a qualified name (`outside_opening`).

/// The reviewer's shapes, with and without `stay`, and the variants: a member template's
/// explicit specialisation, an out-of-line member definition, a variable template's
/// specialisation and a declared-only friend class template. None is `unit_unknown`;
/// each follows its entity and its declarator is respelled (R7).
#[test]
fn render_mf3_outside_opening() {
    let h = "namespace legacy {\ntemplate <class T> struct P {};\n}\n";
    for (tag, policy, moves) in
        [("mf3_spec_stay", "stay legacy::P\n", false), ("mf3_spec_move", "", true)]
    {
        let r = run(
            tag,
            &[
                ("h.h", h),
                (
                    "c.cpp",
                    "#include \"h.h\"\ntemplate <> struct $(legacy::P|legacy::P<int>)<int> { int v; };\n\
                     namespace legacy {\nstruct Mine {};\n}\nint g = $(legacy::P|legacy::P<int>)<int>{}.v;\n",
                ),
            ],
            &one("c.cpp"),
            policy,
        );
        assert_eq!(r.stays("legacy::P<int>"), !moves, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::P"), !moves, "{tag}: {}", r.summary());
    }
    let hf = "namespace legacy {\ntemplate <class T> void fs(T) {}\n}\n";
    for (tag, decl, policy, moves) in [
        (
            "mf3_fn_spec_s2",
            "template <> void $(legacy::fs|legacy::fs<int>(int))<int>(int);",
            "",
            false,
        ),
        (
            "mf3_fn_spec_stay",
            "template <> void $(legacy::fs|legacy::fs<int>(int))<int>(int) {}",
            "stay legacy::fs\n",
            false,
        ),
        (
            "mf3_fn_spec_move",
            "template <> void $(legacy::fs|legacy::fs<int>(int))<int>(int) {}",
            "",
            true,
        ),
    ] {
        let c = format!(
            "#include \"h.h\"\n{decl}\nnamespace legacy {{\nstruct Mine {{}};\n}}\n\
             void u() {{ $(legacy::fs)(1); }}\n"
        );
        let r = run(tag, &[("h.h", hf), ("c.cpp", &c)], &one("c.cpp"), policy);
        assert_eq!(r.stays("legacy::fs<int>(int)"), !moves, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::fs"), !moves, "{tag}: {}", r.summary());
    }
    // A member template's explicit specialisation and an out-of-line member definition
    // at file scope: both written outside every opening; the unit is the class.
    for (tag, policy, moves) in
        [("mf3_member_stay", "stay legacy::S\n", false), ("mf3_member_move", "", true)]
    {
        let r = run(
            tag,
            &[
                (
                    "h.h",
                    "namespace legacy {\ntemplate <class T> struct S { template <class U> int mt(U) { return 0; } };\n\
                     struct C { void f(); };\n}\n",
                ),
                (
                    "c.cpp",
                    "#include \"h.h\"\n\
                     template <> template <> int $(legacy::S|legacy::S)<int>::mt<int>(int) { return 1; }\n\
                     void $(legacy::C|legacy::C)::f() {}\n\
                     namespace legacy {\nstruct Mine {};\n}\n\
                     int g = $(legacy::S)<int>{}.mt(1);\n",
                ),
            ],
            &one("c.cpp"),
            policy,
        );
        assert_eq!(r.stays("legacy::S"), !moves, "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::C"), "{tag}: {}", r.summary());
    }
    // A variable template's explicit specialisation at file scope.
    for (tag, policy, moves) in
        [("mf3_var_stay", "stay legacy::vt\n", false), ("mf3_var_move", "", true)]
    {
        let r = run(
            tag,
            &[
                ("h.h", "namespace legacy {\ntemplate <class T> constexpr int vt = 0;\n}\n"),
                (
                    "c.cpp",
                    "#include \"h.h\"\ntemplate <> constexpr int $(legacy::vt)<int> = 5;\n\
                     namespace legacy {\nstruct Mine {};\n}\nstatic_assert($(legacy::vt)<int> == 5);\n",
                ),
            ],
            &one("c.cpp"),
            policy,
        );
        assert_eq!(r.stays("legacy::vt"), !moves, "{tag}: {}", r.summary());
    }
}

// ===================================================================================
// WB4 (`09` §7 U4 as amended): an entity first declared by an unqualified friend
// declaration in class `C` is tied to `C`.

/// The reviewer's `friend/` shape: `hf` first declared as a friend of `Mine`, defined at
/// namespace scope in another block. Pinning either pins both; the call binds as before
/// (a fallback template at file scope would win if ADL lost `legacy::hf`).
#[test]
fn render_wb4_friend_then_namespace_definition() {
    let files: [(&str, &str); 3] = [
        ("h.h", "namespace legacy {\nstruct Mine { friend constexpr int hf(Mine); };\n}\n"),
        (
            "f.h",
            "#include \"h.h\"\nnamespace legacy {\nconstexpr int hf(Mine) { return 7; }\nstruct Other {};\n}\n",
        ),
        (
            "b.cpp",
            "#include \"f.h\"\ntemplate <class T> constexpr int hf(T) { return 2; }\n\
             static_assert(hf($(legacy::Mine){}) == 7);\n$(legacy::Other) go;\n",
        ),
    ];
    for (tag, policy) in [
        ("wb4_friend_class_pinned", "stay legacy::Mine\n"),
        ("wb4_friend_fn_pinned", "stay legacy::hf(legacy::Mine)\n"),
    ] {
        let r = run(tag, &files, &one("b.cpp"), policy);
        assert!(r.stays("legacy::Mine") && r.stays("legacy::hf"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Other"), "{tag}: {}", r.summary());
    }
    let r = run("wb4_friend_none_pinned", &files, &one("b.cpp"), "");
    assert!(!r.stays("legacy::Mine") && !r.stays("legacy::hf"), "{}", r.summary());
}

/// The reviewer's `friend2/` shape: `friend char ff(Mine);` then `char ff(Mine);`, used and
/// declared only (S2 pins `ff`), so the tie pins `Mine`; the call still binds to `ff`.
#[test]
fn render_wb4_friend_redeclared_declared_only() {
    let r = run(
        "wb4_friend2",
        &[
            (
                "h.h",
                "namespace legacy {\nstruct Mine { friend char ff(Mine); };\nchar ff(Mine);\nstruct Other {};\n}\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\ntemplate <class T> long ff(T);\n\
                 static_assert(sizeof(ff($(legacy::Mine){})) == 1);\n\
                 void u() { ff($(legacy::Mine){}); }\n$(legacy::Other) go;\n",
            ),
        ],
        &one("c.cpp"),
        "",
    );
    assert_eq!(r.reasons("legacy::ff"), [StayReason::S2DeclaredOnly], "{}", r.summary());
    assert_eq!(r.reasons("legacy::Mine"), [StayReason::S7Primary], "{}", r.summary());
    assert!(!r.stays("legacy::Other"), "{}", r.summary());
}

/// WB4 variants: a friend first declared in a class template; one entity befriended by
/// two classes with one pinned (both pinned); a friend defined in another TU; a friend
/// class first declared by the friend declaration then defined in the header; a
/// declared-only friend function template (WA5: the class's unit) and friend class
/// template (`stay` on the friend pins the class).
#[test]
fn render_wb4_variants() {
    // `Holder` instantiates `TM<int>` before `tf`'s namespace-scope declaration, so the
    // instantiated friend is `tf(TM<int> &)`'s first declaration.
    let r = run(
        "wb4_class_template",
        &[
            (
                "h.h",
                "namespace legacy {\ntemplate <class T> struct TM { friend char tf(TM &); };\n\
                 struct Holder { $(TM|legacy::TM)<int> t; };\nchar tf(TM<int> &);\nstruct Other {};\n}\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\ntemplate <class T> long tf(T &);\n\
                 void u($(legacy::TM)<int> &m) { tf(m); }\n\
                 static_assert(sizeof(tf(*($(legacy::TM)<int> *)nullptr)) == 1);\n$(legacy::Other) go;\n",
            ),
        ],
        &one("c.cpp"),
        "",
    );
    assert!(r.stays("legacy::TM"), "{}", r.summary());
    assert!(!r.stays("legacy::Other"), "{}", r.summary());

    let r = run(
        "wb4_two_classes",
        &[
            (
                "h.h",
                "namespace legacy {\nstruct B;\nstruct A { friend char fab(A &, B &); };\n\
                 struct Other {};\nstruct B { friend char fab(A &, B &); };\n}\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\ntemplate <class T, class U> long fab(T &, U &);\n\
                 static_assert(sizeof(fab(*($(legacy::A) *)nullptr, *($(legacy::B) *)nullptr)) == 1);\n\
                 $(legacy::Other) go;\n",
            ),
        ],
        &one("c.cpp"),
        "stay legacy::A\n",
    );
    assert!(r.stays("legacy::B") && r.stays("legacy::fab"), "{}", r.summary());
    assert!(!r.stays("legacy::Other"), "{}", r.summary());

    for (tag, policy) in
        [("wb4_other_tu_pin_class", "stay legacy::Mine\n"), ("wb4_other_tu_free", "")]
    {
        let r = run(
            tag,
            &[
                ("h.h", "namespace legacy {\nstruct Mine { friend constexpr int hf(Mine); };\n}\n"),
                (
                    "a.cpp",
                    "#include \"h.h\"\nnamespace legacy {\nconstexpr int hf(Mine) { return 7; }\nstruct Other {};\n}\n\
                     template <class T> constexpr int hf(T) { return 2; }\n\
                     static_assert(hf($(legacy::Mine){}) == 7);\n",
                ),
                ("b.cpp", "#include \"h.h\"\nint hb($(legacy::Mine) m);\n"),
            ],
            &[("a.cpp", &[][..]), ("b.cpp", &[][..])],
            policy,
        );
        let pinned = !policy.is_empty();
        assert_eq!(r.stays("legacy::hf"), pinned, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::Mine"), pinned, "{tag}: {}", r.summary());
    }

    for (tag, policy) in [
        ("wb4_friend_class_pin_bar", "stay legacy::Bar\n"),
        ("wb4_friend_class_pin_mine", "stay legacy::Mine\n"),
    ] {
        let r = run(
            tag,
            &[
                (
                    "h.h",
                    "namespace legacy {\nstruct Mine { friend class Bar; private: int p = 3; };\n\
                     class Bar { public: int get(Mine m) { return m.p; } };\nstruct Other {};\n}\n",
                ),
                (
                    "c.cpp",
                    "#include \"h.h\"\nint g = $(legacy::Bar){}.get($(legacy::Mine){});\n$(legacy::Other) go;\n",
                ),
            ],
            &one("c.cpp"),
            policy,
        );
        assert!(r.stays("legacy::Bar") && r.stays("legacy::Mine"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Other"), "{tag}: {}", r.summary());
    }

    // `friend class Bar;` alone (WB4's MF3 shape): no longer `unit_unknown`.
    let r = run(
        "wb4_friend_class_alone",
        &[
            (
                "h.h",
                "namespace legacy {\nstruct Mine { friend class Bar; };\nstruct Other {};\n}\n",
            ),
            ("c.cpp", "#include \"h.h\"\n$(legacy::Mine) gm;\n$(legacy::Other) go;\n"),
        ],
        &one("c.cpp"),
        "stay legacy::Bar\n",
    );
    assert!(r.stays("legacy::Mine") && !r.stays("legacy::Other"), "{}", r.summary());

    let r = run(
        "wb4_friend_fn_template",
        &[
            (
                "h.h",
                "namespace legacy {\nstruct Mine { template <class T> friend void ft(Mine &, T); };\nstruct Other {};\n}\n",
            ),
            (
                "c.cpp",
                "#include \"h.h\"\nvoid u($(legacy::Mine) &m) { ft(m, 1); }\n$(legacy::Other) go;\n",
            ),
        ],
        &one("c.cpp"),
        "",
    );
    assert_eq!(r.reasons("legacy::Mine"), [StayReason::S2DeclaredOnly], "{}", r.summary());
    assert!(!r.stays("legacy::Other"), "{}", r.summary());

    let r = run(
        "wb4_friend_class_template",
        &[
            (
                "h.h",
                "namespace legacy {\nstruct Mine { template <class T> friend class FT; };\nstruct Other {};\n}\n",
            ),
            ("c.cpp", "#include \"h.h\"\n$(legacy::Mine) gm;\n$(legacy::Other) go;\n"),
        ],
        &one("c.cpp"),
        "stay legacy::FT\n",
    );
    assert!(r.stays("legacy::Mine") && !r.stays("legacy::Other"), "{}", r.summary());
}

// ===================================================================================
// WP-192 review blockers C1 and C2 (WP-175 code).

/// C1: `LLVM`'s `Alignment.h` shape. `MB` is first declared by `friend struct MB;` in `A`,
/// then redeclared by the elaborated type specifier in `enc`'s parameter, inside `A`'s
/// text. That row is no namespace member at its own span: `MB` is written by `A`'s text
/// and its namespace-scope definition, and `A`, `MB` and `enc` keep one side. A fallback
/// template at file scope would win if ADL lost `legacy::enc`.
#[test]
fn render_c1_friend_then_elaborated_parameter() {
    let h = "namespace legacy {\nstruct A { friend struct MB; friend constexpr unsigned enc(struct MB a); };\n\
             struct MB { unsigned v = 4; };\nconstexpr unsigned enc(MB a) { return a.v; }\nstruct Other {};\n}\n";
    let c = "#include \"h.h\"\ntemplate <class T> constexpr unsigned enc(T) { return 9; }\n\
             static_assert(enc($(legacy::MB){}) == 4);\n$(legacy::A) ga;\n$(legacy::Other) go;\n";
    for (tag, policy) in [
        ("c1_none", ""),
        ("c1_stay_mb", "stay legacy::MB\n"),
        ("c1_stay_a", "stay legacy::A\n"),
        ("c1_stay_enc", "stay legacy::enc(legacy::MB)\n"),
    ] {
        let r = run(tag, &[("h.h", h), ("c.cpp", c)], &one("c.cpp"), policy);
        let s = r.stays("legacy::MB");
        assert_eq!(s, !policy.is_empty(), "{tag}: {}", r.summary());
        assert!(r.stays("legacy::A") == s && r.stays("legacy::enc") == s, "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Other"), "{tag}: {}", r.summary());
    }
}

/// C1's class (a fact assumes a declaration's semantic owner and its lexical place are the
/// same): a class first declared by a friend declaration, then redeclared by an
/// elaborated type specifier inside another declaration's text (a friend function's
/// return type, a template argument, a `typedef`, a member function's parameter, a friend
/// function template's, a friend specialisation's, a base specifier), and friends in a
/// local class and in an `extern "C"` block. None fails closed; `MB` keeps `A`'s side.
#[test]
fn render_c1_variants() {
    let tail = "struct Other {};\n}\n";
    let shapes: [(&str, String, &str); 14] = [
        (
            "c1v_ret",
            "struct A { friend struct MB; friend struct MB *mk(A); };\n\
             struct MB { int v = 5; };\nMB *mk(A) { static MB m; return &m; }\n"
                .to_owned(),
            "int r = mk($(legacy::A){})->v;\n$(legacy::MB) gm;\n",
        ),
        (
            "c1v_targ",
            "template <class T> struct Box { T *p = nullptr; };\n\
             struct A { friend struct MB; $(Box|legacy::Box)<struct MB> b; };\nstruct MB { int v = 5; };\n"
                .to_owned(),
            "$(legacy::MB) gm;\nbool r = $(legacy::A){}.b.p == nullptr;\n",
        ),
        (
            "c1v_typedef",
            "struct A { friend struct MB; typedef struct MB MBT; MBT *p = nullptr; };\n\
             struct MB { int v = 5; };\n"
                .to_owned(),
            "$(legacy::MB) gm;\nbool r = $(legacy::A){}.p == nullptr;\n",
        ),
        (
            "c1v_member_param",
            "struct A { friend struct MB; int f(struct MB *p); };\nstruct MB { int v = 5; };\n\
             inline int A::f(MB *p) { return p->v; }\n"
                .to_owned(),
            "$(legacy::MB) gm;\nint r = $(legacy::A){}.f(&gm);\n",
        ),
        (
            "c1v_fn_template",
            "struct A { friend struct MB; template <class T> friend int ft(struct MB *, T); };\n\
             struct MB { int v = 5; };\ntemplate <class T> int ft(MB *p, T) { return p->v; }\n"
                .to_owned(),
            "$(legacy::MB) gm;\nint r = ft(&gm, 1);\n",
        ),
        (
            "c1v_friend_spec",
            "template <class T> int fs(T *) { return 1; }\n\
             struct A { friend struct MB; friend int $(fs|legacy::fs)<>(struct MB *); };\n\
             struct MB { int v = 5; };\n"
                .to_owned(),
            "$(legacy::MB) gm;\nint r = $(legacy::fs)(&gm);\n",
        ),
        (
            "c1v_base",
            "template <class T> struct Box { T *p = nullptr; };\nstruct A { friend struct MB; };\n\
             struct D : $(Box|legacy::Box)<struct MB> {};\nstruct MB { int v = 5; };\n"
                .to_owned(),
            "$(legacy::MB) gm;\n$(legacy::D) gd;\n",
        ),
        (
            "c1v_hidden_def",
            "struct A { friend struct MB; friend int hd(A, struct MB *p) { return p != nullptr; } };\n\
             struct MB { int v = 5; };\n"
                .to_owned(),
            "$(legacy::MB) gm;\nint r = hd($(legacy::A){}, &gm);\n",
        ),
        (
            "c1v_second_class",
            "struct A { friend struct MB; };\nstruct Z { friend int zf(Z, struct MB *); };\n\
             struct MB { int v = 5; };\nint zf(Z, MB *p) { return p->v; }\n"
                .to_owned(),
            "$(legacy::MB) gm;\nint r = zf($(legacy::Z){}, &gm);\n",
        ),
        (
            "c1v_ns_fn_param",
            "struct A { friend struct MB; };\nint nf(struct MB *);\nstruct MB { int v = 5; };\n\
             int nf(MB *p) { return p->v; }\n"
                .to_owned(),
            "$(legacy::MB) gm;\nint r = $(legacy::nf)(&gm);\n",
        ),
        (
            "c1v_value_second_class",
            "struct A { friend struct MB; };\nstruct Z { friend int zv(Z, struct MB m); };\n\
             struct MB { int v = 5; };\nint zv(Z, MB m) { return m.v; }\n"
                .to_owned(),
            "$(legacy::MB) gm;\nint r = zv($(legacy::Z){}, gm);\n",
        ),
        (
            "c1v_value_ret",
            "struct A { friend struct MB; friend struct MB mv(A); };\nstruct MB { int v = 5; };\n\
             MB mv(A) { return {}; }\n"
                .to_owned(),
            "int r = mv($(legacy::A){}).v;\n$(legacy::MB) gm;\n",
        ),
        (
            "c1v_local_class",
            "inline int lf() { int lg(); struct L { friend int lg(); friend struct LM; }; return lg(); }\n\
             int lg() { return 1; }\nstruct A {};\n"
                .to_owned(),
            "int r = $(legacy::lf)();\n",
        ),
        (
            "c1v_extern_c",
            "extern \"C\" { struct CA { friend int slip_c1v_cfa(CA *); }; }\n\
             extern \"C\" int slip_c1v_cfa(CA *) { return 1; }\nstruct A {};\n"
                .to_owned(),
            "$(legacy::CA) gc;\nint r = slip_c1v_cfa(&gc);\n",
        ),
    ];
    for (tag, body, uses) in &shapes {
        let h = format!("namespace legacy {{\n{body}{tail}");
        let c = format!("#include \"h.h\"\n$(legacy::A) ga;\n$(legacy::Other) go;\n{uses}");
        for (sfx, policy) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
            let tag = format!("{tag}_{sfx}");
            let r = run(&tag, &[("h.h", &h), ("c.cpp", &c)], &one("c.cpp"), policy);
            assert_eq!(r.stays("legacy::A"), !policy.is_empty(), "{tag}: {}", r.summary());
            if body.contains("struct MB") {
                assert_eq!(r.stays("legacy::MB"), !policy.is_empty(), "{tag}: {}", r.summary());
            }
            assert!(!r.stays("legacy::Other"), "{tag}: {}", r.summary());
        }
    }
}

/// C2: a hidden friend of a read-only class template (the review's reduction). The
/// friend in the pattern is an entity of its own (WJ3), tied to `R`; `R` stays (S1), so
/// the friend does (S7). It is read-only, so it needs no member span: its ownership
/// entry says so. `fa` moves; an owned use finds the friend by ADL as before.
#[test]
fn render_c2_readonly_template_hidden_friend() {
    let tmpl = "namespace legacy { template<class T> struct R { friend constexpr int get(const R&) { return 0; } }; }\n";
    let r = run(
        "c2_base",
        &[
            ("dep/e.h", tmpl),
            ("a.cpp", "#include \"dep/e.h\"\nnamespace legacy { int fa() { return 0; } }\n"),
        ],
        &one("a.cpp"),
        "",
    );
    assert!(!r.stays("legacy::fa") && r.stays("legacy::R"), "{}", r.summary());
    assert_eq!(r.reasons("legacy::get"), [StayReason::S1Dependency], "{}", r.summary());
    let src = "#include \"dep/e.h\"\ntemplate <class T> constexpr int get(const T &) { return 2; }\n\
             static_assert(get($(legacy::R)<int>{}) == 0);\n\
             namespace legacy { int fa() { return get($(R|legacy::R)<int>{}); } }\nint u = $(legacy::fa)();\n";
    let r = run("c2_adl", &[("dep/e.h", tmpl), ("a.cpp", src)], &one("a.cpp"), "");
    assert!(!r.stays("legacy::fa"), "{}", r.summary());
    // A block-scope declaration in a read-only function template: the tie of `bx` to
    // `bf` (MF-H1) is a link; `bf` stays (S1), so `bx` does.
    let block = "namespace legacy { template <class T> int bf() { extern int bx; return bx; } }\n";
    let r = run(
        "c2_block_scope_readonly",
        &[
            ("dep/e.h", block),
            ("a.cpp", "#include \"dep/e.h\"\nnamespace legacy { int fa() { return 0; } }\n"),
        ],
        &one("a.cpp"),
        "",
    );
    assert!(!r.stays("legacy::fa") && r.stays("legacy::bf"), "{}", r.summary());
    // TU-local: the template in an unnamed namespace, read-only and owned (W3 lists the
    // friend in `local` already).
    let local = "namespace legacy { namespace { template<class T> struct UR { friend constexpr int uget(const UR&) { return 1; } }; } }\n";
    let src = "#include \"dep/e.h\"\ntemplate <class T> constexpr int uget(const T &) { return 2; }\n\
             static_assert(uget($(legacy::UR|=legacy::UR)<int>{}) == 1);\n\
             namespace legacy { int fa() { return 0; } }\n";
    let r = run("c2_local_readonly", &[("dep/e.h", local), ("a.cpp", src)], &one("a.cpp"), "");
    assert!(!r.stays("legacy::fa"), "{}", r.summary());
    let hdr = format!("{local}namespace legacy {{ struct Other {{}}; }}\n");
    // The test's names are program-wide only: the side of `UR` is the literal the use
    // is written with, which the image check proves.
    for (tag, policy, ur) in [
        ("c2_local_owned_none", "", "acme::UR"),
        ("c2_local_owned_stay", "stay legacy::(anonymous namespace)::UR\n", "legacy::UR"),
    ] {
        let main = format!(
            "#include \"h.h\"\ntemplate <class T> constexpr int uget(const T &) {{ return 2; }}\n\
             static_assert(uget($(legacy::UR|={ur})<int>{{}}) == 1);\n$(legacy::Other) go;\n"
        );
        let r = run(tag, &[("h.h", &hdr), ("c.cpp", &main)], &one("c.cpp"), policy);
        assert!(!r.stays("legacy::Other"), "{tag}: {}", r.summary());
    }
}

/// C2's class (a key from a template carries no entity information): hidden friends of a
/// class template, a partial specialisation, a member class template and a nested class
/// of a template; a friend function template, a friend class and a friend specialisation
/// in a class template; and a friend declared in one header and defined in another. Each
/// read-only (the class stays, `fa` moves) and owned (the class keeps its own side, its
/// friend with it; a policy `stay` of the friend pins the class). A fallback template at
/// file scope would win if ADL lost the friend.
#[test]
fn render_c2_variants() {
    // (tag, declarations in `legacy`, the class, uses at file scope, the friend)
    let shapes: [(&str, &str, &str, &str, &str); 8] = [
        (
            "c2v_template",
            "template <class T> struct TR { friend constexpr int tget(const TR &) { return 1; } };\n",
            "TR",
            "template <class T> constexpr int tget(const T &) { return 2; }\n\
             static_assert(tget($(legacy::TR)<int>{}) == 1);\n",
            "tget",
        ),
        (
            "c2v_partial",
            "template <class T> struct P {};\n\
             template <class T> struct P<T *> { friend constexpr int pget(const P &) { return 5; } };\n",
            "P",
            "template <class T> constexpr int pget(const T &) { return 2; }\n\
             static_assert(pget($(legacy::P)<int *>{}) == 5);\n",
            "pget",
        ),
        (
            "c2v_member_template",
            "struct M { template <class T> struct In { friend constexpr int mget(const In &) { return 6; } }; };\n",
            "M",
            "template <class T> constexpr int mget(const T &) { return 2; }\n\
             static_assert(mget($(legacy::M)::In<int>{}) == 6);\n",
            "mget",
        ),
        (
            "c2v_nested",
            "template <class T> struct N { struct In { friend constexpr int nget(const In &) { return 7; } }; };\n",
            "N",
            "template <class T> constexpr int nget(const T &) { return 2; }\n\
             static_assert(nget($(legacy::N)<int>::In{}) == 7);\n",
            "nget",
        ),
        (
            "c2v_friend_fn_template",
            "template <class T> struct FT {\n  template <class U> friend constexpr int fget(const FT &, U) { return 8; }\n};\n",
            "FT",
            "template <class T, class U> constexpr int fget(const T &, U) { return 2; }\n\
             static_assert(fget($(legacy::FT)<int>{}, 1) == 8);\n",
            "fget",
        ),
        (
            "c2v_friend_class",
            "template <class T> struct FC { friend struct FCF; private: int p = 9; };\n\
             struct FCF { template <class T> static constexpr int get(FC<T> c) { return c.p; } };\n",
            "FC",
            "static_assert($(legacy::FCF)::get($(legacy::FC)<int>{}) == 9);\n",
            "",
        ),
        (
            "c2v_friend_spec",
            "template <class U> constexpr int fsp(U u) { return u.p; }\n\
             template <class T> struct FS { friend constexpr int $(fsp|legacy::fsp)<>(FS); private: int p = 10; };\n",
            "FS",
            "static_assert($(legacy::fsp)($(legacy::FS)<int>{}) == 10);\n",
            "",
        ),
        (
            "c2v_declared_then_defined",
            "template <class T> struct H { friend int hd(const H &); };\n",
            "H",
            "",
            "",
        ),
    ];
    for (tag, decls, class, uses, friend) in shapes {
        let class_q = format!("legacy::{class}");
        // Read-only: the dependency's class stays, with every friend it writes.
        let dep = format!("namespace legacy {{\n{decls}}}\n");
        let mut files = vec![("dep/e.h".to_owned(), dep)];
        let a = if tag == "c2v_declared_then_defined" {
            // The friend declared in the dependency's template, defined in an owned
            // header: the definition is the friend of `H<int>`, tied to `H` (WJ3).
            files.push((
                "d.h".to_owned(),
                "#include \"dep/e.h\"\nnamespace legacy {\ninline int hd(const H<int> &) { return 3; }\n\
                 struct Other {};\n}\n"
                    .to_owned(),
            ));
            "#include \"d.h\"\nint r = hd($(legacy::H)<int>{});\n$(legacy::Other) go;\n\
             namespace legacy { int fa() { return 0; } }\n"
                .to_owned()
        } else {
            format!("#include \"dep/e.h\"\n{uses}namespace legacy {{ int fa() {{ return 0; }} }}\n")
        };
        files.push(("a.cpp".to_owned(), a));
        let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        let tag_ro = format!("{tag}_readonly");
        let r = run(&tag_ro, &refs, &one("a.cpp"), "");
        assert!(r.stays(&class_q) && !r.stays("legacy::fa"), "{tag_ro}: {}", r.summary());
        if tag == "c2v_declared_then_defined" {
            assert!(
                r.stays("legacy::hd(const legacy::H<int> &)") && !r.stays("legacy::Other"),
                "{tag_ro}: {}",
                r.summary()
            );
        }

        // Owned: the class and the friends it writes keep one side.
        let (h, c) = if tag == "c2v_declared_then_defined" {
            (
                "namespace legacy {\ntemplate <class T> struct H { friend int hd(const H &); };\n}\n"
                    .to_owned(),
                "#include \"d.h\"\nint r = hd($(legacy::H)<int>{});\n".to_owned(),
            )
        } else {
            (
                format!("namespace legacy {{\n{decls}struct Other {{}};\n}}\n"),
                format!("#include \"h.h\"\n{uses}$(legacy::Other) go;\n"),
            )
        };
        let mut owned = vec![("h.h", h.as_str()), ("c.cpp", c.as_str())];
        let d2 = "#include \"h.h\"\nnamespace legacy {\ninline int hd(const H<int> &) { return 3; }\n\
                  struct Other {};\n}\n";
        if tag == "c2v_declared_then_defined" {
            owned.push(("d.h", d2));
        }
        let mut policies =
            vec![("none", String::new()), ("stay_class", format!("stay {class_q}\n"))];
        if !friend.is_empty() {
            policies.push(("stay_friend", format!("stay legacy::{friend}\n")));
        }
        for (sfx, policy) in policies {
            let owned_tag = format!("{tag}_owned_{sfx}");
            let r = run(&owned_tag, &owned, &one("c.cpp"), &policy);
            assert_eq!(r.stays(&class_q), !policy.is_empty(), "{owned_tag}: {}", r.summary());
            if tag == "c2v_declared_then_defined" {
                assert_eq!(
                    r.stays("legacy::hd(const legacy::H<int> &)"),
                    !policy.is_empty(),
                    "{owned_tag}: {}",
                    r.summary()
                );
            }
            assert!(!r.stays("legacy::Other"), "{owned_tag}: {}", r.summary());
        }
    }
}

// ===================================================================================
// SF1: the reviewer's D7 and D8 survivors as tests with clang checks.

/// An explicit instantiation of a member written with a declaration by one macro
/// expansion in an owned block: the macro body names the pinned primary, refused as
/// `macro_body` and pinned, so the expansion stays with `Q`.
#[test]
fn render_sf1_macro_member_explicit_instantiation() {
    let r = run(
        "sf1_d7",
        &[
            ("q.h", "namespace legacy {\ntemplate <class T> struct Q { void m() {} };\n}\n"),
            (
                "m.cpp",
                "#include \"q.h\"\n#define M template void Q<int>::m(); struct Z {};\nnamespace legacy {\nM\n}\n",
            ),
        ],
        &one("m.cpp"),
        "stay legacy::Q\n",
    );
    assert!(!r.rounds[0].is_empty(), "{}", r.summary());
    assert!(r.stays("legacy::Z"), "{}", r.summary());
}

/// An explicit instantiation of a member two includes below a member-level `#include`:
/// it belongs to the includer's block and stays with its pinned primary `P`.
#[test]
fn render_sf1_two_level_member_explicit_instantiation() {
    let r = run(
        "sf1_d8",
        &[
            ("p.h", "namespace legacy {\ntemplate <class T> struct P { void m() {} };\n}\n"),
            ("b.h", "template void P<int>::m();\n"),
            ("a.h", "#include \"b.h\"\n"),
            (
                "m.cpp",
                "#include \"p.h\"\nnamespace legacy {\n#include \"a.h\"\nstruct Z {};\n}\n$(legacy::Z) gz;\n",
            ),
        ],
        &one("m.cpp"),
        "stay legacy::P\n",
    );
    assert!(!r.stays("legacy::Z"), "{}", r.summary());
    assert_eq!(r.dispositions("m.cpp"), [BlockDisposition::Mixed], "{}", r.summary());
}

// ===================================================================================
// FR5 MF-E1 (WC1): one text read two ways through the nesting of openings. A nested or
// inline opening exists in one reading and not in another, so one member text is a
// direct member of different blocks in different readings.

fn two_tus<'a>(a: &'a [&'a str], b: &'a [&'a str]) -> Vec<(&'static str, &'a [&'a str])> {
    vec![("a.cpp", a), ("b.cpp", b)]
}

/// Whether every entity displayed as `name` stays (an inline namespace's member and the
/// root's member of one name display alike), and there is at least one.
fn stays_every(r: &Done, name: &str) -> bool {
    let mut keys = BTreeSet::new();
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                for ent in OwnershipFact::from_bytes(pl).unwrap().entities {
                    if ent.name == name || ent.name.split('(').next() == Some(name) {
                        keys.insert(ent.key);
                    }
                }
            }
        }
    }
    !keys.is_empty() && keys.iter().all(|k| r.out.stay_set.contains(k))
}

/// Every block of `rel` stays whole.
fn all_stay(r: &Done, rel: &str) -> bool {
    !r.blocks(rel).is_empty() && r.blocks(rel).iter().all(|b| b.disposition == STAY)
}

const X_IFDEF_V2: &str = "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\n\
                          struct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct Z {};\n}\n";

/// The re-check's WC1: `#ifdef V2` around `namespace v2 {`, two TUs, `stay legacy::Y`.
/// `b.cpp`'s reading has the member inside `v2`: the root refuses `include_split` with
/// its subtree's movers, and `x.h` stays whole.
#[test]
fn render_mfe1_ifdef_nested_policy() {
    let r = run(
        "mfe1_ifdef_policy",
        &[
            ("x.h", X_IFDEF_V2),
            (
                "a.cpp",
                "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n$(legacy::Z) gz;\n",
            ),
            ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n"),
        ],
        &two_tus(&[], &["-DV2"]),
        "stay legacy::Y\n",
    );
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.stays("legacy::v2::Y") && r.stays("legacy::Z"), "{}", r.summary());
    assert!(all_stay(&r, "x.h"), "{}", r.summary());
}

/// The re-check's both-pinned probe: both readings stay. The span is a direct member of
/// two blocks; once the root has no movers it is kept whole although it holds a skipped
/// group, so the round converges.
#[test]
fn render_mfe1_ifdef_nested_both_pinned() {
    let r = run(
        "mfe1_both_pinned",
        &[
            ("x.h", X_IFDEF_V2),
            (
                "a.cpp",
                "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n$(legacy::Z) gz;\n",
            ),
            ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n"),
        ],
        &two_tus(&[], &["-DV2"]),
        "stay legacy::Y\nstay legacy::v2::Y\n",
    );
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(all_stay(&r, "x.h"), "{}", r.summary());
}

/// The re-check's macro form with S1: `cfg.h` defines `NS_OPEN` as `[inline] namespace v2 {`
/// or as nothing; a dependency declares `legacy::Y` in `a.cpp`. Also the `#ifdef` form.
#[test]
fn render_mfe1_macro_ns_open_s1() {
    let dep = ("dep/d.h", "namespace legacy {\nstruct Y;\n}\n");
    let xm = (
        "x.h",
        "#include \"cfg.h\"\nnamespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n",
    );
    let a =
        ("a.cpp", "#include \"d.h\"\n#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n");
    let b = (
        "b.cpp",
        "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n\
         namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
    );
    // An inline namespace's member displays as the root's: `legacy::Y`, spelled so.
    let b_inline = (
        "b.cpp",
        "#include \"x.h\"\nint g($(legacy::Y) &y) { return y.v; }\n\
         namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
    );
    for (tag, inline) in [("mfe1_macro_s1", ""), ("mfe1_macro_s1_inline", "inline ")] {
        let b = if inline.is_empty() { b } else { b_inline };
        let cfg = format!(
            "#ifdef V2\n#define NS_OPEN {inline}namespace v2 {{\n#define NS_CLOSE }}\n\
             #else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n"
        );
        let xi = format!(
            "namespace legacy {{\n#ifdef V2\n{inline}namespace v2 {{\n#endif\n\
             struct Y {{ int v; }};\n#ifdef V2\n}}\n#endif\n}}\n"
        );
        for (t, files) in [
            (format!("{tag}_macro"), vec![dep, xm, ("cfg.h", cfg.as_str()), a, b]),
            (format!("{tag}_ifdef"), vec![dep, ("x.h", xi.as_str()), a, b]),
        ] {
            let r = run(&t, &files, &two_tus(&[], &["-DV2"]), "");
            assert!(r.refused_any(0, "x.h"), "{t}: {}", r.summary());
            let yb = if inline.is_empty() { "legacy::v2::Y" } else { "legacy::Y" };
            assert!(stays_every(&r, yb) && !r.stays("legacy::Mine"), "{t}: {}", r.summary());
            assert!(all_stay(&r, "x.h"), "{t}: {}", r.summary());
        }
    }
}

/// The re-check's one-TU form: `x.h` included twice under different `NS_OPEN`, so one
/// text is `legacy::Y` (S1) and `legacy::inner::Y`.
#[test]
fn render_mfe1_one_tu_twice_ns_open() {
    for (tag, open) in
        [("mfe1_one_tu", "namespace inner {"), ("mfe1_one_tu_inline", "inline namespace inner {")]
    {
        // `legacy::Y` is ambiguous after an inline `inner::Y`, and both display as
        // `legacy::Y`: name neither when inline.
        let inline = open.starts_with("inline");
        let (use_y, use_inner) = if inline {
            ("", "")
        } else {
            (
                "int f($(legacy::Y) &y) { return y.v; }\n",
                "int g($(legacy::inner::Y) &y) { return y.v; }\n",
            )
        };
        let m = format!(
            "#include \"d.h\"\n#define NS_OPEN\n#define NS_CLOSE\n#include \"x.h\"\n#undef NS_OPEN\n\
             #undef NS_CLOSE\n#define NS_OPEN {open}\n#define NS_CLOSE }}\n#include \"x.h\"\n\
             {use_y}{use_inner}\
             namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n"
        );
        let r = run(
            tag,
            &[
                ("dep/d.h", "namespace legacy {\nstruct Y;\n}\n"),
                ("x.h", "namespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n"),
                ("m.cpp", &m),
            ],
            &one("m.cpp"),
            "",
        );
        assert!(r.refused_any(0, "x.h"), "{tag}: {}", r.summary());
        let inner = if inline { "legacy::Y" } else { "legacy::inner::Y" };
        assert!(stays_every(&r, inner) && !r.stays("legacy::Mine"), "{tag}: {}", r.summary());
        assert!(all_stay(&r, "x.h"), "{tag}: {}", r.summary());
    }
}

/// How a variant opens the nested namespace in reading B (and A).
#[derive(Clone, Copy, Debug)]
enum Ctl {
    /// `#ifdef V2` / `namespace v2 {` / `#endif`.
    Ifdef,
    /// `#if V2` (V2 is 0 or 1).
    If,
    /// A function-like macro `NS_OPEN(v2)`, defined as `namespace n {` or as nothing.
    FnMacro,
    /// `ABSL_NAMESPACE_BEGIN`-style: an inline namespace in one reading only.
    Absl,
    /// Two levels, `namespace v2 { namespace v3 {`, in one reading only.
    TwoLevel,
    /// Present in both readings, named `v1` in A and `v2` in B.
    Renamed,
}

impl Ctl {
    fn cfg(self) -> &'static str {
        match self {
            Ctl::FnMacro => {
                "#undef NS_OPEN\n#undef NS_CLOSE\n#ifdef V2\n#define NS_OPEN(n) namespace n {\n\
                 #define NS_CLOSE(n) }\n#else\n#define NS_OPEN(n)\n#define NS_CLOSE(n)\n#endif\n"
            }
            Ctl::Absl => {
                "#undef ABSL_NAMESPACE_BEGIN\n#undef ABSL_NAMESPACE_END\n#ifdef V2\n\
                 #define ABSL_NAMESPACE_BEGIN inline namespace lts_v2 {\n\
                 #define ABSL_NAMESPACE_END }\n#else\n#define ABSL_NAMESPACE_BEGIN\n\
                 #define ABSL_NAMESPACE_END\n#endif\n"
            }
            _ => "",
        }
    }

    fn open_close(self) -> (&'static str, &'static str) {
        match self {
            Ctl::Ifdef => ("#ifdef V2\nnamespace v2 {\n#endif\n", "#ifdef V2\n}\n#endif\n"),
            Ctl::If => ("#if V2\nnamespace v2 {\n#endif\n", "#if V2\n}\n#endif\n"),
            Ctl::FnMacro => ("NS_OPEN(v2)\n", "NS_CLOSE(v2)\n"),
            Ctl::Absl => ("ABSL_NAMESPACE_BEGIN\n", "ABSL_NAMESPACE_END\n"),
            Ctl::TwoLevel => {
                ("#ifdef V2\nnamespace v2 { namespace v3 {\n#endif\n", "#ifdef V2\n} }\n#endif\n")
            }
            Ctl::Renamed => ("#ifdef V2\nnamespace v2 {\n#else\nnamespace v1 {\n#endif\n", "}\n"),
        }
    }

    /// The qualified name of the conditional member in reading A and in reading B.
    fn names(self, base: &str) -> (String, String) {
        match self {
            Ctl::Ifdef | Ctl::If | Ctl::FnMacro => {
                (format!("legacy::{base}"), format!("legacy::v2::{base}"))
            }
            // An inline namespace's member displays (and is spelled) as the root's.
            Ctl::Absl => (format!("legacy::{base}"), format!("legacy::{base}")),
            Ctl::TwoLevel => (format!("legacy::{base}"), format!("legacy::v2::v3::{base}")),
            Ctl::Renamed => (format!("legacy::v1::{base}"), format!("legacy::v2::{base}")),
        }
    }

    /// The `-D` arguments of readings A and B.
    fn args(self) -> (&'static [&'static str], &'static [&'static str]) {
        match self {
            Ctl::If => (&["-DV2=0"], &["-DV2=1"]),
            _ => (&[], &["-DV2"]),
        }
    }

    /// The text that switches a TU from reading A to reading B between two inclusions.
    fn switch(self) -> (&'static str, &'static str) {
        match self {
            Ctl::If => ("#define V2 0\n", "#undef V2\n#define V2 1\n"),
            _ => ("", "#define V2\n"),
        }
    }
}

/// The stayer's rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    S1,
    S2,
    Policy,
}

/// The stayer's place: before, inside or after the conditional opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pos {
    Before,
    Inside,
    After,
}

/// A declaration of `name` (`Before`, `In`, `After`) for `kind`, and a use of the entity
/// `qual` spelled `spell`.
fn decl_and_use(kind: Kind, stayer: bool, name: &str, spell: &str, qual: &str) -> (String, String) {
    if stayer && kind == Kind::S2 {
        (format!("int {name}();\n"), format!("int u_{name}() {{ return $({spell}|{qual})(); }}\n"))
    } else {
        (
            format!("struct {name} {{ int v; }};\n"),
            format!("int u_{name}($({spell}|{qual}) &x) {{ return x.v; }}\n"),
        )
    }
}

/// One MF-E1 variant: the conditional opening `ctl`, the stayer `pos` and `kind`, two TUs
/// (`-D` per reading) or one TU including the header twice.
fn mfe1_variant(ctl: Ctl, pos: Pos, kind: Kind, one_tu: bool) {
    let tag =
        format!("mfe1_{ctl:?}_{pos:?}_{kind:?}_{}", if one_tu { "one_tu" } else { "two_tus" })
            .to_lowercase();
    let (open, close) = ctl.open_close();
    let (in_a, in_b) = ctl.names("In");
    let stayer_name = match pos {
        Pos::Before => "Before",
        Pos::Inside => "In",
        Pos::After => "After",
    };
    // The declarations at root level before and after the conditional region (two TUs only;
    // one TU including the header twice would redefine them).
    let (before_decl, before_use) =
        decl_and_use(kind, pos == Pos::Before, "Before", "legacy::Before", "legacy::Before");
    let (after_decl, after_use) =
        decl_and_use(kind, pos == Pos::After, "After", "legacy::After", "legacy::After");
    let (in_decl, _) = decl_and_use(kind, pos == Pos::Inside, "In", "x", "x");
    let mut x = String::new();
    if !ctl.cfg().is_empty() {
        x.push_str("#include \"cfg.h\"\n");
    }
    x.push_str("namespace legacy {\n");
    if !one_tu {
        x.push_str(&before_decl);
    }
    x.push_str(open);
    x.push_str(&in_decl);
    x.push_str(close);
    if !one_tu {
        x.push_str(&after_decl);
    }
    x.push_str("}\n");
    // S1: a dependency declares the stayer in reading A.
    let dep_name = match pos {
        Pos::Inside => in_a.clone(),
        Pos::Before => "legacy::Before".to_owned(),
        Pos::After => "legacy::After".to_owned(),
    };
    let dep = {
        let parts: Vec<&str> = dep_name.split("::").collect();
        let mut s = String::new();
        for p in &parts[..parts.len() - 1] {
            let _ = write!(s, "namespace {p} {{ ");
        }
        if pos != Pos::Inside && kind == Kind::S2 {
            let _ = write!(s, "int {}();", parts[parts.len() - 1]);
        } else {
            let _ = write!(s, "struct {};", parts[parts.len() - 1]);
        }
        for _ in &parts[..parts.len() - 1] {
            s.push_str(" }");
        }
        s.push('\n');
        s
    };
    let inc_dep = if kind == Kind::S1 { "#include \"d.h\"\n" } else { "" };
    let (_, use_in_a) = decl_and_use(kind, pos == Pos::Inside, "InA", &in_a, &in_a);
    let (_, use_in_b) = decl_and_use(kind, pos == Pos::Inside, "InB", &in_b, &in_b);
    // `legacy::In` is ambiguous once an inline `lts_v2::In` is declared too (one TU).
    let (use_in_a, use_in_b) = if one_tu && matches!(ctl, Ctl::Absl) {
        (String::new(), String::new())
    } else {
        (use_in_a, use_in_b)
    };
    let mine = "namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";
    let mut files: Vec<(String, String)> = vec![("x.h".to_owned(), x)];
    if !ctl.cfg().is_empty() {
        files.push(("cfg.h".to_owned(), ctl.cfg().to_owned()));
    }
    if kind == Kind::S1 {
        files.push(("dep/d.h".to_owned(), dep));
    }
    let policy = if kind == Kind::Policy {
        format!(
            "stay {}\n",
            match pos {
                Pos::Inside => in_a.clone(),
                Pos::Before => "legacy::Before".to_owned(),
                Pos::After => "legacy::After".to_owned(),
            }
        )
    } else {
        String::new()
    };
    let (args_a, args_b) = ctl.args();
    let obs: Vec<(&str, &[&str])> = if one_tu {
        let (sw_a, sw_b) = ctl.switch();
        files.push((
            "m.cpp".to_owned(),
            format!("{inc_dep}{sw_a}#include \"x.h\"\n{sw_b}#include \"x.h\"\n{use_in_a}{use_in_b}{mine}"),
        ));
        vec![("m.cpp", &[][..])]
    } else {
        files.push((
            "a.cpp".to_owned(),
            format!("{inc_dep}#include \"x.h\"\n{use_in_a}{before_use}{after_use}"),
        ));
        let inc_dep_b = if pos == Pos::Inside { "" } else { inc_dep };
        files.push((
            "b.cpp".to_owned(),
            format!("{inc_dep_b}#include \"x.h\"\n{use_in_b}{before_use}{after_use}{mine}"),
        ));
        two_tus(args_a, args_b)
    };
    let file_refs: Vec<(&str, &str)> =
        files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let r = run(&tag, &file_refs, &obs, &policy);
    if pos == Pos::Inside {
        // The stayer's text is the other reading's member too: refused, then kept whole.
        // (In one TU the header holds no mover when both readings stay at once: S2, both
        // declared only; or a policy line naming both, an inline namespace's member and
        // the root's displaying alike. It is then kept whole without a refusal.)
        let no_mover = one_tu && (kind == Kind::S2 || (kind == Kind::Policy && in_a == in_b));
        if !no_mover {
            assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
        }
        assert!(stays_every(&r, &in_a) && stays_every(&r, &in_b), "{tag}: {}", r.summary());
        assert!(all_stay(&r, "x.h"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    } else {
        // WP-193 K2 (the reading guard): the conditional opening's header is skipped in
        // one reading and its body lexed there, with no opening recorded at its offset.
        // That reading is unaccounted for the nested block (design-k1 §6, "the opening
        // header skipped and its body lexed in another reading: refuses"), so the root
        // refuses `include_split` and the header is kept whole. Before K2 the stayer was
        // kept and the block split; this is a known over-refusal, lifted only by a
        // finer guard (accounting per edited byte, package G2).
        assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
        assert!(r.stays(&format!("legacy::{stayer_name}")), "{tag}: {}", r.summary());
        assert!(all_stay(&r, "x.h"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    }
}

fn mfe1_variants(ctl: Ctl) {
    for kind in [Kind::S1, Kind::S2, Kind::Policy] {
        for pos in [Pos::Before, Pos::Inside, Pos::After] {
            mfe1_variant(ctl, pos, kind, false);
        }
        mfe1_variant(ctl, Pos::Inside, kind, true);
    }
}

#[test]
fn render_mfe1_variants_ifdef() {
    mfe1_variants(Ctl::Ifdef);
}

#[test]
fn render_mfe1_variants_if() {
    mfe1_variants(Ctl::If);
}

#[test]
fn render_mfe1_variants_function_like_macro() {
    mfe1_variants(Ctl::FnMacro);
}

#[test]
fn render_mfe1_variants_inline_one_reading() {
    mfe1_variants(Ctl::Absl);
}

#[test]
fn render_mfe1_variants_two_levels() {
    mfe1_variants(Ctl::TwoLevel);
}

#[test]
fn render_mfe1_variants_renamed() {
    mfe1_variants(Ctl::Renamed);
}

// ===================================================================================
// FR5 SF-E1: a block with no movers whose views disagree is kept, not refused (a refusal
// with no pins never converges).

/// `DECL` empty at file scope and `struct Y {};` inside `other`, and the reverse.
#[test]
fn render_sfe1_empty_inclusion_other_view() {
    for (tag, a, b) in [
        ("sfe1_emptyfs_other_mover", "", "struct Y {};"),
        ("sfe1_moverfs_other_empty", "struct Y {};", ""),
    ] {
        let fs_use = if a.is_empty() { "" } else { "$(legacy::Y) g1;\n" };
        let ot_use = if b.is_empty() { "" } else { "other::legacy::Y g2;\n" };
        let m = format!(
            "#define DECL {a}\n#include \"x.h\"\n#undef DECL\n#define DECL {b}\n\
             namespace other {{\n#include \"x.h\"\n}}\n\
             namespace legacy {{\nstruct Mine {{}};\n}}\n{fs_use}{ot_use}$(legacy::Mine) gm;\n"
        );
        let r =
            run(tag, &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", &m)], &one("m.cpp"), "");
        assert!(all_stay(&r, "x.h"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    }
}

/// `namespace legacy {}` included at file scope and inside `other`; and one that only
/// holds an alias.
#[test]
fn render_sfe1_empty_namespace_two_views() {
    let r = run(
        "sfe1_empty_ns",
        &[
            ("x.h", "namespace legacy {\n}\n"),
            (
                "m.cpp",
                "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\n\
                 namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
            ),
        ],
        &one("m.cpp"),
        "",
    );
    assert!(r.rounds[0].is_empty(), "{}", r.summary());
    assert!(all_stay(&r, "x.h"), "{}", r.summary());
}

/// An include guard inside the namespace, file scope first and `other` first.
#[test]
fn render_sfe1_guard_inside_namespace_both_orders() {
    let x = "namespace legacy {\n#ifndef X_H\n#define X_H\nstruct Y {};\n#endif\n}\n";
    for (tag, m) in [
        (
            "sfe1_guard_in_fs_then_other",
            "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\n$(legacy::Y) g1;\n\
             namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
        ),
        (
            "sfe1_guard_in_other_then_fs",
            "namespace other {\n#include \"x.h\"\n}\n#include \"x.h\"\nother::legacy::Y g2;\n\
             namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
        ),
    ] {
        let r = run(tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
        assert!(all_stay(&r, "x.h"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    }
}

// ===================================================================================
// FR5 SF-E2: a friend-first function of a class written only outside every opening.

/// `template <> struct legacy::P<int> { friend void fp(P); };` at file scope, `fp` used:
/// the tie reaches the specialisation's `outside` unit, which follows `P` (S2 on `fp`, or
/// a policy pin on `P`).
#[test]
fn render_sfe2_friend_in_outside_specialisation() {
    for (tag, policy) in
        [("sfe2_out_spec_friend_s2", ""), ("sfe2_out_spec_friend_stay", "stay legacy::P\n")]
    {
        let r = run(
            tag,
            &[
                (
                    "h.h",
                    "namespace legacy {\ntemplate <class T> struct P {};\nstruct Other {};\n}\n",
                ),
                (
                    "c.cpp",
                    "#include \"h.h\"\ntemplate <> struct $(legacy::P|legacy::P<int>)<int> { friend void fp(P); };\n\
                     void u() { fp($(legacy::P|legacy::P<int>)<int>{}); }\n$(legacy::Other) go;\n",
                ),
            ],
            &one("c.cpp"),
            policy,
        );
        assert!(r.stays("legacy::P") && r.stays("legacy::P<int>"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Other"), "{tag}: {}", r.summary());
    }
}

// ===================================================================================
// FR6 MF-F1 (WF1): a namespace opened by one included file and closed by another
// (`open.h` = `namespace v2 {`, `close.h` = `}`). The facts mark its enclosing opening
// (`foreign_opening`) and record its units there at the part of its text in the file,
// never at their own spans; the fold keeps that root whole.

/// Extracts and folds `files` once and returns the error, the extract's (prefixed
/// `extract: `) or the fold's: the case must fail closed.
fn fold_error(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> String {
    let fx = match Fixture::try_build(tag, files, obs) {
        Ok(fx) => fx,
        Err(e) => return format!("extract: {e}"),
    };
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone());
    opts.policy = Policy::parse(policy).unwrap();
    match fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts) {
        Ok(out) => panic!(
            "{tag}: expected the fold to fail closed; it gave {:?}",
            out.file_parts.values().map(|p| &p.blocks).collect::<Vec<_>>()
        ),
        Err(e) => e.to_string(),
    }
}

const OPEN_V2: (&str, &str) = ("open.h", "namespace v2 {\n");
const CLOSE_V2: (&str, &str) = ("close.h", "}\n");

/// The re-check's WF1 shapes: `v2` opened and closed by two headers inside `x.h`'s
/// `namespace legacy`, `w` declared only (S2), with no policy, `stay legacy::v2::Y`, and
/// `stay legacy::Z` (the stayer after the close). Refused at the root, `x.h` stays.
#[test]
fn render_mff1_wf1_unconditional() {
    let x = (
        "x.h",
        "namespace legacy {\n#include \"open.h\"\nstruct Y { int v; };\nint w();\n\
         #include \"close.h\"\nstruct Z { int v; };\n}\n",
    );
    let a = (
        "a.cpp",
        "#include \"x.h\"\nint f($(legacy::v2::Y) &y) { return y.v + $(legacy::v2::w)(); }\n\
         int fz($(legacy::Z) &z) { return z.v; }\nnamespace legacy {\nstruct Mine {};\n}\n\
         $(legacy::Mine) gm;\n",
    );
    for (tag, policy) in [
        ("mff1_wf1_unconditional_s2_inside", ""),
        ("mff1_wf1_unconditional_policy_y", "stay legacy::v2::Y\n"),
        ("mff1_wf1_unconditional_policy_z", "stay legacy::Z\n"),
    ] {
        let r = run(tag, &[OPEN_V2, CLOSE_V2, x, a], &one("a.cpp"), policy);
        assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
        assert_eq!(r.rounds.len(), 2, "{tag}: {}", r.summary());
        assert!(r.stays("legacy::v2::Y") && r.stays("legacy::Z"), "{tag}: {}", r.summary());
        assert!(all_stay(&r, "x.h") && !r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    }
}

/// The re-check's conditional form: the two includes under `#ifdef V2`, two TUs (`-DV2`
/// in `b.cpp`), `stay legacy::Y`, `stay legacy::v2::Y` and `stay legacy::Z`.
#[test]
fn render_mff1_open_close_headers_conditional() {
    let x = (
        "x.h",
        "namespace legacy {\n#ifdef V2\n#include \"open.h\"\n#endif\nstruct Y { int v; };\n\
         #ifdef V2\n#include \"close.h\"\n#endif\nstruct Z { int v; };\n}\n",
    );
    let a = (
        "a.cpp",
        "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n",
    );
    let b = (
        "b.cpp",
        "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\n\
         namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
    );
    for (tag, policy) in [
        ("mff1_open_close_headers_stay_y", "stay legacy::Y\n"),
        ("mff1_open_close_headers_stay_v2y", "stay legacy::v2::Y\n"),
        ("mff1_open_close_headers_stay_z", "stay legacy::Z\n"),
    ] {
        let r = run(tag, &[OPEN_V2, CLOSE_V2, x, a, b], &two_tus(&[], &["-DV2"]), policy);
        assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
        assert!(stays_every(&r, "legacy::Y") && r.stays("legacy::v2::Y"), "{tag}: {}", r.summary());
        assert!(all_stay(&r, "x.h") && !r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    }
}

/// The root opening itself written by included headers (`begin.h` = `namespace legacy {`,
/// `end.h` = `}`): no opening of `x.h` holds `Y`, so nothing would move its text while its
/// uses became `acme::Y`. With no stayer the mover check fails closed; with `w` declared
/// only, the stayer check does.
#[test]
fn render_mff1_root_by_headers_fails_closed() {
    let begin = ("begin.h", "namespace legacy {\n");
    let end = ("end.h", "}\n");
    let x = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\n#include \"end.h\"\n");
    let a = (
        "a.cpp",
        "#include \"x.h\"\nint f(legacy::Y &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n\
         legacy::Mine gm;\n",
    );
    let e = fold_error("mff1_root_by_headers_no_stayer", &[begin, end, x, a], &one("a.cpp"), "");
    assert!(e.contains("unit_unknown: owned unit legacy::Y"), "{e}");
    let x2 = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\nint w();\n#include \"end.h\"\n");
    let a2 = (
        "a.cpp",
        "#include \"x.h\"\nint f(legacy::Y &y) { return y.v + legacy::w(); }\n\
         namespace legacy {\nstruct Mine {};\n}\nlegacy::Mine gm;\n",
    );
    let e = fold_error("mff1_root_by_headers_s2", &[begin, end, x2, a2], &one("a.cpp"), "");
    assert!(e.contains("unit_unknown"), "{e}");
    // An explicit specialisation (a unit the fold's mover check does not see) of a template
    // declared in an opening, written between the headers: the extract fails closed.
    let x4 = (
        "x.h",
        "namespace legacy {\ntemplate <class T> struct P { T v; };\n}\n#include \"begin.h\"\n\
         template <> struct P<int> { int v; };\n#include \"end.h\"\n",
    );
    let a4 = (
        "a.cpp",
        "#include \"x.h\"\nint f(legacy::P<int> &p) { return p.v; }\nnamespace legacy {\nstruct Mine {};\n}\n\
         legacy::Mine gm;\n",
    );
    let e = fold_error("mff1_root_by_headers_spec", &[begin, end, x4, a4], &one("a.cpp"), "");
    assert!(e.contains("unit_unknown: owned unit legacy::P"), "{e}");
    // In a dependency the same headers are no error: nothing there moves.
    let xd = ("dep/x.h", "#include \"../begin.h\"\nstruct Y { int v; };\n#include \"../end.h\"\n");
    let ad = (
        "a.cpp",
        "#include \"dep/x.h\"\nint f(legacy::Y &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n\
         $(legacy::Mine) gm;\n",
    );
    let r = run("mff1_root_by_headers_dependency", &[begin, end, xd, ad], &one("a.cpp"), "");
    assert!(r.stays("legacy::Y") && !r.stays("legacy::Mine"), "{}", r.summary());
    // A whole opening inside the root written by headers: it carries the barrier over its
    // body, is refused and kept, and its mover never moves.
    let x3 = (
        "x.h",
        "#include \"begin.h\"\nnamespace v2 {\nstruct Y { int v; };\n}\n#include \"end.h\"\n",
    );
    let a3 = (
        "a.cpp",
        "#include \"x.h\"\nint f($(legacy::v2::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n\
         $(legacy::Mine) gm;\n",
    );
    let r = run("mff1_root_by_headers_nested_opening", &[begin, end, x3, a3], &one("a.cpp"), "");
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert!(r.stays("legacy::v2::Y") && all_stay(&r, "x.h"), "{}", r.summary());
    assert!(!r.stays("legacy::Mine"), "{}", r.summary());
}

/// How a variant writes the foreign opening.
#[derive(Clone, Copy, Debug)]
enum Foreign {
    /// `open.h` = `namespace v2 {`, `close.h` = `}`.
    Plain,
    /// Two levels: `namespace v2 { namespace v3 {` / `} }`.
    TwoLevels,
    /// The open header also declares `P`.
    OpenHoldsDecl,
    /// The headers in different directories.
    Dirs,
    /// The same open and close headers included twice: two openings of `v2`.
    Twice,
    /// `#include OPEN_H`, a macro naming the header.
    MacroInclude,
    /// An inline namespace (`ABSL_NAMESPACE_BEGIN` written in a header).
    Inline,
}

impl Foreign {
    /// `(files, open include, close include)`.
    fn headers(self) -> (Vec<(&'static str, &'static str)>, &'static str, &'static str) {
        let inc = "#include \"open.h\"\n";
        let cl = "#include \"close.h\"\n";
        match self {
            Foreign::Plain | Foreign::Twice => (vec![OPEN_V2, CLOSE_V2], inc, cl),
            Foreign::TwoLevels => {
                (vec![("open.h", "namespace v2 { namespace v3 {\n"), ("close.h", "} }\n")], inc, cl)
            }
            Foreign::OpenHoldsDecl => {
                (vec![("open.h", "namespace v2 {\nstruct P { int v; };\n"), CLOSE_V2], inc, cl)
            }
            Foreign::Dirs => (
                vec![("inc/open.h", "namespace v2 {\n"), ("sub/close.h", "}\n")],
                "#include \"inc/open.h\"\n",
                "#include \"sub/close.h\"\n",
            ),
            Foreign::MacroInclude => {
                (vec![OPEN_V2, CLOSE_V2], "#include OPEN_H\n", "#include CLOSE_H\n")
            }
            Foreign::Inline => (vec![("open.h", "inline namespace lts_1 {\n"), CLOSE_V2], inc, cl),
        }
    }

    /// The qualified name of a member of the foreign opening.
    fn name(self, base: &str) -> String {
        match self {
            Foreign::TwoLevels => format!("legacy::v2::v3::{base}"),
            // An inline namespace's member displays (and is spelled) as the root's.
            Foreign::Inline => format!("legacy::{base}"),
            _ => format!("legacy::v2::{base}"),
        }
    }
}

/// One MF-F1 variant: the foreign opening's form, the stayer's rule and place, and one TU
/// or two. Every form keeps `x.h` whole: refused at the root in round 1, pinned, kept.
fn mff1_variant(form: Foreign, pos: Pos, kind: Kind, two: bool) {
    let tag = format!("mff1_{form:?}_{pos:?}_{kind:?}_{}", if two { "two_tus" } else { "one_tu" })
        .to_lowercase();
    let (headers, open, close) = form.headers();
    let in_q = form.name("In");
    let m_q = form.name("M");
    let (before_decl, before_use) =
        decl_and_use(kind, pos == Pos::Before, "Before", "legacy::Before", "legacy::Before");
    let (after_decl, after_use) =
        decl_and_use(kind, pos == Pos::After, "After", "legacy::After", "legacy::After");
    let (in_decl, in_use) = decl_and_use(kind, pos == Pos::Inside, "In", &in_q, &in_q);
    let mut x = String::new();
    if matches!(form, Foreign::MacroInclude) {
        x.push_str("#define OPEN_H \"open.h\"\n#define CLOSE_H \"close.h\"\n");
    }
    x.push_str("namespace legacy {\n");
    x.push_str(&before_decl);
    x.push_str(open);
    x.push_str(&in_decl);
    x.push_str("struct M { int v; };\n");
    x.push_str(close);
    let mut uses = format!("{before_use}{in_use}int u_m($({m_q}) &m) {{ return m.v; }}\n");
    if matches!(form, Foreign::Twice) {
        x.push_str(open);
        x.push_str("struct M2 { int v; };\n");
        x.push_str(close);
        uses.push_str("int u_m2($(legacy::v2::M2) &m) { return m.v; }\n");
    }
    if matches!(form, Foreign::OpenHoldsDecl) {
        uses.push_str("int u_p($(legacy::v2::P) &p) { return p.v; }\n");
    }
    x.push_str(&after_decl);
    x.push_str("}\n");
    uses.push_str(&after_use);
    // S1: a dependency declares the stayer.
    let stayer_q = match pos {
        Pos::Inside => in_q.clone(),
        Pos::Before => "legacy::Before".to_owned(),
        Pos::After => "legacy::After".to_owned(),
    };
    let dep = {
        let parts: Vec<&str> = stayer_q.split("::").collect();
        let mut s = String::new();
        for (ix, p) in parts[..parts.len() - 1].iter().enumerate() {
            let inline = if ix > 0 && matches!(form, Foreign::Inline) { "inline " } else { "" };
            let _ = write!(s, "{inline}namespace {p} {{ ");
        }
        if matches!(form, Foreign::Inline) && pos == Pos::Inside {
            // `legacy::In` lives in the inline `lts_1`.
            s.clear();
            s.push_str("namespace legacy { inline namespace lts_1 { struct In; } }\n");
        } else {
            let _ = write!(s, "struct {};", parts[parts.len() - 1]);
            for _ in &parts[..parts.len() - 1] {
                s.push_str(" }");
            }
            s.push('\n');
        }
        s
    };
    let inc_dep = if kind == Kind::S1 { "#include \"d.h\"\n" } else { "" };
    let mine = "namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";
    let mut files: Vec<(String, String)> =
        headers.iter().map(|&(p, s)| (p.to_owned(), s.to_owned())).collect();
    files.push(("x.h".to_owned(), x));
    if kind == Kind::S1 {
        files.push(("dep/d.h".to_owned(), dep));
    }
    let policy = if kind == Kind::Policy { format!("stay {stayer_q}\n") } else { String::new() };
    let obs: Vec<(&str, &[&str])> = if two {
        files.push(("a.cpp".to_owned(), format!("{inc_dep}#include \"x.h\"\n{uses}")));
        files.push(("b.cpp".to_owned(), format!("{inc_dep}#include \"x.h\"\n{mine}")));
        two_tus(&[], &[])
    } else {
        files.push(("a.cpp".to_owned(), format!("{inc_dep}#include \"x.h\"\n{uses}{mine}")));
        vec![("a.cpp", &[][..])]
    };
    let file_refs: Vec<(&str, &str)> =
        files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let r = run(&tag, &file_refs, &obs, &policy);
    assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
    assert_eq!(r.rounds.len(), 2, "{tag}: {}", r.summary());
    assert!(r.stays(&stayer_q) && r.stays(&m_q), "{tag}: {}", r.summary());
    assert!(all_stay(&r, "x.h") && !r.stays("legacy::Mine"), "{tag}: {}", r.summary());
}

fn mff1_variants(form: Foreign) {
    for kind in [Kind::S1, Kind::S2, Kind::Policy] {
        for pos in [Pos::Before, Pos::Inside, Pos::After] {
            mff1_variant(form, pos, kind, true);
        }
        mff1_variant(form, Pos::Inside, kind, false);
    }
}

#[test]
fn render_mff1_variants_plain() {
    mff1_variants(Foreign::Plain);
}

#[test]
fn render_mff1_variants_two_levels() {
    mff1_variants(Foreign::TwoLevels);
}

#[test]
fn render_mff1_variants_open_holds_decl() {
    mff1_variants(Foreign::OpenHoldsDecl);
}

#[test]
fn render_mff1_variants_dirs() {
    mff1_variants(Foreign::Dirs);
}

#[test]
fn render_mff1_variants_twice() {
    mff1_variants(Foreign::Twice);
}

#[test]
fn render_mff1_variants_macro_include() {
    mff1_variants(Foreign::MacroInclude);
}

#[test]
fn render_mff1_variants_inline() {
    mff1_variants(Foreign::Inline);
}

// ===================================================================================
// FR6 SF-F1: conflicting block bounds at one offset (a close brace at different places
// by configuration) are a nesting split at the root, not a hard error.

/// The re-check's three-TU shape: `namespace v2 {` (under `V2`) closes before `Z` with
/// `EARLY` and after it without. With a stayer the root is refused and kept whole; with
/// none, nothing is wrapped and everything moves.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and c")]
fn render_sff1_moving_close() {
    let x = (
        "x.h",
        "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n\
         #if defined(V2) && defined(EARLY)\n}\n#endif\nstruct Z { int v; };\n\
         #if defined(V2) && !defined(EARLY)\n}\n#endif\nstruct W { int v; };\n}\n",
    );
    let a = (
        "a.cpp",
        "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint fz($(legacy::Z) &z) { return z.v; }\n\
         int fw($(legacy::W) &w) { return w.v; }\n",
    );
    let b = (
        "b.cpp",
        "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nint gz($(legacy::Z) &z) { return z.v; }\n",
    );
    let c = (
        "c.cpp",
        "#include \"x.h\"\nint h($(legacy::v2::Y) &y) { return y.v; }\nint hz($(legacy::v2::Z) &z) { return z.v; }\n\
         namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
    );
    let obs: Vec<(&str, &[&str])> =
        vec![("a.cpp", &[][..]), ("b.cpp", &["-DV2", "-DEARLY"][..]), ("c.cpp", &["-DV2"][..])];
    for (tag, policy) in [
        ("sff1_moving_close_stay_w", "stay legacy::W\n"),
        ("sff1_moving_close_stay_y", "stay legacy::Y\n"),
        ("sff1_moving_close_none", ""),
    ] {
        let r = run(tag, &[x, a, b, c], &obs, policy);
        // WP-193 K2: `a.cpp` skips `namespace v2 {` and lexes its body, recording no
        // opening there; the guard refuses even with no stayer (before K2, `none` moved
        // everything). A known over-refusal, as in `mfe1_variant`.
        assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
        assert!(all_stay(&r, "x.h") && stays_every(&r, "legacy::Z"), "{tag}: {}", r.summary());
        assert!(!r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    }
}

// ===================================================================================
// FR6 SF-F2: the intended behaviour of `nesting_split_roots`' second check.

/// The re-check's `zzf_q2b_stayer_one_reading_inside`: the mover `Y` lies in `v2` in
/// reading B, where `v2` also holds the S2 stayer `only2`. `Y`'s reading-A record (a root
/// member) lies inside `v2`'s body, whose subtree holds a stayer: refused although `Y`
/// itself never stays (the check's "or `j`'s subtree holds a stayer").
#[test]
fn render_sff2_stayer_one_reading_inside() {
    let r = run(
        "sff2_stayer_one_reading_inside",
        &[
            (
                "x.h",
                "namespace legacy {\n#ifdef V2\nnamespace v2 {\nint only2();\n#endif\nstruct Y { int v; };\n\
                 #ifdef V2\n}\n#endif\n}\n",
            ),
            ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n"),
            (
                "b.cpp",
                "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n\
                 int c2() { return $(legacy::v2::only2)(); }\n\
                 namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
            ),
        ],
        &two_tus(&[], &["-DV2"]),
        "",
    );
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(all_stay(&r, "x.h") && !r.stays("legacy::Mine"), "{}", r.summary());
}

/// The re-check's `zzf_q2g_walk_ancestors`: `Y`'s reading-A record starts after the nested
/// `namespace d { ... }` closed inside `v2`, so the last opening before it is `d`, which
/// does not hold it; the walk up to `v2` (whose subtree holds `only2`) flags the root.
#[test]
fn render_sff2_walk_ancestors() {
    let r = run(
        "sff2_walk_ancestors",
        &[
            (
                "x.h",
                "namespace legacy {\n#ifdef V2\nnamespace v2 {\nnamespace d { struct Dd { int v; }; }\n\
                 int only2();\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct T { int v; };\n}\n",
            ),
            (
                "a.cpp",
                "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\nint ft($(legacy::T) &t) { return t.v; }\n",
            ),
            (
                "b.cpp",
                "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n\
                 int c2() { return $(legacy::v2::only2)(); }\n\
                 namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
            ),
        ],
        &two_tus(&[], &["-DV2"]),
        "",
    );
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(all_stay(&r, "x.h") && !r.stays("legacy::Mine"), "{}", r.summary());
}

/// MF-F1 (FR6), the class of the mover check's exemption: member specialisations and a
/// member partial specialisation are ownership entities that are no unit (their unit is
/// the class), so an owned moving class holding them is no `unit_unknown`.
#[test]
fn render_mff1_member_specialisations_are_not_units() {
    let h = (
        "h.h",
        "namespace legacy {\ntemplate <class T> struct S {\n  void f();\n  static int x;\n\
         template <class U> int mt(U) { return 0; }\n  template <class U> struct M {};\n\
         template <class U> struct M<U *> { int p; };\n};\n\
         template <> inline void S<int>::f() {}\ntemplate <> int S<int>::x = 1;\n\
         template <> template <> inline int S<int>::mt<int>(int) { return 1; }\n\
         template <> template <class U> struct S<int>::M { int q; };\n}\n",
    );
    let c = (
        "c.cpp",
        "#include \"h.h\"\nint g() { $(legacy::S)<int> s; s.f(); return s.mt(1) + $(legacy::S)<int>::x\n\
         + $(legacy::S)<int>::M<char>{}.q + $(legacy::S)<long>::M<int *>{}.p; }\n",
    );
    for (tag, policy, moves) in [
        ("mff1_member_specs_move", "", true),
        ("mff1_member_specs_stay", "stay legacy::S\n", false),
    ] {
        let r = run(tag, &[h, c], &one("c.cpp"), policy);
        assert_eq!(r.stays("legacy::S"), !moves, "{tag}: {}", r.summary());
    }
}

// ===================================================================================
// FR7 (re-check g): every declaration under `--from` in an owned file is a member at
// its own span, or at a home span behind a barrier, or `outside`, or the extract fails
// closed (`spec/migrate.md` §2.2). MF-G1: every construct whose text spans inclusions
// (a namespace, a linkage block, a class, a specialisation) is a foreign row. MF-G2:
// every opening of an owned file not under `--from` is a view. SF-G1: linkage blocks
// inside the root hold members. SF-G2: the extract's per-TU completeness check.

const MINE7: &str = "namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";

/// A foreign construct's root stays whole: refused `include_split` in round 1, every
/// block of `x.h` stays, the main file's own opening moves.
fn foreign_kept_whole(tag: &str, r: &Done) {
    assert!(r.refused(0, "x.h", IS), "{tag}: {}", r.summary());
    assert!(all_stay(r, "x.h") && !r.stays("legacy::Mine"), "{tag}: {}", r.summary());
}

/// WG1: the five linkage forms spanning two headers inside the root (`extern "C++"` and
/// `extern "C"` holding a stayer, holding a nested opening, around the root at file
/// scope), and WG2: an explicit specialisation whose body spans two headers.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_mfg1_wg1_wg2_constructs_across_headers() {
    let lopen_close = |open: &'static str| [("lopen.h", open), ("lclose.h", "}\n")];
    // The re-check's minimal WG1: `stay legacy::Q`, Q and Y in a cross-file `extern "C++"`.
    let x = (
        "x.h",
        "namespace legacy {\n#include \"lopen.h\"\nstruct Y { int v; };\nstruct Q { int v; };\n\
         #include \"lclose.h\"\n}\n",
    );
    let a = (
        "a.cpp",
        "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Q) &q) { return y.v + q.v; }\n\
         namespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n",
    );
    for (lk, open) in [("cxx", "extern \"C++\" {\n"), ("c", "extern \"C\" {\n")] {
        let [o, c] = lopen_close(open);
        for (t, pol) in [("none", ""), ("stay_q", "stay legacy::Q\n")] {
            let tag = format!("mfg1_wg1_{lk}_minimal_{t}");
            let r = run(&tag, &[o, c, x, a], &one("a.cpp"), pol);
            foreign_kept_whole(&tag, &r);
            assert!(r.stays("legacy::Y") && r.stays("legacy::Q"), "{tag}: {}", r.summary());
        }
        // Holding a nested opening.
        // `w` (S2) only in the C++ form: the harness names no entity of C linkage.
        let (w, use_w) =
            if lk == "cxx" { ("int w();\n", " + $(legacy::v2::w)()") } else { ("", "") };
        let x3 = format!(
            "namespace legacy {{\nstruct A {{ int v; }};\n#include \"lopen.h\"\nnamespace v2 {{\n\
             struct Y {{ int v; }};\n{w}}}\n#include \"lclose.h\"\nstruct Z {{ int v; }};\n}}\n"
        );
        let a3 = format!(
            "#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v{use_w}; }}\n\
             int fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE7}"
        );
        for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
            let tag = format!("mfg1_wg1_{lk}_holds_nested_{t}");
            let r = run(&tag, &[o, c, ("x.h", &x3), ("a.cpp", &a3)], &one("a.cpp"), pol);
            foreign_kept_whole(&tag, &r);
        }
    }
    // Around the root at file scope (`extern "C++"`: the C form cannot name its members).
    let x2 = (
        "x.h",
        "#include \"lopen.h\"\nnamespace legacy {\nstruct A { int v; };\nstruct Y { int v; };\nint w();\n}\n\
         #include \"lclose.h\"\n",
    );
    let a2 = format!(
        "#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v + $(legacy::w)(); }}\n\
         int fa($(legacy::A) &a) {{ return a.v; }}\n{MINE7}"
    );
    let [o, c] = lopen_close("extern \"C++\" {\n");
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n")] {
        let tag = format!("mfg1_wg1_cxx_around_root_{t}");
        let r = run(&tag, &[o, c, x2, ("a.cpp", &a2)], &one("a.cpp"), pol);
        assert!(stays_every(&r, "legacy::w"), "{tag}: {}", r.summary());
    }
    // A class body spanning files.
    let x4 = (
        "x.h",
        "namespace legacy {\nstruct A { int v; };\n#include \"sopen.h\"\nint v;\n#include \"sclose.h\"\n\
         int w();\nstruct Z { int v; };\n}\n",
    );
    let a4 = format!(
        "#include \"x.h\"\nint f($(legacy::S) &s) {{ return s.v + $(legacy::w)(); }}\n\
         int fa($(legacy::A) &a) {{ return a.v; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n{MINE7}"
    );
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_s", "stay legacy::S\n")] {
        let tag = format!("mfg1_wg1_class_across_files_{t}");
        let r = run(
            &tag,
            &[("sopen.h", "struct S {\n"), ("sclose.h", "};\n"), x4, ("a.cpp", &a4)],
            &one("a.cpp"),
            pol,
        );
        foreign_kept_whole(&tag, &r);
    }
    // WG2: an explicit specialisation's body across two headers in `y.h`'s root.
    let xs = ("x.h", "namespace legacy {\ntemplate <class T> struct P { T v; };\n}\n");
    let ys = (
        "y.h",
        "#include \"x.h\"\nnamespace legacy {\nint w();\n#include \"sopen.h\"\nint v;\n#include \"sclose.h\"\n}\n",
    );
    let so = ("sopen.h", "template <> struct P<int> {\n");
    let sc = ("sclose.h", "};\n");
    let a =
        ("a.cpp", "#include \"y.h\"\nint u() { return $(legacy::P)<int>{}.v + $(legacy::w)(); }\n");
    let r = run("mfg1_wg2_minimal", &[xs, ys, so, sc, a], &one("a.cpp"), "");
    assert!(all_stay(&r, "y.h") && r.stays("legacy::P"), "{}", r.summary());
    let a = format!(
        "#include \"y.h\"\nint u() {{ return $(legacy::P)<int>{{}}.v + $(legacy::P)<long>{{}}.v + \
         $(legacy::w)(); }}\n{MINE7}"
    );
    let r =
        run("mfg1_wg2_spec_body_across_files", &[xs, ys, so, sc, ("a.cpp", &a)], &one("a.cpp"), "");
    assert!(all_stay(&r, "y.h") && !r.stays("legacy::Mine"), "{}", r.summary());
}

/// MF-G1's variants: six constructs (a namespace, `extern "C"`, `extern "C++"`, a class,
/// an explicit and a partial specialisation) opened and closed by two headers, or opened
/// in `x.h` and closed in a `.inc`, with no policy and a stayer inside, before and after
/// the construct, in one TU and in two. The root stays whole every time.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_mfg1_variants() {
    // (name, prelude, open, content, close, uses, the policy staying a unit inside)
    let constructs: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
        (
            "ns",
            "",
            "namespace v2 {\n",
            "struct In { int v; };\nstruct Q { int v; };\n",
            "}\n",
            "int fi($(legacy::v2::In) &i, $(legacy::v2::Q) &q) { return i.v + q.v; }\n",
            "stay legacy::v2::Q\n",
        ),
        (
            "c",
            "",
            "extern \"C\" {\n",
            "struct In { int v; };\nstruct Q { int v; };\n",
            "}\n",
            "int fi($(legacy::In) &i, $(legacy::Q) &q) { return i.v + q.v; }\n",
            "stay legacy::Q\n",
        ),
        (
            "cxx",
            "",
            "extern \"C++\" {\n",
            "struct In { int v; };\nstruct Q { int v; };\n",
            "}\n",
            "int fi($(legacy::In) &i, $(legacy::Q) &q) { return i.v + q.v; }\n",
            "stay legacy::Q\n",
        ),
        (
            "class",
            "",
            "struct S {\n",
            "int v;\nint get() const { return v; }\n",
            "};\n",
            "int fi($(legacy::S) &s) { return s.get(); }\n",
            "stay legacy::S\n",
        ),
        (
            "spec",
            "template <class T> struct P { T v; };\n",
            "template <> struct P<int> {\n",
            "int v;\nint get() const { return v; }\n",
            "};\n",
            "int fi() { return $(legacy::P)<int>{}.get() + $(legacy::P)<long>{}.v; }\n",
            "stay legacy::P\n",
        ),
        (
            "partial",
            "template <class T> struct P { T v; };\n",
            "template <class T> struct P<T*> {\n",
            "T *p;\nint get() const { return 7; }\n",
            "};\n",
            "int fi() { return $(legacy::P)<int*>{}.get() + $(legacy::P)<long>{}.v; }\n",
            "stay legacy::P\n",
        ),
    ];
    let tail = "int fb($(legacy::B) &b) { return b.v; }\nint fa($(legacy::A) &a) { return a.v; }\n";
    for &(cn, pre, open, content, close, uses, inside) in constructs {
        for form in ["headers", "inc"] {
            let (x, extra): (String, Vec<(&str, String)>) = if form == "headers" {
                (
                    format!(
                        "namespace legacy {{\n{pre}struct B {{ int v; }};\n#include \"open.h\"\n{content}\
                         #include \"close.h\"\nstruct A {{ int v; }};\n}}\n"
                    ),
                    vec![("open.h", open.to_owned()), ("close.h", close.to_owned())],
                )
            } else {
                (
                    format!(
                        "namespace legacy {{\n{pre}struct B {{ int v; }};\n{open}#include \"body.inc\"\n\
                         struct A {{ int v; }};\n}}\n"
                    ),
                    vec![("body.inc", format!("{content}{close}"))],
                )
            };
            let a = format!("#include \"x.h\"\n{uses}{tail}{MINE7}");
            let b = format!("#include \"x.h\"\nnamespace bns {{\n{uses}{tail}}}\n");
            for (pn, pol) in [
                ("none", ""),
                ("inside", inside),
                ("before", "stay legacy::B\n"),
                ("after", "stay legacy::A\n"),
            ] {
                for tus in [1, 2] {
                    let tag = format!("mfg1_{cn}_{form}_{pn}_{tus}tu");
                    let mut files: Vec<(&str, &str)> =
                        extra.iter().map(|(p, s)| (*p, s.as_str())).collect();
                    files.push(("x.h", &x));
                    files.push(("a.cpp", &a));
                    let obs = if tus == 1 {
                        one("a.cpp")
                    } else {
                        files.push(("b.cpp", &b));
                        two_tus(&[], &[])
                    };
                    let r = run(&tag, &files, &obs, pol);
                    foreign_kept_whole(&tag, &r);
                    assert!(r.stays("legacy::A") && r.stays("legacy::B"), "{tag}: {}", r.summary());
                }
            }
        }
    }
}

/// WG3: `namespace legacy` enclosed by `namespace other` in one reading only (`#ifdef O`
/// in the same file; the macro form; one TU including `x.h` twice). Each opening of an
/// owned file not under `--from` is a view, so the readings disagree and the block stays.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_mfg2_wg3_open_point() {
    let x = (
        "x.h",
        "#ifdef O\nnamespace other {\n#endif\nnamespace legacy {\nstruct Y { int v; };\n}\n#ifdef O\n}\n#endif\n",
    );
    let a = format!("#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v; }}\n{MINE7}");
    let b = ("b.cpp", "#include \"x.h\"\nint g(other::legacy::Y &y) { return y.v; }\n");
    let r = run("mfg2_wg3_minimal", &[x, ("a.cpp", &a), b], &two_tus(&[], &["-DO"]), "");
    assert!(
        r.stays("legacy::Y") && all_stay(&r, "x.h") && !r.stays("legacy::Mine"),
        "{}",
        r.summary()
    );
    let xm = (
        "x.h",
        "#ifdef O\n#define OTHER_BEGIN namespace other {\n#define OTHER_END }\n#else\n#define OTHER_BEGIN\n\
         #define OTHER_END\n#endif\nOTHER_BEGIN\nnamespace legacy {\nstruct Y { int v; };\n}\nOTHER_END\n",
    );
    let r = run("mfg2_wg3_macro", &[xm, ("a.cpp", &a), b], &two_tus(&[], &["-DO"]), "");
    assert!(r.stays("legacy::Y") && all_stay(&r, "x.h"), "{}", r.summary());
    let m = format!(
        "#include \"x.h\"\n#define O\n#include \"x.h\"\nint f($(legacy::Y) &y, other::legacy::Y &oy) \
         {{ return y.v + oy.v; }}\n{MINE7}"
    );
    let r = run("mfg2_wg3_one_tu_twice", &[x, ("a.cpp", &m)], &one("a.cpp"), "");
    assert!(r.stays("legacy::Y") && all_stay(&r, "x.h"), "{}", r.summary());
}

/// MF-G2's variants: the encloser written by `#ifdef`, `#if`, a function-like and an
/// object-like macro, each with no policy, an S1 and an S2 stayer and a policy stayer,
/// in two TUs and (but `#if`) in one TU including `x.h` in both readings; and beyond the
/// ruling, the root itself present in one reading only (`namespace detail` alone in the
/// other: its path holds no `legacy`).
#[test]
#[allow(
    clippy::many_single_char_names,
    clippy::type_complexity,
    reason = "the files are named x, a, b; one row per form"
)]
fn render_mfg2_variants() {
    let forms: &[(&str, &str, &str, &[&str], &[&str])] = &[
        ("ifdef", "#ifdef O\nnamespace other {\n#endif\n", "#ifdef O\n}\n#endif\n", &[], &["-DO"]),
        (
            "if",
            "#if USE_O\nnamespace other {\n#endif\n",
            "#if USE_O\n}\n#endif\n",
            &["-DUSE_O=0"],
            &["-DUSE_O=1"],
        ),
        (
            "fnmacro",
            "#ifdef O\n#define BEGIN_NS(n) namespace n {\n#define END_NS(n) }\n#else\n#define BEGIN_NS(n)\n\
             #define END_NS(n)\n#endif\nBEGIN_NS(other)\n",
            "END_NS(other)\n",
            &[],
            &["-DO"],
        ),
        (
            "objmacro",
            "#ifdef O\n#define OTHER_BEGIN namespace other {\n#define OTHER_END }\n#else\n#define OTHER_BEGIN\n\
             #define OTHER_END\n#endif\nOTHER_BEGIN\n",
            "OTHER_END\n",
            &[],
            &["-DO"],
        ),
    ];
    let dep = ("dep/d.h", "namespace legacy {\nstruct D;\n}\n");
    for &(fname, before, after, aa, ba) in forms {
        for pn in ["none", "s1", "s2", "policy"] {
            let s1 = if pn == "s1" { "struct D { int v; };\n" } else { "" };
            let s2 = if pn == "s2" { "int w();\n" } else { "" };
            let pol = if pn == "policy" { "stay legacy::Z\n" } else { "" };
            let x = format!(
                "{before}namespace legacy {{\nstruct Y {{ int v; }};\n{s1}{s2}struct Z {{ int v; }};\n}}\n{after}"
            );
            let inc_dep = if pn == "s1" { "#include \"d.h\"\n" } else { "" };
            let use_w_a = if pn == "s2" { " + $(legacy::w)()" } else { "" };
            let use_w_b = if pn == "s2" { " + other::legacy::w()" } else { "" };
            let use_d = if pn == "s1" { "int fd($(legacy::D) &d) { return d.v; }\n" } else { "" };
            let a = format!(
                "{inc_dep}#include \"x.h\"\nint f($(legacy::Y) &y) {{ return y.v{use_w_a}; }}\n\
                 int fz($(legacy::Z) &z) {{ return z.v; }}\n{use_d}{MINE7}"
            );
            let b = format!(
                "{inc_dep}#include \"x.h\"\nint g(other::legacy::Y &y) {{ return y.v{use_w_b}; }}\n\
                 int gz(other::legacy::Z &z) {{ return z.v; }}\n"
            );
            let tag = format!("mfg2_{fname}_{pn}_2tu");
            let mut files: Vec<(&str, &str)> = vec![("x.h", &x), ("a.cpp", &a), ("b.cpp", &b)];
            if pn == "s1" {
                files.push(dep);
            }
            let r = run(&tag, &files, &[("a.cpp", aa), ("b.cpp", ba)], pol);
            assert!(r.stays("legacy::Y") && all_stay(&r, "x.h"), "{tag}: {}", r.summary());
            assert!(!r.stays("legacy::Mine"), "{tag}: {}", r.summary());
            if fname == "if" {
                continue;
            }
            let def = if fname == "ifdef" {
                "#define O\n"
            } else {
                "#undef BEGIN_NS\n#undef END_NS\n#undef OTHER_BEGIN\n#undef OTHER_END\n#define O\n"
            };
            let m = format!(
                "{inc_dep}#include \"x.h\"\n{def}#include \"x.h\"\nint f($(legacy::Y) &y, other::legacy::Y &oy) \
                 {{ return y.v + oy.v{use_w_a}{use_w_b}; }}\nint fz($(legacy::Z) &z) {{ return z.v; }}\n\
                 {use_d}{MINE7}"
            );
            let tag = format!("mfg2_{fname}_{pn}_twice");
            let mut files: Vec<(&str, &str)> = vec![("x.h", &x), ("a.cpp", &m)];
            if pn == "s1" {
                files.push(dep);
            }
            let r = run(&tag, &files, &one("a.cpp"), pol);
            assert!(r.stays("legacy::Y") && all_stay(&r, "x.h"), "{tag}: {}", r.summary());
        }
    }
    for pn in ["none", "s2", "policy"] {
        let s2 = if pn == "s2" { "int w();\n" } else { "" };
        let pol = if pn == "policy" { "stay legacy::detail::Z\n" } else { "" };
        let x = format!(
            "#ifdef O\nnamespace legacy {{\n#endif\nnamespace detail {{\nstruct Y {{ int v; }};\n{s2}\
             struct Z {{ int v; }};\n}}\n#ifdef O\n}}\n#endif\n"
        );
        let use_w_a = if pn == "s2" { " + detail::w()" } else { "" };
        let use_w_b = if pn == "s2" { " + $(legacy::detail::w)()" } else { "" };
        let a = format!(
            "#include \"x.h\"\nint f(detail::Y &y) {{ return y.v{use_w_a}; }}\nint fz(detail::Z &z) \
             {{ return z.v; }}\n{MINE7}"
        );
        let b = format!(
            "#include \"x.h\"\nint g($(legacy::detail::Y) &y) {{ return y.v{use_w_b}; }}\n\
             int gz($(legacy::detail::Z) &z) {{ return z.v; }}\n"
        );
        let tag = format!("mfg2_conditional_root_{pn}_2tu");
        let r =
            run(&tag, &[("x.h", &x), ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&[], &["-DO"]), pol);
        assert!(r.stays("legacy::detail::Y") && all_stay(&r, "x.h"), "{tag}: {}", r.summary());
    }
}

/// SF-G1 (WG4): linkage specifications inside the root are members of its opening,
/// recorded at the block's span (one text: a stayer inside pins the block's other
/// units). Braced `extern "C"` / `extern "C++"` with movers only, a stayer inside, before
/// and outside, an S2 stayer inside, holding a nested opening, written in an included
/// header; unbraced on a function and a variable; the libc++abi `cxa_guard.cpp` shape.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_sfg1_linkage_blocks_in_the_root() {
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n");
    for (lk, open) in [("cxx", "extern \"C++\" {\n"), ("c", "extern \"C\" {\n")] {
        // The re-check's WG4 forms.
        let x = format!(
            "namespace legacy {{\n{open}struct Y {{ int v; }};\n}}\nstruct Z {{ int v; }};\n}}\n"
        );
        let r = run(&format!("sfg1_wg4_braced_{lk}_movers"), &[("x.h", &x), a], &one("a.cpp"), "");
        assert!(!r.stays("legacy::Y") && !r.stays("legacy::Z"), "{lk}: {}", r.summary());
        let az = (
            "a.cpp",
            "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Z) &z) { return y.v + z.v; }\n",
        );
        let r = run(
            &format!("sfg1_wg4_braced_{lk}_stay_z"),
            &[("x.h", &x), az],
            &one("a.cpp"),
            "stay legacy::Z\n",
        );
        assert!(!r.stays("legacy::Y") && r.stays("legacy::Z"), "{lk}: {}", r.summary());

        let x = format!(
            "namespace legacy {{\nstruct B {{ int v; }};\n{open}struct Y {{ int v; }};\nstruct Q {{ int v; }};\n}}\n\
             struct Z {{ int v; }};\n}}\n"
        );
        let a = format!(
            "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Q) &q) {{ return y.v + q.v; }}\n\
             int fb($(legacy::B) &b, $(legacy::Z) &z) {{ return b.v + z.v; }}\n{MINE7}"
        );
        // (policy, Y and Q stay, B stays, Z stays)
        for (pn, pol, yq, b, z) in [
            ("movers", "", false, false, false),
            ("stay_inside", "stay legacy::Q\n", true, false, false),
            ("stay_outside", "stay legacy::Z\n", false, false, true),
            ("stay_before", "stay legacy::B\n", false, true, false),
        ] {
            let tag = format!("sfg1_braced_{lk}_{pn}");
            let r = run(&tag, &[("x.h", &x), ("a.cpp", &a)], &one("a.cpp"), pol);
            assert_eq!(r.stays("legacy::Y"), yq, "{tag}: {}", r.summary());
            assert_eq!(r.stays("legacy::Q"), yq, "{tag}: {}", r.summary());
            assert_eq!(r.stays("legacy::B"), b, "{tag}: {}", r.summary());
            assert_eq!(r.stays("legacy::Z"), z, "{tag}: {}", r.summary());
            assert!(!r.stays("legacy::Mine"), "{tag}: {}", r.summary());
        }
        let x = format!(
            "namespace legacy {{\n{open}struct Y {{ int v; }};\nint w();\n}}\nstruct Z {{ int v; }};\n}}\n"
        );
        let a = format!(
            "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Z) &z) {{ return y.v + z.v; }}\n{MINE7}"
        );
        let tag = format!("sfg1_braced_{lk}_s2_inside");
        let r = run(&tag, &[("x.h", &x), ("a.cpp", &a)], &one("a.cpp"), "");
        assert!(r.stays("legacy::Y") && !r.stays("legacy::Z"), "{tag}: {}", r.summary());

        let x = format!(
            "namespace legacy {{\nstruct B {{ int v; }};\n{open}namespace v2 {{\nstruct Y {{ int v; }};\n}}\n}}\n\
             struct Z {{ int v; }};\n}}\n"
        );
        let a = format!(
            "#include \"x.h\"\nint f($(legacy::v2::Y) &y, $(legacy::Z) &z) {{ return y.v + z.v; }}\n\
             int fb($(legacy::B) &b) {{ return b.v; }}\n{MINE7}"
        );
        for (pn, pol) in [
            ("movers", ""),
            ("stay_inside", "stay legacy::v2::Y\n"),
            ("stay_outside", "stay legacy::Z\n"),
        ] {
            let tag = format!("sfg1_nested_{lk}_{pn}");
            let r = run(&tag, &[("x.h", &x), ("a.cpp", &a)], &one("a.cpp"), pol);
            assert!(!r.stays("legacy::B"), "{tag}: {}", r.summary());
        }

        let x = "namespace legacy {\nstruct B { int v; };\n#include \"blk.h\"\nstruct Z { int v; };\n}\n";
        let blk = format!("{open}struct Y {{ int v; }};\n}}\n");
        let a = format!(
            "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Z) &z) {{ return y.v + z.v; }}\n\
             int fb($(legacy::B) &b) {{ return b.v; }}\n{MINE7}"
        );
        for (pn, pol) in [
            ("movers", ""),
            ("stay_inside", "stay legacy::Y\n"),
            ("stay_outside", "stay legacy::Z\n"),
        ] {
            let tag = format!("sfg1_included_{lk}_{pn}");
            let r = run(&tag, &[("blk.h", &blk), ("x.h", x), ("a.cpp", &a)], &one("a.cpp"), pol);
            assert!(!r.stays("legacy::B"), "{tag}: {}", r.summary());
        }
    }
    // Unbraced, on a function (the re-check's `extern "C++" inline int cf()`) and a variable.
    let r = run(
        "sfg1_wg4_unbraced_cxx_fn_def",
        &[
            (
                "x.h",
                "namespace legacy {\nextern \"C++\" inline int cf() { return 1; }\nstruct Y { int v; };\n}\n",
            ),
            (
                "a.cpp",
                "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v + $(legacy::cf)(); }\n",
            ),
        ],
        &one("a.cpp"),
        "",
    );
    assert!(!r.stays("legacy::Y") && !r.stays("legacy::cf"), "{}", r.summary());
    let a = "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v + $(legacy::user)(); }\n";
    for (lk, l) in [("c", "\"C\""), ("cxx", "\"C++\"")] {
        let x = format!(
            "namespace legacy {{\nextern {l} inline int cf() {{ return 1; }}\nextern {l} int cv;\nint cv = 2;\n\
             int user() {{ return cf() + cv; }}\nstruct Y {{ int v; }};\n}}\n"
        );
        for (pn, pol) in [("movers", ""), ("stay_y", "stay legacy::Y\n")] {
            let tag = format!("sfg1_unbraced_{lk}_{pn}");
            let r = run(&tag, &[("x.h", &x), ("a.cpp", a)], &one("a.cpp"), pol);
            assert_eq!(r.stays("legacy::Y"), pn == "stay_y", "{tag}: {}", r.summary());
            assert!(!r.stays("legacy::user"), "{tag}: {}", r.summary());
        }
    }
    let g = (
        "guard.h",
        "#define FUNC_VIS __attribute__((visibility(\"default\")))\nnamespace legacy {\nnamespace {\n\
         struct GuardObject { int *g; int acquire() { return *g == 0; } };\n}\nstruct Keep { int v; };\n\
         extern \"C\" {\nFUNC_VIS int lg_guard_acquire(int *raw) { return GuardObject{raw}.acquire(); }\n\
         FUNC_VIS void lg_guard_release(int *raw) { *raw = 1; }\n} // extern \"C\"\n} // namespace legacy\n",
    );
    let a = (
        "a.cpp",
        "extern \"C\" int lg_guard_acquire(int *);\nextern \"C\" void lg_guard_release(int *);\n\
         #include \"guard.h\"\nint u($(legacy::Keep) &k) { int g = 0; if (lg_guard_acquire(&g)) \
         lg_guard_release(&g); return k.v + g; }\n",
    );
    for (pn, pol) in [("none", ""), ("stay_keep", "stay legacy::Keep\n")] {
        let tag = format!("sfg1_cxa_guard_{pn}");
        let r = run(&tag, &[g, a], &one("a.cpp"), pol);
        assert_eq!(r.stays("legacy::Keep"), pn == "stay_keep", "{tag}: {}", r.summary());
    }
}

/// SF-G2: an owned header included inside a read-only file's `namespace legacy` writes
/// `legacy::Y` in an owned file, inside no opening of an owned file: the extract's
/// completeness check fails closed (`unit_unknown`). A block-scope `extern` declaration's
/// entity is its own unit, tied to its function (FR8, MF-H1): `legacy::x`, declared only
/// (S2), keeps `g` (S7) with it.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_sfg2_completeness_fails_closed() {
    let e = fold_error(
        "sfg2_owned_in_read_only_opening",
        &[
            ("dep/w.h", "namespace legacy {\n#include \"y.h\"\n}\n"),
            ("y.h", "struct Y { int v; };\n"),
            ("a.cpp", "#include \"dep/w.h\"\nint f(legacy::Y &y) { return y.v; }\n"),
        ],
        &one("a.cpp"),
        "",
    );
    assert!(e.starts_with("extract: ") && e.contains("unit_unknown: unit legacy::Y"), "{e}");
    assert!(e.contains("recorded as no member of any opening"), "{e}");
    // N-H4 (FR8): a function and a variable in the same place fail in the extract, by its
    // own message (the fold's mover check is only the second line).
    for (n, y, name, uses) in [
        ("function", "inline int yf() { return 1; }\n", "legacy::yf()", "legacy::yf()"),
        ("variable", "inline int yv = 1;\n", "legacy::yv", "legacy::yv"),
    ] {
        let a = format!("#include \"dep/w.h\"\nint f() {{ return {uses}; }}\n");
        let e = fold_error(
            &format!("sfg2_owned_{n}_in_read_only_opening"),
            &[("dep/w.h", "namespace legacy {\n#include \"y.h\"\n}\n"), ("y.h", y), ("a.cpp", &a)],
            &one("a.cpp"),
            "",
        );
        assert!(
            e.starts_with(&format!("extract: unit_unknown: unit {name} under --from")),
            "{n}: {e}"
        );
        assert!(e.contains("recorded as no member of any opening"), "{n}: {e}");
    }
    let r = run(
        "sfg2_block_extern",
        &[
            (
                "x.h",
                "namespace legacy {\nint g() { extern int x; return x; }\nstruct Y { int v; };\n}\n",
            ),
            (
                "a.cpp",
                "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v + $(legacy::g)(); }\n",
            ),
        ],
        &one("a.cpp"),
        "",
    );
    // FR8 (MF-H1): `x` is its own unit, declared only (S2), and tied to `g` (S7).
    assert_eq!(
        r.out.stay_set.get(&key_either(&r, "legacy::x")),
        Some(&[StayReason::S2DeclaredOnly][..]),
        "{}",
        r.summary()
    );
    assert_eq!(r.reasons("legacy::g"), [StayReason::S7Primary], "{}", r.summary());
    assert!(!r.stays("legacy::Y"), "{}", r.summary());
}

/// SF-G3 (R1): the `namespace NAME` keyword alone in a header (`kw.h` = `namespace
/// detail`), its braces in the includer: with `stay legacy::detail::Q` the opening's
/// units are recorded at a home span behind a barrier and the root stays whole. N-G1:
/// the root's own keyword alone in a header fails the extract closed, named so.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_sfg3_keyword_in_header() {
    let a = (
        "a.cpp",
        "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::detail::Q) &q) { return y.v + q.v; }\n",
    );
    let x = (
        "x.h",
        "namespace legacy {\n#include \"kw.h\"\n{\nstruct Q { int v; };\n}\nstruct Y { int v; };\n}\n",
    );
    for (t, pol) in
        [("none", ""), ("stay_q", "stay legacy::detail::Q\n"), ("stay_y", "stay legacy::Y\n")]
    {
        let tag = format!("sfg3_kw_nested_{t}");
        let r = run(&tag, &[("kw.h", "namespace detail\n"), x, a], &one("a.cpp"), pol);
        assert!(all_stay(&r, "x.h") && r.stays("legacy::Y"), "{tag}: {}", r.summary());
    }
    // N-G1: the root's keyword alone in a header (`kw.h` = `namespace legacy`): no opening
    // of any file holds `Y`; the extract fails closed and its message says so.
    let e = fold_error(
        "sfg3_kw_root",
        &[
            ("kw.h", "namespace legacy\n"),
            ("x.h", "#include \"kw.h\"\n{\nstruct Y { int v; };\n}\n"),
            ("a.cpp", "#include \"x.h\"\nint f(legacy::Y &y) { return y.v; }\n"),
        ],
        &one("a.cpp"),
        "",
    );
    assert!(
        e.starts_with("extract: unit_unknown: owned unit legacy::Y is written in a namespace"),
        "{e}"
    );
    assert!(e.contains("its name and its braces, are in different files"), "{e}");
    assert!(e.contains("spec/migrate.md §2.2, kind 3"), "{e}");
}

// ===================================================================================
// FR8 MF-H1 (WH1): a block-scope `extern` variable or block-scope function declaration
// names a member of the innermost enclosing namespace and cannot be requalified, so its
// entity and the unit of the function it is written in have one disposition in every
// observer, whatever the declaration order. The images are also linked: the wrong
// answer this class gives shows up at link time only.

/// Links the pre and the post image of the observers `mains` (no arguments) into one
/// program with clang, when one is on `PATH`: the pre image must link, and so must the
/// post image.
fn link(tag: &str, done: &Done, mains: &[&str]) {
    let Some(cc) = compiler() else {
        assert!(std::env::var_os("SLIP_REQUIRE_ALL").is_none_or(|v| v != "1"), "no clang++");
        return;
    };
    let root = done.fx.tree.root();
    for img in ["zz_pre", "zz_post"] {
        let dir = root.join(img);
        let o = std::process::Command::new(&cc)
            .args(["-std=c++20", "-Wno-everything"])
            .arg(format!("-I{}", dir.display()))
            .arg(format!("-I{}/dep", dir.display()))
            .args(mains.iter().map(|m| dir.join(m)))
            .arg("-o")
            .arg(dir.join("a.out"))
            .output()
            .expect("run clang++");
        assert!(
            o.status.success(),
            "{tag}: the {img} image does not link:\n{}\n{}",
            String::from_utf8_lossy(&o.stderr),
            done.summary()
        );
    }
}

/// The key of the entity displayed as `legacy::name` or `name` (a block-first entity's
/// display name is unqualified, as clang's), with or without a parameter list.
fn key_either(r: &Done, name: &str) -> Digest {
    let names = r.fx.names();
    let bare = name.strip_prefix("legacy::").unwrap_or(name);
    let mut hits: BTreeSet<Digest> = BTreeSet::new();
    for (n, k) in &names {
        let stem = n.split('(').next().unwrap_or(n);
        if stem == name || stem == bare {
            hits.insert(*k);
        }
    }
    assert_eq!(hits.len(), 1, "no single entity named `{name}`: {:?}", names.keys());
    hits.into_iter().next().unwrap()
}

fn stays_either(r: &Done, name: &str) -> bool {
    r.out.stay_set.contains(&key_either(r, name))
}

/// The re-check's three-observer tree: `g` and `h2` (in `g.cpp`) declare `x` and `h` at
/// block scope, defined in `d.cpp`; `m.cpp` calls `g` and `h2`. `nsfirst` writes
/// `extern int x;` at namespace scope in `g.cpp` before the block declaration.
fn a4_files(nsfirst: bool) -> Vec<(&'static str, &'static str)> {
    let g = if nsfirst {
        "#include \"x.h\"\nnamespace legacy {\nextern int x;\nint g() { extern int x; return x; }\n\
         int h2() { return 0; }\n}\n"
    } else {
        "#include \"x.h\"\nnamespace legacy {\nint g() { extern int x; return x; }\n\
         int h2() { int h(); return h(); }\n}\n"
    };
    vec![
        ("x.h", "namespace legacy {\nint g();\nint h2();\nstruct K { int v; };\n}\n"),
        ("g.cpp", g),
        ("d.cpp", "#include \"x.h\"\nnamespace legacy {\nint x = 1;\nint h() { return 2; }\n}\n"),
        (
            "m.cpp",
            "#include \"x.h\"\nint main() { return $(legacy::g)() + $(legacy::h2)() + $(legacy::K){}.v; }\n",
        ),
    ]
}

const A4_OBS: [(&str, &[&str]); 3] = [("g.cpp", &[]), ("d.cpp", &[]), ("m.cpp", &[])];
const A4_MAINS: [&str; 3] = ["g.cpp", "d.cpp", "m.cpp"];

/// WH1: the re-check's five probes (`zzh_a4_stay_g`, `zzh_r2_a4_stay_x`,
/// `zzh_a4_nsfirst_stay_g`, `zzh_a4_nsfirst_stay_x`, `zzh_r2_blockfn_stay_g2`) and their
/// controls (no policy, `stay legacy::K`): each pair has one disposition and every image
/// links.
#[test]
fn render_mfh1_wh1_block_scope_ties() {
    // (tag, nsfirst, policy, g and x stay, h2 and h stay, K stays)
    for (tag, nsfirst, pol, gx, hh, k) in [
        ("mfh1_a4_none", false, "", false, false, false),
        ("mfh1_a4_stay_k", false, "stay legacy::K\n", false, false, true),
        ("mfh1_a4_stay_g", false, "stay legacy::g\nstay legacy::h2\n", true, true, false),
        ("mfh1_a4_stay_x", false, "stay legacy::x\n", true, false, false),
        ("mfh1_a4_nsfirst_none", true, "", false, false, false),
        ("mfh1_a4_nsfirst_stay_g", true, "stay legacy::g\n", true, false, false),
        ("mfh1_a4_nsfirst_stay_x", true, "stay legacy::x\n", true, false, false),
    ] {
        let r = run(tag, &a4_files(nsfirst), &A4_OBS, pol);
        let s = r.summary();
        assert_eq!(r.stays("legacy::g"), gx, "{tag}: {s}");
        assert_eq!(stays_either(&r, "legacy::x"), gx, "{tag}: {s}");
        assert_eq!(r.stays("legacy::h2"), hh, "{tag}: {s}");
        if !nsfirst {
            assert_eq!(stays_either(&r, "legacy::h"), hh, "{tag}: {s}");
        }
        assert_eq!(r.stays("legacy::K"), k, "{tag}: {s}");
        link(tag, &r, &A4_MAINS);
    }
    // A bare `stay x` still names nothing (the policy names entities by qualified name).
    let e = fold_error("mfh1_a4_stay_x_bare", &a4_files(false), &A4_OBS, "stay x\n");
    assert_eq!(e, "policy: stay x names no entity", "{e}");

    // The same-TU block function declaration: `hh` is declared in `g2` and defined after it.
    let files = [
        (
            "x.h",
            "namespace legacy {\nstruct Y { int v; };\nint g2() { int hh(); return hh(); }\n\
             int hh() { return 3; }\nstruct Z { int v; };\n}\n",
        ),
        (
            "a.cpp",
            "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Z) &z) { return y.v + z.v + \
             $(legacy::g2)(); }\nint main() { return 0; }\nnamespace legacy {\nstruct Mine {};\n}\n\
             $(legacy::Mine) gm;\n",
        ),
    ];
    for (tag, pol, gh) in
        [("mfh1_blockfn_none", "", false), ("mfh1_blockfn_stay_g2", "stay legacy::g2\n", true)]
    {
        let r = run(tag, &files, &one("a.cpp"), pol);
        let s = r.summary();
        assert_eq!(r.stays("legacy::g2"), gh, "{tag}: {s}");
        assert_eq!(stays_either(&r, "legacy::hh"), gh, "{tag}: {s}");
        assert!(!r.stays("legacy::Mine"), "{tag}: {s}");
        link(tag, &r, &["a.cpp"]);
    }
}

/// SF-H3 (FR8): a block-first entity displays unqualified (`x`, `h()`, `hh()`, as clang's
/// qualified name), and the policy names it by its enclosing-namespace-qualified name:
/// `stay legacy::h`, `stay legacy::hh` and `stay legacy::x` resolve, observed with and
/// without a namespace-scope declaration elsewhere; each keeps its tied function with it.
#[test]
fn render_sfh3_block_first_names() {
    for (tag, pol, gx, hh) in [
        ("sfh3_a4_stay_h", "stay legacy::h\n", false, true),
        ("sfh3_a4_stay_x_h", "stay legacy::x\nstay legacy::h\n", true, true),
    ] {
        let r = run(tag, &a4_files(false), &A4_OBS, pol);
        let s = r.summary();
        assert_eq!(r.stays("legacy::g"), gx, "{tag}: {s}");
        assert_eq!(stays_either(&r, "legacy::x"), gx, "{tag}: {s}");
        assert_eq!(r.stays("legacy::h2"), hh, "{tag}: {s}");
        assert_eq!(stays_either(&r, "legacy::h"), hh, "{tag}: {s}");
        link(tag, &r, &A4_MAINS);
    }
    // Only `g.cpp` and `m.cpp` observed: `x` and `h` are seen at block scope only, so no
    // observed name of theirs is qualified. Declared only, both pairs stay (S2, and S7 on
    // the functions); the policy names the entity itself (S3).
    let obs: [(&str, &[&str]); 2] = [("g.cpp", &[]), ("m.cpp", &[])];
    for (tag, pol, name) in [
        ("sfh3_a4_g_only_stay_x", "stay legacy::x\n", "legacy::x"),
        ("sfh3_a4_g_only_stay_h", "stay legacy::h()\n", "legacy::h"),
    ] {
        let r = run(tag, &a4_files(false), &obs, pol);
        let s = r.summary();
        let reasons = r.out.stay_set.get(&key_either(&r, name)).map(<[StayReason]>::to_vec);
        assert!(reasons.is_some_and(|v| v.contains(&StayReason::S3Policy)), "{tag}: {s}");
        assert!(r.stays("legacy::g") && r.stays("legacy::h2"), "{tag}: {s}");
    }
    let files = [
        (
            "x.h",
            "namespace legacy {\nstruct Y { int v; };\nint g2() { int hh(); return hh(); }\n\
             int hh() { return 3; }\nstruct Z { int v; };\n}\n",
        ),
        (
            "a.cpp",
            "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Z) &z) { return y.v + z.v + \
             $(legacy::g2)(); }\nint main() { return 0; }\n",
        ),
    ];
    let r = run("sfh3_blockfn_stay_hh", &files, &one("a.cpp"), "stay legacy::hh\n");
    assert!(r.stays("legacy::g2") && stays_either(&r, "legacy::hh"), "{}", r.summary());
    assert!(!r.stays("legacy::Y") && !r.stays("legacy::Z"), "{}", r.summary());
    link("sfh3_blockfn_stay_hh", &r, &["a.cpp"]);
}

/// MF-H1 variants: a block `extern` variable and a block function declaration `aa`
/// (whose block-first name `aa` sorts before `legacy::aa`) written in `legacy::u`:
/// {block first, namespace-scope first, only in a header's inline function, in a lambda
/// body, in a function template, through a macro} × {stay the user, stay the target, no
/// policy} × {target defined in another TU, in the same TU}. The pair has one disposition
/// and the pre and the post image link.
#[test]
fn render_mfh1_variants() {
    for (kn, decl, use_, def) in [
        ("var", "extern int aa;", "aa", "int aa = 1;"),
        ("fn", "int aa();", "aa()", "int aa() { return 2; }"),
    ] {
        for pos in ["block", "nsfirst", "header", "lambda", "template", "macro"] {
            for (tn, other_tu) in [("other", true), ("same", false)] {
                for (pn, pol) in [
                    ("none", ""),
                    ("stay_user", "stay legacy::u\n"),
                    ("stay_aa", "stay legacy::aa\n"),
                ] {
                    mfh1_variant(
                        &format!("mfh1_{kn}_{pos}_{tn}_{pn}"),
                        decl,
                        use_,
                        def,
                        pos,
                        other_tu,
                        pn,
                        pol,
                    );
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments, reason = "one variant of the matrix")]
#[allow(clippy::many_single_char_names, reason = "the files are named x, u, m and d")]
fn mfh1_variant(
    tag: &str,
    decl: &str,
    reference: &str,
    def: &str,
    pos: &str,
    other_tu: bool,
    pn: &str,
    pol: &str,
) {
    let call = if pos == "template" { "$(legacy::u)<int>()" } else { "$(legacy::u)()" };
    let body = match pos {
        "lambda" => format!("{{ return [] {{ {decl} return {reference}; }}(); }}"),
        "macro" => format!("{{ DECL_AA return {reference}; }}"),
        _ => format!("{{ {decl} return {reference}; }}"),
    };
    let in_header = matches!(pos, "header" | "template");
    let writer = match pos {
        "header" => format!("inline int u() {body}\n"),
        "template" => format!("template <class T> int u() {body}\n"),
        "nsfirst" => format!("{decl}\nint u() {body}\n"),
        _ => format!("int u() {body}\n"),
    };
    let x = if in_header {
        format!("namespace legacy {{\n{writer}struct K {{ int v; }};\n}}\n")
    } else {
        "namespace legacy {\nint u();\nstruct K { int v; };\n}\n".to_owned()
    };
    let mac = if pos == "macro" { format!("#define DECL_AA {decl}\n") } else { String::new() };
    let mut u = format!("#include \"x.h\"\n{mac}");
    if in_header {
        let _ = writeln!(u, "int uu() {{ return {call}; }}");
    } else {
        let _ = writeln!(u, "namespace legacy {{\n{writer}}}");
    }
    if !other_tu {
        let _ = writeln!(u, "namespace legacy {{\n{def}\n}}");
    }
    let m = format!("#include \"x.h\"\nint main() {{ return {call} + $(legacy::K){{}}.v; }}\n");
    let d = format!("#include \"x.h\"\nnamespace legacy {{\n{def}\n}}\n");
    let mut files: Vec<(&str, &str)> = vec![("x.h", &x), ("u.cpp", &u), ("m.cpp", &m)];
    let mut obs: Vec<(&str, &[&str])> = vec![("u.cpp", &[]), ("m.cpp", &[])];
    let mut mains = vec!["u.cpp", "m.cpp"];
    if other_tu {
        files.push(("d.cpp", &d));
        obs.push(("d.cpp", &[]));
        mains.push("d.cpp");
    }
    let r = run(tag, &files, &obs, pol);
    let s = r.summary();
    let (su, sa) = (r.stays("legacy::u"), stays_either(&r, "legacy::aa"));
    assert_eq!(su, sa, "{tag}: the pair split: {s}");
    if pn != "none" {
        assert!(su, "{tag}: {s}");
    }
    assert!(!r.stays("legacy::K"), "{tag}: {s}");
    link(tag, &r, &mains);
    eprintln!("variant {tag}: u and aa {}, linked", if su { "stay" } else { "move" });
}

/// SF-H1 (FR8): a namespace-scope anonymous union's members (`IndirectField`s) are units
/// of the union, never their own, so the union moves or stays whole with them: static,
/// in the header and in the main file, with a stayer before and after, used and unused,
/// nested, and the GNU anonymous struct (in an anonymous union: at namespace scope it is
/// ill-formed, "anonymous structs and classes must be class members", in Kiln as in
/// clang), with a class's anonymous struct member. Once a hard error of the whole fold
/// (`unit_unknown: owned moving unit legacy::au`).
#[test]
fn render_sfh1_anonymous_union_members() {
    let pre = "int gint = 0;\nnamespace other { int oo = 1; }\n";
    for (n, decl, member, uses) in [
        ("union", "static union { int au; };\n", "legacy::au", ""),
        (
            "union_use",
            "static union { int au; };\ninline int ua() { return au; }\n",
            "legacy::au",
            " + $(legacy::ua)() + $(legacy::au)",
        ),
        (
            "nested",
            "static union { union { int na; }; int nb; };\ninline int ua() { return na + nb; }\n",
            "legacy::na",
            " + $(legacy::ua)() + $(legacy::na) + $(legacy::nb)",
        ),
        (
            "class_member",
            "struct W { struct { int as; }; union { int bs; }; };\ninline int ua() { return W{}.as + W{}.bs; }\n",
            "legacy::W",
            " + $(legacy::ua)()",
        ),
        (
            "gnu_struct",
            "static union { struct { int as; int bs; }; int cs; };\ninline int ua() { return as + bs + cs; }\n",
            "legacy::as",
            " + $(legacy::ua)() + $(legacy::as)",
        ),
    ] {
        for (wn, in_header) in [("header", true), ("main", false)] {
            let body = format!("struct Y {{ int v; }};\n{decl}struct Z {{ int v; }};\n");
            let x = if in_header {
                format!("{pre}namespace legacy {{\n{body}}}\n")
            } else {
                format!("{pre}namespace legacy {{\nstruct Y;\n}}\n")
            };
            let own =
                if in_header { String::new() } else { format!("namespace legacy {{\n{body}}}\n") };
            let a = format!(
                "#include \"x.h\"\n{own}int f($(legacy::Y) &y, $(legacy::Z) &z) {{ return y.v + z.v{uses}; }}\n\
                 int main() {{ return 0; }}\n{MINE7}"
            );
            for (pn, pol, y, z) in [
                ("none", "", false, false),
                ("stay_y", "stay legacy::Y\n", true, false),
                ("stay_z", "stay legacy::Z\n", false, true),
            ] {
                let tag = format!("sfh1_{n}_{wn}_{pn}");
                let r = run(&tag, &[("x.h", &x), ("a.cpp", &a)], &one("a.cpp"), pol);
                let s = r.summary();
                assert_eq!(r.stays("legacy::Y"), y, "{tag}: {s}");
                assert_eq!(r.stays("legacy::Z"), z, "{tag}: {s}");
                // The members are no units of their own: no stay entry, and the rewriter's
                // marks follow the union's block (the post image compiles).
                assert!(!r.stays(member), "{tag}: {s}");
                assert!(!r.stays("legacy::Mine"), "{tag}: {s}");
                link(&tag, &r, &["a.cpp"]);
            }
        }
    }
}

/// SF-H2 (FR8): `v.h`'s `namespace detail` included inside `extern "C++" {` in the root
/// (`x.h`, TU a) and directly in the root (`y.h`, TU b) is one view: the N2 walk goes
/// through the linkage block, so both readings record it as included in the root.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named v, x, y, a and b")]
fn render_sfh2_linkage_block_around_include() {
    let v = ("v.h", "namespace detail {\nstruct D { int v; };\nstruct E { int v; };\n}\n");
    let x = (
        "x.h",
        "namespace legacy {\nstruct A { int v; };\nextern \"C++\" {\n#include \"v.h\"\n}\nstruct Z { int v; };\n}\n",
    );
    let y = ("y.h", "namespace legacy {\n#include \"v.h\"\n}\n");
    let a = format!(
        "#include \"x.h\"\nint f($(legacy::detail::D) &d, $(legacy::detail::E) &e, $(legacy::A) &a, \
         $(legacy::Z) &z) {{ return d.v + e.v + a.v + z.v; }}\n{MINE7}"
    );
    let b = "#include \"y.h\"\nint g($(legacy::detail::D) &d) { return d.v; }\n".to_owned();
    for (t, pol) in [
        ("none", ""),
        ("stay_d", "stay legacy::detail::D\n"),
        ("stay_e", "stay legacy::detail::E\n"),
    ] {
        let tag = format!("sfh2_two_contexts_{t}");
        let r = run(&tag, &[v, x, y, ("a.cpp", &a), ("b.cpp", &b)], &two_tus(&[], &[]), pol);
        let views = r.fx.views();
        let vh: Vec<_> = views.iter().filter(|((f, _), _)| f.ends_with(b"/v.h")).collect();
        assert_eq!(vh.len(), 1, "{tag}: {vh:?}");
        let want: BTreeSet<(Vec<Vec<u8>>, bool)> =
            [(vec![b"legacy".to_vec(), b"detail".to_vec()], true)].into_iter().collect();
        assert_eq!(vh[0].1, &want, "{tag}: {}", r.summary());
        eprintln!("{tag}: {}", r.summary());
    }
}

/// MF-H1: the unit whose text writes the block declaration, for writers other than a
/// namespace-scope function: a lambda initialising a namespace-scope variable and one in
/// a default argument (the closure's owner: the variable, the function), a member function
/// (its class), an out-of-line definition at file scope, a local class's member function
/// (the enclosing function). A lambda owned by no declaration (in a `static_assert`) fails
/// the extract closed, named so. Each with `aa` defined in another TU.
#[test]
fn render_mfh1_writers() {
    let d = "#include \"x.h\"\nnamespace legacy {\nint aa = 1;\n}\n";
    let k = "namespace legacy {\nstruct K { int v; };\n";
    let cases = [
        (
            "nsvar_lambda",
            format!("{k}extern int u;\n}}\n"),
            "#include \"x.h\"\nnamespace legacy {\nint u = [] { extern int aa; return aa; }();\n}\n",
            "#include \"x.h\"\nint main() { return $(legacy::u) + $(legacy::K){}.v; }\n",
            "legacy::u",
        ),
        (
            "defarg",
            format!("{k}int u(int = [] {{ extern int aa; return aa; }}());\n}}\n"),
            "#include \"x.h\"\nnamespace legacy {\nint u(int a) { return a; }\n}\n",
            "#include \"x.h\"\nint main() { return $(legacy::u)() + $(legacy::K){}.v; }\n",
            "legacy::u",
        ),
        (
            "member",
            format!("{k}struct S {{ static int u(); }};\n}}\n"),
            "#include \"x.h\"\nnamespace legacy {\nint S::u() { extern int aa; return aa; }\n}\n",
            "#include \"x.h\"\nint main() { return $(legacy::S)::u() + $(legacy::K){}.v; }\n",
            "legacy::S",
        ),
        (
            "out_of_line",
            format!("{k}int u();\n}}\n"),
            "#include \"x.h\"\nint $(legacy::u)() { extern int aa; return aa; }\n",
            "#include \"x.h\"\nint main() { return $(legacy::u)() + $(legacy::K){}.v; }\n",
            "legacy::u",
        ),
        (
            "local_class",
            format!("{k}int u();\n}}\n"),
            "#include \"x.h\"\nnamespace legacy {\nint u() { struct L { static int f() { extern int aa; \
             return aa; } }; return L::f(); }\n}\n",
            "#include \"x.h\"\nint main() { return $(legacy::u)() + $(legacy::K){}.v; }\n",
            "legacy::u",
        ),
    ];
    let obs: [(&str, &[&str]); 3] = [("u.cpp", &[]), ("m.cpp", &[]), ("d.cpp", &[])];
    for (n, x, u, m, user) in &cases {
        for (pn, pol) in [
            ("none", String::new()),
            ("stay_user", format!("stay {user}\n")),
            ("stay_aa", "stay legacy::aa\n".to_owned()),
        ] {
            let tag = format!("mfh1_writer_{n}_{pn}");
            let files = [("x.h", x.as_str()), ("u.cpp", u), ("m.cpp", m), ("d.cpp", d)];
            let r = run(&tag, &files, &obs, &pol);
            let s = r.summary();
            let (su, sa) = (r.stays(user), stays_either(&r, "legacy::aa"));
            assert_eq!((su, sa), (pn != "none", pn != "none"), "{tag}: {s}");
            assert!(!r.stays("legacy::K"), "{tag}: {s}");
            link(&tag, &r, &["u.cpp", "m.cpp", "d.cpp"]);
        }
    }
    let x = format!(
        "{k}int u();\nstatic_assert([] {{ extern int aa; return sizeof(aa) == 4; }}());\n}}\n"
    );
    let e = fold_error(
        "mfh1_writer_static_assert",
        &[
            ("x.h", &x),
            ("u.cpp", "#include \"x.h\"\nnamespace legacy {\nint u() { return 0; }\n}\n"),
            ("d.cpp", d),
        ],
        &[("u.cpp", &[]), ("d.cpp", &[])],
        "",
    );
    assert!(
        e.starts_with("extract: unit_unknown: aa under --from is declared at block scope in a lambda owned by no declaration"),
        "{e}"
    );
}

// ===================================================================================
// WP-175 fix round 9 (M4-F2): units and ties the extract cannot see from the
// declaration it is looking at.

const DH9: (&str, &str) = ("d.cpp", "namespace legacy {\nint h() { return 3; }\n}\n");
const DX9: (&str, &str) = ("d.cpp", "namespace legacy {\nint x = 3;\n}\n");

/// The three policies of a tie `(name, owner)`: none, stay the target, stay the owner.
fn pols9(target: &str, owner: &str) -> [(&'static str, String); 3] {
    [
        ("none", String::new()),
        ("stay_target", format!("stay {target}\n")),
        ("stay_owner", format!("stay {owner}\n")),
    ]
}

/// One case of a tie: `target` and `owner` have one disposition under every policy, both
/// stay under a stay of either, and the pre and post images link.
fn tie9(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    mains: &[&str],
    target: &str,
    owner: &str,
) {
    for (pn, pol) in pols9(target, owner) {
        let tag = format!("{tag}_{pn}");
        let r = run(&tag, files, obs, &pol);
        let s = r.summary();
        let (st, so) = (stays_either(&r, target), stays_either(&r, owner));
        assert_eq!((st, so), (pn != "none", pn != "none"), "{tag}: {s}");
        link(&tag, &r, mains);
    }
}

/// MF-I1 (WI1): a block-scope declaration in a closure owned by a template parameter (a
/// default template argument) is written by the template's text: its tie is to the
/// template, also when a namespace-scope declaration of the target in the same TU hides
/// a dropped tie from the completeness check (the re-check's `zzi_tparmdecl_*`,
/// `zzi_tparm_vt`).
#[test]
fn render_mfi1_wi1_template_parameter_owners() {
    let m =
        |call: &str| format!("#include \"x.h\"\nint main() {{ return {call} == 3 ? 0 : 1; }}\n");
    let obs: [(&str, &[&str]); 2] = [("d.cpp", &[]), ("m.cpp", &[])];
    let mains = ["d.cpp", "m.cpp"];
    for (tag, x, call, target, owner, d) in [
        (
            "mfi1_tparmdecl_fn",
            "namespace legacy {\nint h();\ntemplate <class T = decltype([] { int h(); return h(); })>\n\
             int f() { return T{}(); }\n}\n",
            "$(legacy::f)()",
            "legacy::h",
            "legacy::f",
            DH9,
        ),
        (
            "mfi1_tparmdecl_after",
            "namespace legacy {\ntemplate <class T = decltype([] { int h(); return h(); })>\n\
             int f() { return T{}(); }\nint h();\n}\n",
            "$(legacy::f)()",
            "legacy::h",
            "legacy::f",
            DH9,
        ),
        (
            "mfi1_tparmdecl_cls",
            "namespace legacy {\nint h();\ntemplate <class T = decltype([] { int h(); return h(); })>\n\
             struct S { int v() { return T{}(); } };\n}\n",
            "$(legacy::S)<>{}.v()",
            "legacy::h",
            "legacy::S",
            DH9,
        ),
        (
            "mfi1_tparmdecl_var",
            "namespace legacy {\nextern int x;\ntemplate <class T = decltype([] { extern int x; return x; })>\n\
             int f() { return T{}(); }\n}\n",
            "$(legacy::f)()",
            "legacy::x",
            "legacy::f",
            DX9,
        ),
        (
            "mfi1_tparm_vt",
            "namespace legacy {\nint h();\ntemplate <class T = decltype([] { int h(); return h(); })>\n\
             int (*vt)() = +T{};\n}\n",
            "$(legacy::vt)<>()",
            "legacy::h",
            "legacy::vt",
            DH9,
        ),
    ] {
        let mm = m(call);
        tie9(tag, &[("x.h", x), d, ("m.cpp", &mm)], &obs, &mains, target, owner);
    }
}

/// MF-I1 variants: a block declaration `int h();` in a closure owned by a template type
/// parameter (of a function template, of a class template), a non-type template
/// parameter, a template template parameter's own parameter, a function parameter's
/// default argument, a variable template's initializer and its template parameter,
/// {with a namespace-scope declaration of `h` beside, block only} × {no policy, stay
/// `h`, stay the owner}. The alias template and the requires-clause are below.
#[test]
fn render_mfi1_variants() {
    let forms = [
        (
            "ttp_fn",
            "template <class T = decltype([] { int h(); return h(); })>\nint f() { return T{}(); }\n",
            "$(legacy::f)()",
            "legacy::f",
        ),
        (
            "ttp_cls",
            "template <class T = decltype([] { int h(); return h(); })>\n\
             struct S { int v() { return T{}(); } };\n",
            "$(legacy::S)<>{}.v()",
            "legacy::S",
        ),
        (
            "nttp",
            "template <int (*P)() = +[] { int h(); return h(); }>\nint f() { return P(); }\n",
            "$(legacy::f)()",
            "legacy::f",
        ),
        (
            "tmpl_tmpl",
            "template <template <class U = decltype([] { int h(); return h(); })> class TT>\n\
             int f() { return 3; }\ntemplate <class U> struct W {};\n",
            "$(legacy::f)<$(legacy::W)>()",
            "legacy::f",
        ),
        (
            "defarg",
            "int f(int = [] { int h(); return h(); }());\ninline int f(int a) { return a; }\n",
            "$(legacy::f)()",
            "legacy::f",
        ),
        (
            "vartmpl",
            "template <class T> int (*vt)() = +[] { int h(); return h(); };\n",
            "$(legacy::vt)<int>()",
            "legacy::vt",
        ),
        (
            "vartmpl_ttp",
            "template <class T = decltype([] { int h(); return h(); })>\nint (*vt)() = +T{};\n",
            "$(legacy::vt)<>()",
            "legacy::vt",
        ),
    ];
    let obs: [(&str, &[&str]); 2] = [("d.cpp", &[]), ("m.cpp", &[])];
    for (n, w, call, owner) in forms {
        for (dn, pre) in [("nsdecl", "int h();\n"), ("blockonly", "")] {
            let x = format!("namespace legacy {{\n{pre}{w}struct K {{ int v; }};\n}}\n");
            let m = format!(
                "#include \"x.h\"\nint main() {{ return {call} == 3 && $(legacy::K){{}}.v == 0 ? 0 : 1; }}\n"
            );
            let files = [("x.h", x.as_str()), DH9, ("m.cpp", m.as_str())];
            tie9(&format!("mfi1_{n}_{dn}"), &files, &obs, &["d.cpp", "m.cpp"], "legacy::h", owner);
        }
    }
}

/// MF-I1: an alias template's closure (`using A = decltype([] { int h(); ... })`) is tied
/// to the alias as the other template parameter owners are; clang 19 binds its block
/// `int h();` to `::h`, not `legacy::h` (Kiln binds it to `legacy::h`), so the images
/// compile and are not linked. A requires-clause's closure: the template carries no unit
/// key of its own there (its whole declaration is an `Unrecognised` barrier), so the
/// extract fails closed naming the tie it cannot record (N-I2).
#[test]
fn render_mfi1_alias_and_requires() {
    let obs: [(&str, &[&str]); 2] = [("d.cpp", &[]), ("m.cpp", &[])];
    for (dn, pre) in [("nsdecl", "int h();\n"), ("blockonly", "")] {
        let x = format!(
            "namespace legacy {{\n{pre}template <class T> using A = decltype([] {{ int h(); \
             return h(); }});\nstruct K {{ int v; }};\n}}\n"
        );
        let m = "#include \"x.h\"\nint main() { return $(legacy::A)<int>{}() == 3 && \
                 $(legacy::K){}.v == 0 ? 0 : 1; }\n";
        for (pn, pol) in pols9("legacy::h", "legacy::A") {
            let tag = format!("mfi1_alias_{dn}_{pn}");
            let r = run(&tag, &[("x.h", &x), DH9, ("m.cpp", m)], &obs, &pol);
            let s = r.summary();
            let (st, so) = (stays_either(&r, "legacy::h"), r.stays("legacy::A"));
            assert_eq!((st, so), (pn != "none", pn != "none"), "{tag}: {s}");
        }
    }
    let x = "namespace legacy {\nint h();\ntemplate <class T> requires ([] { int h(); return true; }()) \
             int rf(T) { return 0; }\n}\n";
    let e = fold_error(
        "mfi1_requires",
        &[("x.h", x), DH9, ("m.cpp", "#include \"x.h\"\nint main() { return legacy::rf(0); }\n")],
        &obs,
        "",
    );
    assert!(
        e.starts_with(
            "extract: unit_unknown: legacy::h() under --from is declared at block scope, \
                       and the unit whose text writes it has no unit key"
        ),
        "{e}"
    );
}

/// SF-I4 (Y2): a lambda in a lambda's default argument, beside a namespace-scope
/// declaration of the target, which hides a dropped tie from the completeness check: the
/// owner chain is walked to the namespace-scope unit (`legacy::u`), not one step.
#[test]
fn render_sfi4_lambda_in_lambda_default_argument() {
    let x = "namespace legacy {\nextern int x;\nint u(int = [](int b = [] { extern int x; return x; }()) \
             { return b; }());\nstruct K { int v; };\n}\n";
    let u = "#include \"x.h\"\nnamespace legacy {\nint u(int a) { return a; }\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::u)() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let obs: [(&str, &[&str]); 3] = [("d.cpp", &[]), ("u.cpp", &[]), ("m.cpp", &[])];
    tie9(
        "sfi4_lamlam",
        &[("x.h", x), DX9, ("u.cpp", u), ("m.cpp", m)],
        &obs,
        &["d.cpp", "u.cpp", "m.cpp"],
        "legacy::x",
        "legacy::u",
    );
}

/// SF-I3 and SF-I4 (Y6): an entity seen only at block scope is named by its
/// namespace-qualified name only, in a nested namespace too: `stay legacy::inner::x` and
/// `moves legacy::inner::x` name the inner one (declared only, S2), and a bare `stay x` or
/// `moves x` names nothing, though nothing else is called `x`.
#[test]
fn render_sfi3_block_first_bare_names() {
    let files = [
        (
            "x.h",
            "namespace legacy {\nint g();\nnamespace inner { int g3(); }\nstruct K { int v; };\n}\n",
        ),
        (
            "g.cpp",
            "#include \"x.h\"\nnamespace legacy {\nint g() { extern int x; return sizeof(x); }\n\
             namespace inner { int g3() { extern int x; return sizeof(x); } }\n}\n",
        ),
        (
            "m.cpp",
            "#include \"x.h\"\nint main() { return $(legacy::g)() == 4 && $(legacy::inner::g3)() == 4 \
             && $(legacy::K){}.v == 0 ? 0 : 1; }\n",
        ),
    ];
    let obs: [(&str, &[&str]); 2] = [("g.cpp", &[]), ("m.cpp", &[])];
    let r = run("sfi4_inner_stay", &files, &obs, "stay legacy::inner::x\n");
    let s = r.summary();
    let (lx, ix) = (key_at(&r, "x", &["legacy"]), key_at(&r, "x", &["legacy", "inner"]));
    let reasons = r.out.stay_set.get(&ix).map(<[StayReason]>::to_vec).unwrap_or_default();
    assert!(reasons.contains(&StayReason::S3Policy), "sfi4_inner_stay: {s}");
    let reasons = r.out.stay_set.get(&lx).map(<[StayReason]>::to_vec).unwrap_or_default();
    assert!(!reasons.contains(&StayReason::S3Policy), "sfi4_inner_stay: {s}");
    assert!(r.stays("legacy::inner::g3") && !r.stays("legacy::K"), "sfi4_inner_stay: {s}");
    link("sfi4_inner_stay", &r, &["g.cpp", "m.cpp"]);
    let r = run("sfi4_inner_moves", &files, &obs, "moves legacy::inner::x\n");
    let s = r.summary();
    let (lx, ix) = (key_at(&r, "x", &["legacy"]), key_at(&r, "x", &["legacy", "inner"]));
    assert!(
        !r.out.stay_set.contains(&ix) && !r.stays("legacy::inner::g3"),
        "sfi4_inner_moves: {s}"
    );
    assert!(r.out.stay_set.contains(&lx) && r.stays("legacy::g"), "sfi4_inner_moves: {s}");
    link("sfi4_inner_moves", &r, &["g.cpp", "m.cpp"]);
    for pol in ["stay x\n", "moves x\n"] {
        let e = fold_error("sfi3_bare", &files, &obs, pol);
        assert_eq!(e, format!("policy: {} names no entity", pol.trim_end()), "{pol}");
    }
}

/// The key of the entity displayed as `name` whose enclosing namespace path is `ns`.
fn key_at(r: &Done, name: &str, ns: &[&str]) -> Digest {
    let ns: Vec<Vec<u8>> = ns.iter().map(|c| c.as_bytes().to_vec()).collect();
    let mut hits: BTreeSet<Digest> = BTreeSet::new();
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                for ent in OwnershipFact::from_bytes(pl).unwrap().entities {
                    if ent.name.split('(').next() == Some(name) && ent.namespace_path == ns {
                        hits.insert(ent.key);
                    }
                }
            }
        }
    }
    assert_eq!(hits.len(), 1, "no single entity `{name}` in {ns:?}");
    hits.into_iter().next().unwrap()
}

/// SF-I2: a policy entry naming an anonymous union's member (`stay legacy::au`, and a
/// member of an anonymous struct nested in one, `stay legacy::na`) applies to the
/// union, the unit whose text writes it, and the fold says so; the union and every member
/// stay together and their uses keep their spelling. Once a hard error of the whole fold
/// (`unit_unknown: owned stay-set unit legacy::au`).
#[test]
fn render_sfi2_policy_names_a_member() {
    let bcpp = (
        "b.cpp",
        "#include \"x.h\"\nnamespace legacy {\nint s = 1;\n}\nint b() { return $(legacy::Z){}.v + $(legacy::s); }\n",
    );
    let mcpp = ("m.cpp", "int a();\nint b();\nint main() { return a() + b() == 3 ? 0 : 1; }\n");
    let obs: [(&str, &[&str]); 3] = [("a.cpp", &[]), ("b.cpp", &[]), ("m.cpp", &[])];
    for (tag, union_, uses, members) in [
        (
            "sfi2_au",
            "static union { int au; float af; };",
            "$(legacy::au) = 2; return $(legacy::au) + $(legacy::Y){}.v;",
            &["legacy::au"][..],
        ),
        (
            "sfi2_na",
            "static union { struct { int na; int nb; }; int nc; };",
            "$(legacy::na) = 2; return $(legacy::nc) + $(legacy::Y){}.v;",
            &["legacy::na", "legacy::nc"][..],
        ),
    ] {
        let xh = format!(
            "namespace legacy {{\nstruct Y {{ int v; }};\n{union_}\nstruct Z {{ int v; }};\n}}\n"
        );
        let acpp = format!("#include \"x.h\"\nint a() {{ {uses} }}\n");
        let files = [("x.h", xh.as_str()), ("a.cpp", acpp.as_str()), bcpp, mcpp];
        let pol = format!("stay {}\n", members[0]);
        let r = run(tag, &files, &obs, &pol);
        let sum = r.summary();
        for mem in members {
            assert!(r.stays(mem), "{tag}: {mem} moves: {sum}");
        }
        assert!(
            !r.stays("legacy::Y") && !r.stays("legacy::Z") && !r.stays("legacy::s"),
            "{tag}: {sum}"
        );
        let want = format!("policy: {}: `{}` is a member of unit ", pol.trim_end(), members[0]);
        assert!(
            r.out
                .notes
                .iter()
                .any(|n| n.starts_with(&want) && n.ends_with("; the policy applies to the unit")),
            "{tag}: {:?}",
            r.out.notes
        );
        link(tag, &r, &["a.cpp", "b.cpp", "m.cpp"]);
    }
}

/// The re-check's elaborated-type-specifier forms (`09` §2): `struct F` first declared
/// inside another declaration of `x.h`, `F` defined in `f.cpp` (`other`) or after it in
/// `x.h` (`same`), as `(name, x.h text, f.cpp text, the declaration that writes F)`.
fn mfi2_forms() -> [(&'static str, &'static str, &'static str, &'static str); 10] {
    [
        (
            "member",
            "struct C { struct F *p; int m(); };\n",
            "int C::m() { $(F|legacy::F) f; p = &f; return p->v; }\n",
            "legacy::C",
        ),
        (
            "param",
            "int use(struct F *p);\nstruct C { int m(); };\n",
            "int use($(F|legacy::F) *p) { return p->v; }\nint C::m() { $(F|legacy::F) f; return \
             $(use|legacy::use)(&f); }\n",
            "legacy::use",
        ),
        (
            "ret",
            "struct F *get();\nstruct C { int m(); };\n",
            "$(F|legacy::F) *get() { static $(F|legacy::F) f; return &f; }\nint C::m() { return \
             $(get|legacy::get)()->v; }\n",
            "legacy::get",
        ),
        (
            "targ",
            "template <class T> struct Box { T *t; };\nint tuse($(Box|legacy::Box)<struct F> *b);\n\
             struct C { int m(); };\n",
            "int tuse($(Box|legacy::Box)<$(F|legacy::F)> *b) { return b->t->v; }\nint C::m() { \
             $(F|legacy::F) f; $(Box|legacy::Box)<$(F|legacy::F)> b{&f}; return $(tuse|legacy::tuse)(&b); }\n",
            "legacy::tuse",
        ),
        (
            "base",
            "template <class T> struct Base { T *t = nullptr; };\nstruct C : $(Base|legacy::Base)<struct F> \
             { int m(); };\n",
            "int C::m() { $(F|legacy::F) f; t = &f; return t->v; }\n",
            "legacy::C",
        ),
        (
            "friend",
            "struct C { friend int fr(struct F *); int m(); };\n",
            "int fr($(F|legacy::F) *p) { return p->v; }\nint C::m() { $(F|legacy::F) f; return \
             $(fr|legacy::fr)(&f); }\n",
            "legacy::C",
        ),
        (
            "alias",
            "using FP = struct F *;\nstruct C { $(FP|legacy::FP) p; int m(); };\n",
            "int C::m() { $(F|legacy::F) f; p = &f; return p->v; }\n",
            "legacy::FP",
        ),
        (
            "varinit",
            "inline int n = sizeof(struct F *);\nstruct C { int m(); };\n",
            "int C::m() { $(F|legacy::F) f; return f.v + $(n|legacy::n) - (int)sizeof(void *); }\n",
            "legacy::n",
        ),
        (
            "typedef",
            "typedef struct F *FP;\nstruct C { $(FP|legacy::FP) p; int m(); };\n",
            "int C::m() { $(F|legacy::F) f; p = &f; return p->v; }\n",
            "legacy::FP",
        ),
        (
            "cidiom",
            "typedef struct F F;\nstruct C { $(F|legacy::F) *p; int m(); };\n",
            "int C::m() { $(F|legacy::F) f; p = &f; return p->v; }\n",
            "legacy::F",
        ),
    ]
}

/// MF-I2 (WI2): a class first declared by an elaborated-type-specifier inside another
/// declaration (`struct C { struct F *p; };`) is written by that declaration's text: it
/// is recorded at the enclosing unit's spans and tied to it (as WB4 ties a friend-first
/// class), so the two have one disposition. Every form of `mfi2_forms` × {F defined in
/// another TU, in the same header} × {no policy, stay F, stay the writer, stay C}; the
/// pre and post images link. `typedef struct F *FP;` and `typedef struct F F;` share the
/// typedef's span, as before (one span, refused and pinned whole, S6); a return type's
/// tag shares the function's span the same way.
#[test]
fn render_mfi2_variants() {
    for (n, x, f, outer) in mfi2_forms() {
        for (dn, same) in [("other", false), ("same", true)] {
            let fdef = "struct F { int v = 3; };\n";
            let xh = if same {
                format!("namespace legacy {{\n{x}{fdef}}}\n")
            } else {
                format!("namespace legacy {{\n{x}}}\n")
            };
            let fc = if same {
                format!("#include \"x.h\"\nnamespace legacy {{\n{f}}}\n")
            } else {
                format!("#include \"x.h\"\nnamespace legacy {{\n{fdef}{f}}}\n")
            };
            let m = "#include \"x.h\"\nint main() { return $(legacy::C){}.m() == 3 ? 0 : 1; }\n";
            let files = [("x.h", xh.as_str()), ("f.cpp", fc.as_str()), ("m.cpp", m)];
            let obs: [(&str, &[&str]); 2] = [("f.cpp", &[]), ("m.cpp", &[])];
            for (pn, pol) in [
                ("none", String::new()),
                ("stay_f", "stay legacy::F\n".to_owned()),
                ("stay_outer", format!("stay {outer}\n")),
                ("stay_c", "stay legacy::C\n".to_owned()),
            ] {
                let tag = format!("mfi2_{n}_{dn}_{pn}");
                let r = run(&tag, &files, &obs, &pol);
                let s = r.summary();
                let (sf, so) = (r.stays("legacy::F"), r.stays(outer));
                assert_eq!(sf, so, "{tag}: F and {outer} split: {s}");
                if pn == "stay_f" || pn == "stay_outer" {
                    assert!(sf, "{tag}: {s}");
                }
                if pn == "none" {
                    assert!(!sf, "{tag}: {s}");
                }
                if matches!(n, "member" | "base" | "friend") {
                    assert_eq!(r.stays("legacy::C"), sf, "{tag}: {s}");
                }
                link(&tag, &r, &["f.cpp", "m.cpp"]);
            }
        }
    }
}

/// MF-I2, the LLVM model: `LTOCodeGenerator.h:81` and `:88` write `struct LTOModule *` in
/// class `LTOCodeGenerator`, the first declaration of `LTOModule` in each TU that includes
/// `LTOCodeGenerator.h` before `LTOModule.h` (`lib/LTO/LTOCodeGenerator.cpp`,
/// `tools/lto/lto.cpp`, `tools/llvm-lto/llvm-lto.cpp`); `o.cpp` includes them the other
/// way. `M` and `CG` have one disposition under every policy, and the images link (the
/// re-check's `zzi_lto`; `struct M` in the class is not respelled by the rendering).
#[test]
fn render_mfi2_lto_model() {
    let x = ("x.h", "namespace legacy {\nstruct CG { bool add(struct M *); int v(); };\n}\n");
    let mh = ("mh.h", "namespace legacy {\nstruct M { int v = 3; };\n}\n");
    let cg = (
        "cg.cpp",
        "#include \"x.h\"\n#include \"mh.h\"\nnamespace legacy {\nbool CG::add($(M|legacy::M) *) \
         { return true; }\nint CG::v() { $(M|legacy::M) m; return add(&m) ? m.v : 0; }\n}\n",
    );
    let o = (
        "o.cpp",
        "#include \"mh.h\"\n#include \"x.h\"\nint o() { $(legacy::M) m; return $(legacy::CG){}.add(&m) ? 0 : 1; }\n",
    );
    let m = (
        "m.cpp",
        "#include \"x.h\"\nint o();\nint main() { return $(legacy::CG){}.v() == 3 && o() == 0 ? 0 : 1; }\n",
    );
    let obs: [(&str, &[&str]); 3] = [("cg.cpp", &[]), ("o.cpp", &[]), ("m.cpp", &[])];
    tie9(
        "mfi2_lto",
        &[x, mh, cg, o, m],
        &obs,
        &["cg.cpp", "o.cpp", "m.cpp"],
        "legacy::M",
        "legacy::CG",
    );
}

/// SF-I1: the ties of a hidden friend's block declaration (`friend int f(C) { extern int
/// x; ... }`) reach the class through the friend: `x`, `f` and `C` have one
/// disposition. Once `unit_unknown` for the whole TU under every policy.
#[test]
fn render_sfi1_hidden_friend_writer() {
    let x = "namespace legacy {\nstruct C { friend int f(C) { extern int x; return x; } };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return f($(legacy::C){}) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let obs: [(&str, &[&str]); 2] = [("d.cpp", &[]), ("m.cpp", &[])];
    for (pn, pol) in pols9("legacy::x", "legacy::C") {
        let tag = format!("sfi1_hfriend_{pn}");
        let r = run(&tag, &[("x.h", x), DX9, ("m.cpp", m)], &obs, &pol);
        let s = r.summary();
        let (sx, sc) = (stays_either(&r, "legacy::x"), r.stays("legacy::C"));
        assert_eq!((sx, sc), (pn != "none", pn != "none"), "{tag}: {s}");
        assert!(!r.stays("legacy::K"), "{tag}: {s}");
        link(&tag, &r, &["d.cpp", "m.cpp"]);
    }
}

/// WP-197's possible item (FR9 item 8): a function template declared in owned code and
/// defined only in a dependency (`dep/impl.cpp`, explicitly instantiated there and not
/// rebuilt) is declared only: S2 holds it, beside a defined overload and a defined
/// function template, whether or not an observer uses it, and so is a variable template
/// declared `extern` only (a dependency's `dep/use.cpp`,
/// which no observer reads, calls it), so its uses keep calling the symbol the
/// dependency defines.
#[test]
fn render_item8_declared_only_function_template() {
    let xh = "namespace legacy {\ntemplate <class T> int tf(T *);\nint tf(int);\n\
             template <class T> int td(T) { return 1; }\ntemplate <class T> extern int vt;\n\
             struct K { int v; };\n}\n";
    let dep = "namespace legacy {\ntemplate <class T> int tf(T *) { return 3; }\ntemplate int tf<int>(int *);\n\
               template <class T> int vt = 0;\ntemplate int vt<int>;\n}\n";
    let use_ =
        "#include \"x.h\"\nint u() { int i = 0; return legacy::tf(&i) + legacy::vt<int>; }\n";
    let dcpp = "#include \"x.h\"\nnamespace legacy {\nint tf(int) { return 0; }\n}\n";
    for (n, call) in [("used", "$(legacy::tf)(&i) + $(legacy::vt)<int> + "), ("unused", "u() + ")] {
        let m = format!(
            "#include \"x.h\"\nint u();\nint main() {{ int i = 0; return {call}$(legacy::tf|legacy::tf(int))(0) + \
             $(legacy::td)(0) + $(legacy::K){{}}.v == 4 ? 0 : 1; }}\n"
        );
        let files = [
            ("x.h", xh),
            ("dep/impl.cpp", dep),
            ("dep/use.cpp", use_),
            ("d.cpp", dcpp),
            ("m.cpp", &m),
        ];
        let obs: [(&str, &[&str]); 2] = [("d.cpp", &[]), ("m.cpp", &[])];
        for (pn, pol) in [("none", ""), ("stay_k", "stay legacy::K\n")] {
            let tag = format!("item8_tf_{n}_{pn}");
            let r = run(&tag, &files, &obs, pol);
            let sum = r.summary();
            assert_eq!(r.reasons("legacy::tf"), vec![StayReason::S2DeclaredOnly], "{tag}: {sum}");
            assert_eq!(r.reasons("legacy::vt"), vec![StayReason::S2DeclaredOnly], "{tag}: {sum}");
            assert!(!r.stays("legacy::tf(int)") && !r.stays("legacy::td"), "{tag}: {sum}");
            assert_eq!(r.stays("legacy::K"), pn == "stay_k", "{tag}: {sum}");
            link(&tag, &r, &["dep/impl.cpp", "dep/use.cpp", "d.cpp", "m.cpp"]);
        }
    }
}

// ===================================================================================
// WP-175 FR10: a unit under `--from` with no unit key (a function or class template
// whose requires-clause holds a lambda: `NoKey::Indeterminate`) never moves silently.
// Every path that records it gives an `unrecognised` barrier and an `unkeyed` entry at
// its span; the fold keeps its root block under `legacy` (`refuse(unkeyed_unit)`
// pinning the root's subtree movers, or the root kept whole with none) and names the
// unit in the plan.

const RF: &str = "template <class T> requires ([] { return true; }()) int rf(T) { return 3; }\n";
const KC: &str =
    "template <class T> requires ([] { return true; }()) struct C { int m() { return 3; } };\n";
const UKU: BlockRefusalKind = BlockRefusalKind::UnkeyedUnit;

/// The `unkeyed` entries every observer recorded for `rel`'s openings, as
/// `(open_offset, lo, hi, name)`, and whether each has an `unrecognised` or
/// `macro_expansion` barrier at its span.
fn unkeyed_of(r: &Done, rel: &str) -> Vec<(u64, u64, u64, String, bool)> {
    let path = r.fx.path(rel);
    let mut out = BTreeSet::new();
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file != path {
                continue;
            }
            let Some(pl) = blob.row(FACT_KIND_MEMBERS) else { continue };
            for op in MembersFact::from_bytes(pl).unwrap().openings {
                for u in &op.unkeyed {
                    let barred = op.barriers.iter().any(|b| {
                        (b.lo, b.hi) == (u.lo, u.hi)
                            && matches!(
                                b.kind,
                                BarrierKind::Unrecognised | BarrierKind::MacroExpansion
                            )
                    });
                    out.insert((op.open_offset, u.lo, u.hi, u.name.clone(), barred));
                }
            }
        }
    }
    out.into_iter().collect()
}

/// One FR10 case: converged, `rel` (the file holding the keyless unit `unit`) stays whole
/// under `legacy`, its root refused `unkeyed_unit` in round 1 exactly when `refused`,
/// the plan names the unit, and the pre and post images compile and link.
fn kl_case(
    tag: &str,
    files: &[(&str, &str)],
    mains: &[&str],
    policy: &str,
    rel: &str,
    unit: &str,
    refused: bool,
) -> Done {
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let r = run(tag, files, &obs, policy);
    let sum = r.summary();
    let uk = unkeyed_of(&r, rel);
    assert!(
        uk.iter().any(|(_, _, _, n, barred)| n.starts_with(unit) && *barred),
        "{tag}: no barred `unkeyed` entry for {unit} in {rel}: {uk:?}\n{sum}"
    );
    assert!(all_stay(&r, rel), "{tag}: {rel} does not stay whole:\n{sum}");
    assert_eq!(r.refused(0, rel, UKU), refused, "{tag}: unkeyed_unit refusal:\n{sum}");
    assert!(r.out.unkeyed_blocks >= 1, "{tag}: unkeyed_blocks = 0:\n{sum}");
    let note = format!("refuse(unkeyed_unit): `{unit}");
    assert!(
        r.out.notes.iter().any(|n| n.contains(&note) && n.contains("keeps its name")),
        "{tag}: no plan note for {unit}: {:?}",
        r.out.notes
    );
    link(tag, &r, mains);
    r
}

const KL_POLS: [(&str, &str); 2] = [("none", ""), ("stay_k", "stay legacy::K\n")];

/// FR9's audit cases, each under `none` and `stay legacy::K`: the keyless template
/// directly in the opening (3a), in an `#include`d file (W1), beside a keyed unit in the
/// included file, in a linkage block beside a keyed unit (SF-G1), and in a nested
/// namespace (written in the file, or in an `#include`d file). Before FR10, 7 of FR9's 10
/// post images did not compile.
#[test]
fn render_fr10_keyless_unit_paths() {
    let m = "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let m2 = "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && $(legacy::g)() == 0 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let d = ("d.cpp", "#include \"x.h\"\nnamespace legacy {\nint g() { return 0; }\n}\n");
    let x0 = format!("namespace legacy {{\n{RF}struct K {{ int v; }};\n}}\n");
    let x1 = "namespace legacy {\n#include \"in.h\"\nstruct K { int v; };\n}\n";
    let in2 = format!("{RF}int g();\n");
    let x3 = format!(
        "namespace legacy {{\nextern \"C++\" {{\n{RF}int g();\n}}\nstruct K {{ int v; }};\n}}\n"
    );
    let x4 = format!("namespace legacy {{\nnamespace in {{\n{RF}}}\nstruct K {{ int v; }};\n}}\n");
    let m4 = "#include \"x.h\"\nint main() { return legacy::in::rf(0) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (pn, pol) in KL_POLS {
        let stay = pn == "stay_k";
        kl_case(
            &format!("fr10_kl_direct_{pn}"),
            &[("x.h", &x0), ("m.cpp", m)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::rf",
            !stay,
        );
        kl_case(
            &format!("fr10_kl_include_{pn}"),
            &[("x.h", x1), ("in.h", RF), ("m.cpp", m)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::rf",
            !stay,
        );
        kl_case(
            &format!("fr10_kl_include_sib_{pn}"),
            &[("x.h", x1), ("in.h", &in2), d, ("m.cpp", m2)],
            &["d.cpp", "m.cpp"],
            pol,
            "x.h",
            "legacy::rf",
            true,
        );
        let r = kl_case(
            &format!("fr10_kl_linkage_{pn}"),
            &[("x.h", &x3), d, ("m.cpp", m2)],
            &["d.cpp", "m.cpp"],
            pol,
            "x.h",
            "legacy::rf",
            true,
        );
        // `d.cpp`'s block holds `g`, pinned with `x.h`'s root: it stays too.
        assert!(r.stays("legacy::g") && all_stay(&r, "d.cpp"), "{}", r.summary());
        // A nested namespace written in an `#include`d file (W1: its units at the
        // directive's range).
        let in3 = format!("namespace in {{\n{RF}}}\n");
        kl_case(
            &format!("fr10_kl_include_nested_{pn}"),
            &[("x.h", x1), ("in.h", &in3), ("m.cpp", m4)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::in::rf",
            !stay,
        );
        kl_case(
            &format!("fr10_kl_nested_{pn}"),
            &[("x.h", &x4), ("m.cpp", m4)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::in::rf",
            !stay,
        );
    }
}

/// The keyless unit written by a macro invocation as a nested namespace (W2), with a
/// skipped group and no mover (the root is kept whole, not refused), and alone in its
/// opening (no member at all).
#[test]
fn render_fr10_keyless_macro_skipped_alone() {
    let mk = "#define MK namespace in { template <class T> requires ([] { return true; }()) int rf(T) \
              { return 3; } }\n";
    let x = format!("{mk}namespace legacy {{\nMK\nstruct K {{ int v; }};\n}}\n");
    let m4 = "#include \"x.h\"\nint main() { return legacy::in::rf(0) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (pn, pol) in KL_POLS {
        let r = kl_case(
            &format!("fr10_kl_macro_{pn}"),
            &[("x.h", &x), ("m.cpp", m4)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::in::rf",
            pn == "none",
        );
        // N-J2: the barrier at the keyless unit's span has the macro kind.
        assert!(
            unkeyed_barrier_kinds(&r, "x.h", "legacy::in::rf")
                == [BarrierKind::MacroExpansion].into(),
            "{pn}: {:?}",
            unkeyed_barrier_kinds(&r, "x.h", "legacy::in::rf")
        );
    }
    // N-J2: one macro writes the keyless unit, a stayer and a mover. Under `stay
    // legacy::K` the invocation's span refuses `macro_body` (W2) beside the root's
    // `unkeyed_unit`, and not `include_split`: the keyless unit's barrier there has the
    // macro kind.
    let mk2 = format!(
        "#define MK2 {}struct K {{ int v; }}; inline int g() {{ return 1; }}\n",
        RF.trim_end()
    );
    let x2 = format!("{mk2}namespace legacy {{\nMK2\n}}\n");
    let m2 = "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && legacy::g() == 1 && \
              legacy::K{}.v == 0 ? 0 : 1; }\n";
    for (pn, pol) in KL_POLS {
        let r = kl_case(
            &format!("fr10_kl_macro_mixed_{pn}"),
            &[("x.h", &x2), ("m.cpp", m2)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::rf",
            true,
        );
        let stay_k = pn == "stay_k";
        assert_eq!(
            r.refused(0, "x.h", BlockRefusalKind::MacroBody),
            stay_k,
            "{pn}:\n{}",
            r.summary()
        );
        assert!(!r.refused(0, "x.h", IS), "{pn}:\n{}", r.summary());
    }
    let m = "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let xs =
        format!("namespace legacy {{\n{RF}#if 0\nint z;\n#endif\nstruct K {{ int v; }};\n}}\n");
    kl_case(
        "fr10_kl_skipped_stay_k",
        &[("x.h", &xs), ("m.cpp", m)],
        &["m.cpp"],
        "stay legacy::K\n",
        "x.h",
        "legacy::rf",
        false,
    );
    let xa = format!("namespace legacy {{\n{RF}}}\n");
    let ma = "#include \"x.h\"\nint main() { return legacy::rf(0) == 3 ? 0 : 1; }\n";
    kl_case(
        "fr10_kl_alone",
        &[("x.h", &xa), ("m.cpp", ma)],
        &["m.cpp"],
        "",
        "x.h",
        "legacy::rf",
        false,
    );
}

/// Pass 3b: a keyless class template whose explicit instantiation is written directly in
/// the opening, through an `#include` at member level, and at file scope (`outside`,
/// qualified: no opening holds it, so the class's own opening carries the pin); and the
/// keyless template inside a namespace whose braces are written by two headers (MF-F1,
/// recorded at the foreign home span).
#[test]
fn render_fr10_keyless_pass_3b() {
    let m = "#include \"x.h\"\nint main() { return legacy::C<int>{}.m() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let xd =
        format!("namespace legacy {{\n{KC}template struct C<int>;\nstruct K {{ int v; }};\n}}\n");
    let xi = format!("namespace legacy {{\n{KC}#include \"inst.h\"\nstruct K {{ int v; }};\n}}\n");
    let inst = ("inst.h", "template struct C<int>;\n");
    let xo = format!("namespace legacy {{\n{KC}struct K {{ int v; }};\n}}\n");
    let mo = format!("{m}template struct legacy::C<long>;\n");
    for (pn, pol) in KL_POLS {
        let none = pn == "none";
        kl_case(
            &format!("fr10_kl_inst_direct_{pn}"),
            &[("x.h", &xd), ("m.cpp", m)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::C",
            none,
        );
        let r = kl_case(
            &format!("fr10_kl_inst_include_{pn}"),
            &[("x.h", &xi), inst, ("m.cpp", m)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::C",
            none,
        );
        let inc = xi.find("#include").unwrap() as u64;
        assert!(
            unkeyed_of(&r, "x.h")
                .iter()
                .any(|(_, lo, _, n, b)| *lo == inc && n.starts_with("legacy::C") && *b),
            "fr10_kl_inst_include_{pn}: no entry at the #include: {:?}",
            unkeyed_of(&r, "x.h")
        );
        kl_case(
            &format!("fr10_kl_outside_{pn}"),
            &[("x.h", &xo), ("m.cpp", &mo)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::C",
            none,
        );
    }
    // Rows that are no member of the namespace (WA1): a member's explicit
    // instantiation, directly (3b's direct row) and through an `#include` (3b's
    // explicit-instantiation path).
    let xm =
        format!("namespace legacy {{\n{KC}template int C<int>::m();\nstruct K {{ int v; }};\n}}\n");
    let xmi =
        format!("namespace legacy {{\n{KC}#include \"minst.h\"\nstruct K {{ int v; }};\n}}\n");
    let minst = ("minst.h", "template int C<int>::m();\n");
    for (pn, pol) in KL_POLS {
        let none = pn == "none";
        let tag = format!("fr10_kl_member_inst_direct_{pn}");
        let r =
            kl_case(&tag, &[("x.h", &xm), ("m.cpp", m)], &["m.cpp"], pol, "x.h", "legacy::C", none);
        let at = xm.find("template int").unwrap() as u64;
        assert!(
            unkeyed_of(&r, "x.h")
                .iter()
                .any(|(_, lo, _, n, b)| *lo == at && n.starts_with("legacy::C") && *b),
            "{tag}: no entry at the instantiation: {:?}",
            unkeyed_of(&r, "x.h")
        );
        let tag = format!("fr10_kl_member_inst_include_{pn}");
        let r = kl_case(
            &tag,
            &[("x.h", &xmi), minst, ("m.cpp", m)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::C",
            none,
        );
        let inc = xmi.find("#include").unwrap() as u64;
        assert!(
            unkeyed_of(&r, "x.h")
                .iter()
                .any(|(_, lo, _, n, b)| *lo == inc && n.starts_with("legacy::C") && *b),
            "{tag}: no entry at the #include: {:?}",
            unkeyed_of(&r, "x.h")
        );
    }
    let xf = format!(
        "namespace legacy {{\n#include \"open.h\"\n{RF}#include \"close.h\"\nstruct K {{ int v; }};\n}}\n"
    );
    let mf = "#include \"x.h\"\nint main() { return legacy::v2::rf(0) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (pn, pol) in KL_POLS {
        let tag = format!("fr10_kl_foreign_{pn}");
        let obs: Vec<(&str, &[&str])> = vec![("m.cpp", &[][..])];
        let r = run(&tag, &[("x.h", &xf), OPEN_V2, CLOSE_V2, ("m.cpp", mf)], &obs, pol);
        let uk = unkeyed_of(&r, "x.h");
        assert!(
            uk.iter().any(|(_, _, _, n, b)| n.starts_with("legacy::v2::rf") && *b),
            "{tag}: no barred entry at the foreign home: {uk:?}\n{}",
            r.summary()
        );
        assert!(all_stay(&r, "x.h") && r.out.unkeyed_blocks >= 1, "{tag}: {}", r.summary());
        link(&tag, &r, &["m.cpp"]);
    }
}

/// WB4 with a class with no unit key: FR9's friend-first class in a keyless class
/// template (which failed the extract closed on `F`).
#[test]
fn render_fr10_keyless_class_friend() {
    let x5 = "namespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct C { friend struct F; \
              int m() { return 3; } };\nstruct K { int v; };\n}\n";
    let f5 = (
        "f.cpp",
        "#include \"x.h\"\nnamespace legacy {\nstruct F { int v = 3; };\nint fv() { return $(F|legacy::F){}.v; }\n}\n",
    );
    let m5 = "#include \"x.h\"\nnamespace legacy { int fv(); }\nint main() { return legacy::C<int>{}.m() == 3 && \
              $(legacy::fv)() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let ps5 = [("none", ""), ("stay_k", "stay legacy::K\n"), ("stay_f", "stay legacy::F\n")];
    for (pn, pol) in ps5 {
        let r = kl_case(
            &format!("fr10_kl_friend_{pn}"),
            &[("x.h", x5), f5, ("m.cpp", m5)],
            &["f.cpp", "m.cpp"],
            pol,
            "x.h",
            "legacy::C",
            true,
        );
        // `F` stays with `C`; `fv` moves and requalifies its use of `F`.
        assert!(r.stays("legacy::F") && !r.stays("legacy::fv"), "{}", r.summary());
    }
}

/// The case FR9 flagged as unbuilt: the class has no unit key and the TU also declares
/// `F` at namespace scope (in another header, defined by another TU), so the
/// completeness check passes; the tie must keep `F` with the pinned class, or the
/// friendship grants the wrong `F` (before FR10: silent, and `F::get` cannot reach the
/// private member).
#[test]
fn render_fr10_keyless_class_friend_nsdecl() {
    let x6 = "namespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct C { friend struct F; \
              private: int p = 3; };\nstruct K { int v; };\n}\n";
    let fd = ("fd.h", "namespace legacy {\nstruct F { int get(); };\n}\n");
    let f6 = (
        "f.cpp",
        "#include \"x.h\"\n#include \"fd.h\"\nnamespace legacy {\nint F::get() { return ::legacy::C<int>{}.p; }\n}\n",
    );
    let m6 = "#include \"x.h\"\n#include \"fd.h\"\nint main() { return $(legacy::F){}.get() == 3 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (pn, pol) in KL_POLS {
        let r = kl_case(
            &format!("fr10_kl_friend_nsdecl_{pn}"),
            &[("x.h", x6), fd, f6, ("m.cpp", m6)],
            &["f.cpp", "m.cpp"],
            pol,
            "x.h",
            "legacy::C",
            true,
        );
        assert!(
            r.stays("legacy::F") && all_stay(&r, "fd.h") && all_stay(&r, "f.cpp"),
            "{}",
            r.summary()
        );
    }
}

/// A keyless hidden friend of a keyed class: an `unkeyed` entry at the class's span.
#[test]
fn render_fr10_keyless_hidden_friend() {
    let x7 = "namespace legacy {\nstruct H { template <class T> requires ([] { return true; }()) \
              friend int ff(T) { return 3; } };\nstruct K { int v; };\n}\n";
    let m7 = "#include \"x.h\"\nint main() { return ff($(legacy::H){}) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (pn, pol) in KL_POLS {
        let r = kl_case(
            &format!("fr10_kl_friend_keyless_{pn}"),
            &[("x.h", x7), ("m.cpp", m7)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::ff",
            true,
        );
        assert!(r.stays("legacy::H"), "{}", r.summary());
    }
    // The hidden friend called by no TU: no use ties `H`, so only the friend's own
    // entry at `H`'s spans pins the root.
    let m0 = "#include \"x.h\"\nint main() { return sizeof($(legacy::H)) == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (pn, pol) in KL_POLS {
        kl_case(
            &format!("fr10_kl_friend_keyless_unused_{pn}"),
            &[("x.h", x7), ("m.cpp", m0)],
            &["m.cpp"],
            pol,
            "x.h",
            "legacy::ff",
            true,
        );
    }
}

/// The `unkeyed` entries every observer recorded for `rel`'s openings, as `(name, cause)`.
fn unkeyed_causes(r: &Done, rel: &str) -> BTreeSet<(String, String)> {
    let path = r.fx.path(rel);
    let mut out = BTreeSet::new();
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file != path {
                continue;
            }
            let Some(pl) = blob.row(FACT_KIND_MEMBERS) else { continue };
            for op in MembersFact::from_bytes(pl).unwrap().openings {
                out.extend(op.unkeyed.iter().map(|u| (u.name.clone(), u.cause.clone())));
            }
        }
    }
    out
}

/// The kinds of the barriers at the spans of `rel`'s `unkeyed` entries named `unit`.
fn unkeyed_barrier_kinds(r: &Done, rel: &str, unit: &str) -> BTreeSet<BarrierKind> {
    let path = r.fx.path(rel);
    let mut out = BTreeSet::new();
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file != path {
                continue;
            }
            let Some(pl) = blob.row(FACT_KIND_MEMBERS) else { continue };
            for op in MembersFact::from_bytes(pl).unwrap().openings {
                for u in op.unkeyed.iter().filter(|u| u.name.starts_with(unit)) {
                    out.extend(
                        op.barriers.iter().filter(|b| (b.lo, b.hi) == (u.lo, u.hi)).map(|b| b.kind),
                    );
                }
            }
        }
    }
    out
}

/// J3 (SF-J1): one opening seen twice in one TU (an unguarded header included twice),
/// the keyless unit only in the second view. `x.h` stays whole; the use the oracle
/// spells `::legacy::rf` still finds it.
#[test]
fn render_fr10_keyless_twice() {
    let x = "namespace legacy {\nint g();\nFOO\n}\n";
    let a = "#define FOO\n#include \"x.h\"\n#undef FOO\n#define FOO template <class T> requires ([] { return true; }()) \
             int rf(T) { return 7; }\n#include \"x.h\"\nint main() { return $(legacy::g)() == 1 && \
             $(legacy::rf|=::legacy::rf)(0) == 7 ? 0 : 1; }\n";
    let b = "#define FOO\n#include \"x.h\"\nnamespace legacy { int g() { return 1; } }\nnamespace legacy { struct K { int v; }; }\n\
             int kk($(legacy::K) k) { return k.v; }\n";
    fr11_case(
        "fr10_kl_twice",
        &[("x.h", x), ("a.cpp", a), ("b.cpp", b)],
        &["a.cpp", "b.cpp"],
        &KL_POLS,
        |pn, r| {
            assert!(all_stay(r, "x.h") && stays_either(r, "legacy::g"), "{pn}:\n{}", r.summary());
            assert!(
                unkeyed_causes(r, "x.h").iter().any(|(n, _)| n.starts_with("legacy::rf")),
                "{pn}: {:?}",
                unkeyed_causes(r, "x.h")
            );
        },
    );
}

/// J6 (SF-J2): the `unsupported` cause (a key that would need a closure type as its
/// owner) is reached by a class and a variable partial specialisation with a
/// requires-clause lambda; the plan names the unit and the cause. (`collision` is not
/// reachable under rule-free keys, `visibility_by_use` is a cause of the unit stream,
/// not of a key, and `pending` has no production path: see WP-175, fix round 11.)
#[test]
fn render_fr10_keyless_unsupported_cause() {
    let xc = "namespace legacy {\ntemplate <class T> struct C2 { int m() { return 1; } };\ntemplate <class T> \
              requires ([] { return true; }()) struct C2<T *> { int m() { return 3; } };\nstruct K { int v; };\n}\n";
    let mc = "#include \"x.h\"\nint main() { return legacy::C2<int *>{}.m() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let xv = "namespace legacy {\ntemplate <class T> constexpr int vt = 1;\ntemplate <class T> \
              requires ([] { return true; }()) constexpr int vt<T *> = 3;\nstruct K { int v; };\n}\n";
    let mv = "#include \"x.h\"\nint main() { return legacy::vt<int *> == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (t, x, m, unit) in [("class", xc, mc, "legacy::C2<"), ("var", xv, mv, "legacy::vt<")] {
        fr11_case(
            &format!("fr10_kl_unsupported_{t}"),
            &[("x.h", x), ("m.cpp", m)],
            &["m.cpp"],
            &KL_POLS,
            |pn, r| {
                let uk = unkeyed_causes(r, "x.h");
                assert!(
                    uk.iter()
                        .any(|(n, c)| n.starts_with(unit) && c.contains("local/closure-owner")),
                    "{t} {pn}: {uk:?}"
                );
                assert!(
                    all_stay(r, "x.h") && r.refused(0, "x.h", UKU),
                    "{t} {pn}:\n{}",
                    r.summary()
                );
                assert!(
                    r.out
                        .notes
                        .iter()
                        .any(|n| n.contains("refuse(unkeyed_unit)")
                            && n.contains("local/closure-owner")),
                    "{t} {pn}: {:?}",
                    r.out.notes
                );
            },
        );
    }
}

// ===================================================================================
// WP-175 fix round 11. The bug class: a unit the fold cannot track moves or stays
// wrongly, or splits from what it needs. Every case: every policy, both observer
// orders, the images compiled, linked and run.

/// Links the pre and the post image of `mains` (as [`link`]) and runs both programs:
/// each exits 0.
fn link_run(tag: &str, done: &Done, mains: &[&str]) {
    link(tag, done, mains);
    if compiler().is_none() {
        return;
    }
    let root = done.fx.tree.root();
    for img in ["zz_pre", "zz_post"] {
        let st =
            std::process::Command::new(root.join(img).join("a.out")).status().expect("run a.out");
        assert!(st.success(), "{tag}: the {img} program exits {st}:\n{}", done.summary());
    }
}

/// Runs one case under each policy `(name, policy)`, with the observers `mains` in their
/// order and reversed: converged, the images compiled, linked and run; then
/// `check(policy name, result)`.
fn fr11_case(
    tag: &str,
    files: &[(&str, &str)],
    mains: &[&str],
    pols: &[(&str, &str)],
    check: impl Fn(&str, &Done),
) {
    let fwd = mains.to_vec();
    let mut rev = fwd.clone();
    rev.reverse();
    for (pn, pol) in pols {
        for (o, order) in [("f", &fwd), ("r", &rev)] {
            if o == "r" && rev == fwd {
                continue;
            }
            let t = format!("{tag}_{pn}_{o}");
            let obs: Vec<(&str, &[&str])> = order.iter().map(|m| (*m, &[][..])).collect();
            let r = run(&t, files, &obs, pol);
            link_run(&t, &r, order);
            check(pn, &r);
        }
    }
}

const P_K: (&str, &str) = ("stay_k", "stay legacy::K\n");

/// WJ1: a keyless specialisation (class or variable partial specialisation, function
/// explicit specialisation, deduction guide) of a KEYED primary written in another
/// opening, a nested namespace, a `.cpp`, or outside every opening: its `unkeyed`
/// entry's span also records the primary's key, so the root pin pins the primary (or,
/// with no opening, the primary's own spans are pinned). Before FR11 the primary moved
/// and the specialisation stayed: the post image did not compile.
#[test]
fn render_fr11_keyless_specialisations() {
    let p3 = |n: &'static str, p: &'static str| [("none", ""), P_K, (n, p)];
    // class partial specialisation in another header
    let xp = "namespace legacy {\ntemplate <class T> struct C2 { int m() { return 1; } };\nstruct K { int v; };\n}\n";
    let yp = "#include \"x.h\"\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct C2<T *> \
              { int m() { return 3; } };\n}\n";
    let mp = "#include \"y.h\"\nint dv();\nint main() { return $(legacy::C2)<int *>{}.m() == 3 && dv() == 3 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let dp = "#include \"y.h\"\nint dv() { return $(legacy::C2)<long *>{}.m(); }\n";
    let moves_k = |pn: &str, r: &Done| pn != "none" || !stays_either(r, "legacy::K");
    fr11_case(
        "fr11_wj1_partial_hdr",
        &[("x.h", xp), ("y.h", yp), ("d.cpp", dp), ("m.cpp", mp)],
        &["d.cpp", "m.cpp"],
        &p3("stay_c2", "stay legacy::C2\n"),
        |pn, r| {
            assert!(stays_either(r, "legacy::C2") && all_stay(r, "y.h"), "{pn}:\n{}", r.summary());
            assert!(moves_k(pn, r), "{pn}: K is held:\n{}", r.summary());
        },
    );
    let xh = "#pragma once\nnamespace legacy {\ntemplate <class T> struct C2 { int m() { return 1; } };\nstruct K { int v; };\n}\n";
    let m1 = "#include \"x.h\"\nint dv();\nint main() { return dv() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    // class partial specialisation in a .cpp's own opening
    let dc = "#include \"x.h\"\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct C2<T *> \
              { int m() { return 3; } };\n}\nint dv() { return $(legacy::C2)<long *>{}.m(); }\n";
    // the same written outside every opening, qualified
    let dq = "#include \"x.h\"\ntemplate <class T> requires ([] { return true; }()) struct legacy::C2<T *> \
              { int m() { return 3; } };\nint dv() { return $(legacy::C2)<long *>{}.m(); }\n";
    for (t, d) in [("partial_cpp", dc), ("partial_outside", dq)] {
        fr11_case(
            &format!("fr11_wj1_{t}"),
            &[("x.h", xh), ("d.cpp", d), ("m.cpp", m1)],
            &["d.cpp", "m.cpp"],
            &p3("stay_c2", "stay legacy::C2\n"),
            |pn, r| {
                assert!(stays_either(r, "legacy::C2"), "{t} {pn}:\n{}", r.summary());
                // Outside every opening, the primary's own spans are pinned: its root,
                // and `K` with it.
                assert!(
                    t == "partial_outside" || moves_k(pn, r),
                    "{t} {pn}: K is held:\n{}",
                    r.summary()
                );
            },
        );
    }
    // a partial specialisation of a nested namespace's primary, in another header
    let xn = "#pragma once\nnamespace legacy {\nnamespace in { template <class T> struct C3 { int m() { return 1; } }; }\n\
              struct K { int v; };\n}\n";
    let yn = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace in { template <class T> requires \
              ([] { return true; }()) struct C3<T *> { int m() { return 3; } }; }\nint g();\n}\n";
    let dn = "#include \"y.h\"\nnamespace legacy { int g() { return 0; } }\nint dv() { return $(legacy::in::C3)<long *>{}.m(); }\n";
    let mn = "#include \"y.h\"\nint dv();\nint main() { return dv() == 3 && $(legacy::in::C3)<int *>{}.m() == 3 && \
              $(legacy::g)() == 0 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj1_partial_nested",
        &[("x.h", xn), ("y.h", yn), ("d.cpp", dn), ("m.cpp", mn)],
        &["d.cpp", "m.cpp"],
        &KL_POLS,
        |pn, r| {
            assert!(stays_either(r, "legacy::in::C3") && moves_k(pn, r), "{pn}:\n{}", r.summary());
        },
    );
    // a variable template partial specialisation in a .cpp
    let xv = "#pragma once\nnamespace legacy {\ntemplate <class T> constexpr int vt = 1;\nstruct K { int v; };\n}\n";
    let dv = "#include \"x.h\"\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) constexpr int \
              vt<T *> = 3;\n}\nint dv() { return $(legacy::vt)<long *>; }\n";
    fr11_case(
        "fr11_wj1_vpartial",
        &[("x.h", xv), ("d.cpp", dv), ("m.cpp", m1)],
        &["d.cpp", "m.cpp"],
        &p3("stay_vt", "stay legacy::vt\n"),
        |pn, r| assert!(stays_either(r, "legacy::vt") && moves_k(pn, r), "{pn}:\n{}", r.summary()),
    );
    // a function explicit specialisation deduced from a closure type (key/cycle), in a
    // .cpp's opening and outside every opening
    let xf = "#pragma once\nnamespace legacy {\ntemplate <class T> int sp(T) { return 1; }\nstruct K { int v; };\n}\n";
    let df = "#include \"x.h\"\nnamespace legacy {\ntemplate <> int sp(decltype([] { return 3; }) l) { return l(); }\n}\n\
              int dv() { return 3; }\n";
    let dfq = "#include \"x.h\"\ntemplate <> int legacy::sp(decltype([] { return 3; }) l) { return l(); }\nint dv() { return 3; }\n";
    let mf = "#include \"x.h\"\nint dv();\nint main() { return dv() == 3 && $(legacy::sp)(0) == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    for (t, d) in [("fspec", df), ("fspec_outside", dfq)] {
        fr11_case(
            &format!("fr11_wj1_{t}"),
            &[("x.h", xf), ("d.cpp", d), ("m.cpp", mf)],
            &["d.cpp", "m.cpp"],
            &p3("stay_sp", "stay legacy::sp\n"),
            |pn, r| {
                let k = t == "fspec_outside" || moves_k(pn, r);
                assert!(stays_either(r, "legacy::sp") && k, "{t} {pn}:\n{}", r.summary());
            },
        );
    }
    // a keyless deduction guide of a keyed class template, in another header
    let xw = "#pragma once\nnamespace legacy {\ntemplate <class T> struct W { T v; W(T x) : v(x) {} int m() { return 1; } };\n\
              struct K { int v; };\n}\n";
    let yw = "#pragma once\n#include \"x.h\"\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) \
              W(T *) -> W<T *>;\nint g();\n}\n";
    let dw = "#include \"y.h\"\nnamespace legacy { int g() { return 0; } }\n";
    let mw = "#include \"y.h\"\nint main() { int i = 0; $(legacy::W) w{&i}; return w.m() == 1 && $(legacy::g)() == 0 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj1_dguide",
        &[("x.h", xw), ("y.h", yw), ("d.cpp", dw), ("m.cpp", mw)],
        &["d.cpp", "m.cpp"],
        &p3("stay_w", "stay legacy::W\n"),
        |pn, r| assert!(stays_either(r, "legacy::W") && moves_k(pn, r), "{pn}:\n{}", r.summary()),
    );
}

/// x.h: `rf` (keyless) and `K`; the users are written in `c.cpp` and `m.cpp`.
fn rf_x(pragma: bool, nested: bool) -> String {
    let p = if pragma { "#pragma once\n" } else { "" };
    if nested {
        format!("{p}namespace legacy {{\nnamespace in {{\n{RF}}}\nstruct K {{ int v; }};\n}}\n")
    } else {
        format!("{p}namespace legacy {{\n{RF}struct K {{ int v; }};\n}}\n")
    }
}

/// WJ2: a keyless unit stays; every unit holding an unqualified (or relatively
/// qualified, or ADL-found) reference to it is tied to its pin and stays with it, never
/// respelled. A unit found through a using-declaration or a using-directive written
/// under the root ties the declaration's unit too.
#[test]
fn render_fr11_keyless_users_tied() {
    let caller = |pn: &str, r: &Done, name: &str| {
        assert!(stays_either(r, name), "{pn}: {name} moves:\n{}", r.summary());
    };
    // an unqualified use from another TU's opening
    let x = rf_x(false, false);
    let c = "#include \"x.h\"\nnamespace legacy {\nint caller() { return rf(0); }\n}\n";
    let m = "#include \"x.h\"\nnamespace legacy { int caller(); }\nint main() { return $(legacy::caller)() == 3 && \
             $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_unq",
        &[("x.h", &x), ("c.cpp", c), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &KL_POLS,
        |pn, r| {
            caller(pn, r, "legacy::caller");
        },
    );
    // a use through a using-declaration of the keyless unit, in a nested namespace
    let xp = rf_x(true, false);
    let c4 = "#include \"x.h\"\nnamespace legacy {\nnamespace in {\nusing legacy::rf;\nint caller() { return rf(0); }\n\
              int other() { return 1; }\n}\n}\n";
    let m4 = "#include \"x.h\"\nnamespace legacy { namespace in { int caller(); int other(); } }\nint main() { return \
              $(legacy::in::caller)() == 3 && $(legacy::in::other)() == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_using_decl",
        &[("x.h", &xp), ("c.cpp", c4), ("m.cpp", m4)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_o", "stay legacy::in::other\n")],
        |pn, r| caller(pn, r, "legacy::in::caller"),
    );
    // the using-declaration (absolutely qualified, so not tied by its own spelling) is
    // the only way the staying caller finds `rf`: it stays with it
    let xd = format!(
        "#pragma once\nnamespace legacy {{\nnamespace d {{\n{RF}}}\nstruct K {{ int v; }};\n}}\n"
    );
    let cd = "#include \"x.h\"\nnamespace legacy {\nusing ::legacy::d::rf;\nint caller() { return rf(0); }\n\
              int other() { return 1; }\n}\n";
    let md = "#include \"x.h\"\nnamespace legacy { int caller(); int other(); }\nint main() { return \
              $(legacy::caller)() == 3 && $(legacy::other)() == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_using_decl_only",
        &[("x.h", &xd), ("c.cpp", cd), ("m.cpp", md)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_o", "stay legacy::other\n")],
        |pn, r| caller(pn, r, "legacy::caller"),
    );
    // a relative qualifier `in::rf` (ties); the absolute `legacy::in::rf` (no tie)
    let xn = rf_x(true, true);
    let m7 = "#include \"x.h\"\nnamespace legacy { int caller(); namespace in { int other(); } }\nint main() { return \
              $(legacy::caller)() == 3 && $(legacy::in::other)() == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let c7 = "#include \"x.h\"\nnamespace legacy {\nint caller() { return in::rf(0); }\nnamespace in { int other() { return 1; } }\n}\n";
    fr11_case(
        "fr11_wj2_relative",
        &[("x.h", &xn), ("c.cpp", c7), ("m.cpp", m7)],
        &["c.cpp", "m.cpp"],
        &KL_POLS,
        |pn, r| {
            caller(pn, r, "legacy::caller");
        },
    );
    let c7b = "#include \"x.h\"\nnamespace legacy {\nint caller() { return legacy::in::rf(0); }\nnamespace in { int other() \
               { return 1; } }\n}\n";
    fr11_case(
        "fr11_wj2_absolute",
        &[("x.h", &xn), ("c.cpp", c7b), ("m.cpp", m7)],
        &["c.cpp", "m.cpp"],
        &KL_POLS,
        |pn, r| {
            assert!(
                pn != "none" || !stays_either(r, "legacy::caller"),
                "{pn}: caller held:\n{}",
                r.summary()
            );
        },
    );
    // a dependent unqualified call in a template, in another header
    let c11 = "#pragma once\n#include \"x.h\"\nnamespace legacy {\ntemplate <class T> int caller(T t) { return rf(t); }\nint g();\n}\n";
    let d11 = "#include \"c.h\"\nnamespace legacy { int g() { return 0; } }\n";
    let m11 = "#include \"c.h\"\nint main() { return $(legacy::caller)(0) == 3 && $(legacy::g)() == 0 && \
               $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_dependent",
        &[("x.h", &xp), ("c.h", c11), ("d.cpp", d11), ("m.cpp", m11)],
        &["d.cpp", "m.cpp"],
        &KL_POLS,
        |pn, r| caller(pn, r, "legacy::caller"),
    );
    // found through a using-directive written in the moving block
    let xu = rf_x(true, true);
    let c12 = "#include \"x.h\"\nnamespace legacy {\nusing namespace in;\nint caller() { return rf(0); }\n\
               struct Q { int v = 2; };\n}\nint qv() { return $(legacy::Q){}.v; }\n";
    let m12 = "#include \"x.h\"\nnamespace legacy { int caller(); }\nint qv();\nint main() { return $(legacy::caller)() == 3 \
               && qv() == 2 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_udir",
        &[("x.h", &xu), ("c.cpp", c12), ("m.cpp", m12)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_q", "stay legacy::Q\n")],
        |pn, r| caller(pn, r, "legacy::caller"),
    );
    // an out-of-line definition at file scope using it unqualified
    let c13 = "#include \"x.h\"\nnamespace legacy { int caller(); }\nint legacy::caller() { return rf(0); }\n";
    fr11_case(
        "fr11_wj2_outside_def",
        &[("x.h", &xp), ("c.cpp", c13), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &KL_POLS,
        |pn, r| {
            caller(pn, r, "legacy::caller");
        },
    );
}

/// WJ2 through ADL: a call from file scope finds the keyless `rf` through `K`'s
/// associated namespace (directly, or through a template argument); `K` is tied to
/// `rf`'s pin and stays with it.
#[test]
fn render_fr11_keyless_adl_tied() {
    let x = "#pragma once\nnamespace legacy {\nstruct K { int v; };\n}\n";
    let r = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let m = "#include \"r.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let direct = "#include \"r.h\"\nint caller() { return rf($(legacy::K){}); }\n";
    let targ = "#include \"r.h\"\ntemplate <class T> struct W {};\nint caller() { return rf(W<$(legacy::K)>{}); }\n";
    for (t, c) in [("direct", direct), ("targ", targ)] {
        fr11_case(
            &format!("fr11_wj2_adl_{t}"),
            &[("x.h", x), ("r.h", &r), ("c.cpp", c), ("m.cpp", m)],
            &["c.cpp", "m.cpp"],
            &[("none", "")],
            |pn, d| assert!(stays_either(d, "legacy::K"), "{t} {pn}: K moves:\n{}", d.summary()),
        );
    }
}

/// WJ2 from text no keyed unit holds: a `static_assert` (content-keyed) in another
/// opening, and an explicit instantiation whose argument is a keyless class template
/// (a use held by the namespace: recorded at its position). The opening holding the use
/// is pinned with it.
#[test]
fn render_fr11_keyless_users_in_text() {
    let x = rf_x(true, false);
    let y = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nstatic_assert(sizeof(rf(0)) == sizeof(int));\n\
             struct Q { int v = 2; };\n}\n";
    let m = "#include \"y.h\"\nint main() { return $(legacy::Q){}.v == 2 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_static_assert",
        &[("x.h", &x), ("y.h", y), ("m.cpp", m)],
        &["m.cpp"],
        &[("none", ""), P_K, ("stay_q", "stay legacy::Q\n")],
        |pn, r| {
            assert!(stays_either(r, "legacy::Q") && all_stay(r, "y.h"), "{pn}:\n{}", r.summary());
        },
    );
    let xc = format!(
        "#pragma once\nnamespace legacy {{\n{KC}template <class T> int sp(T t) {{ return t.m(); }}\nstruct K {{ int v; }};\n}}\n"
    );
    let yc = "#include \"x.h\"\nnamespace legacy {\ntemplate int sp<C<int>>(C<int>);\nstruct Q { int v = 2; };\n}\n\
              int yv() { return $(legacy::Q){}.v; }\n";
    let mc = "#include \"x.h\"\nint yv();\nint main() { return yv() == 2 && $(legacy::sp)(legacy::C<int>{}) == 3 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    // the same deduced (`template int sp(C<int>);`): the parameter, of no function, is
    // the only text naming `C`; `sp` in its own header would move without the tie
    let xk = format!("#pragma once\nnamespace legacy {{\n{KC}struct K {{ int v; }};\n}}\n");
    let zk = "#pragma once\n#include \"x.h\"\nnamespace legacy {\ntemplate <class T> int sp(T t) { return t.m(); }\n}\n";
    let yk = "#include \"z.h\"\nnamespace legacy {\ntemplate int sp(C<int>);\nstruct Q { int v = 2; };\n}\n\
              int yv() { return $(legacy::Q){}.v; }\n";
    let mk = "#include \"z.h\"\nint yv();\nint main() { return yv() == 2 && $(legacy::sp)(legacy::C<int>{}) == 3 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_inst_deduced",
        &[("x.h", &xk), ("z.h", zk), ("y.cpp", yk), ("m.cpp", mk)],
        &["y.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_q", "stay legacy::Q\n")],
        |pn, r| assert!(stays_either(r, "legacy::sp"), "{pn}:\n{}", r.summary()),
    );
    fr11_case(
        "fr11_wj2_inst_arg",
        &[("x.h", &xc), ("y.cpp", yc), ("m.cpp", mc)],
        &["y.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_sp", "stay legacy::sp\n")],
        |pn, r| assert!(stays_either(r, "legacy::Q"), "{pn}:\n{}", r.summary()),
    );
}

/// WJ2 friend shapes of a keyless class template: `F` declared before it (its member's
/// unqualified use of `C` ties `F`), a friend class template, a friend function template.
#[test]
fn render_fr11_keyless_friend_users() {
    let ps = [("none", ""), P_K, ("stay_f", "stay legacy::F\n")];
    let fh = ("f0.h", "#pragma once\nnamespace legacy {\nstruct F { int get(); };\n}\n");
    let x = "#pragma once\n#include \"f0.h\"\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) \
             struct C { friend struct $(F|legacy::F); private: int p = 3; };\nstruct K { int v; };\n}\n";
    let f = (
        "f.cpp",
        "#include \"x.h\"\nnamespace legacy {\nint F::get() { return $(C|=::legacy::C)<int>{}.p; }\n}\n",
    );
    let m = "#include \"x.h\"\nint main() { return $(legacy::F){}.get() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_fr_before",
        &[fh, ("x.h", x), f, ("m.cpp", m)],
        &["f.cpp", "m.cpp"],
        &ps,
        |pn, r| {
            assert!(stays_every(r, "legacy::F"), "{pn}: F moves:\n{}", r.summary());
        },
    );
    let fc = ("f.cpp", "#include \"f.h\"\nint fv() { return 0; }\n");
    let x2 = "#pragma once\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct C { template \
              <class U> friend struct FT; private: int p = 3; };\nstruct K { int v; };\n}\n";
    let f2 = (
        "f.h",
        "#pragma once\n#include \"x.h\"\nnamespace legacy {\ntemplate <class U> struct FT { int get() \
               { return C<int>{}.p; } };\nusing F = $(FT|legacy::FT)<int>;\n}\n",
    );
    let m2 = "#include \"x.h\"\n#include \"f.h\"\nint main() { return $(legacy::FT)<int>{}.get() == 3 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_fr_tmpl",
        &[("x.h", x2), f2, fc, ("m.cpp", m2)],
        &["f.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_ft", "stay legacy::FT\n")],
        |pn, r| assert!(stays_every(r, "legacy::FT"), "{pn}: FT moves:\n{}", r.summary()),
    );
    let x3 = "#pragma once\nnamespace legacy {\ntemplate <class T> requires ([] { return true; }()) struct C { template \
              <class U> friend int ff(U); private: int p = 3; };\nstruct K { int v; };\n}\n";
    let f3 = (
        "f.h",
        "#pragma once\n#include \"x.h\"\nnamespace legacy {\ntemplate <class U> int ff(U) { return C<int>{}.p; }\n}\n",
    );
    let m3 = "#include \"x.h\"\n#include \"f.h\"\nint main() { return $(legacy::ff)(0) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr11_wj2_fr_fntmpl",
        &[("x.h", x3), f3, fc, ("m.cpp", m3)],
        &["f.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_ff", "stay legacy::ff\n")],
        |pn, r| assert!(stays_every(r, "legacy::ff"), "{pn}: ff moves:\n{}", r.summary()),
    );
}

/// WJ3: a friend function (or function template) first declared in a class TEMPLATE,
/// keyed or keyless, defined in another header: the friend has one disposition with the
/// class (the pattern's friend is its own entity, so the tie is made by name to the
/// namespace's functions). Before FR11 the keyed class template's `fz` and `C` split
/// under `stay legacy::C` / `stay legacy::fz`, and the keyless ones lost the friend.
#[test]
fn render_fr11_class_template_friend_functions() {
    let fc = ("f.cpp", "#include \"f.h\"\nint fv() { return 0; }\n");
    let mz = "#include \"x.h\"\n#include \"f.h\"\nint main() { return $(legacy::fz)() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let mf = "#include \"x.h\"\n#include \"f.h\"\nint main() { return $(legacy::ff)(0) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let pz = [("none", ""), P_K, ("stay_c", "stay legacy::C\n"), ("stay_fz", "stay legacy::fz\n")];
    let pf = [("none", ""), P_K, ("stay_c", "stay legacy::C\n"), ("stay_ff", "stay legacy::ff\n")];
    let pzk = [("none", ""), P_K, ("stay_fz", "stay legacy::fz\n")];
    let pfk = [("none", ""), P_K, ("stay_ff", "stay legacy::ff\n")];
    let together = |t: &str, pn: &str, r: &Done, f: &str| {
        assert_eq!(
            stays_either(r, "legacy::C"),
            stays_every(r, f),
            "{t} {pn}: C and {f} split:\n{}",
            r.summary()
        );
    };
    let rq = "requires ([] { return true; }()) ";
    // (keyed?, nested class?, function template?)
    for (keyed, nested, tmpl) in [
        (true, false, false),
        (true, false, true),
        (true, true, false),
        (false, false, false),
        (false, false, true),
        (false, true, false),
    ] {
        let t = format!(
            "fr11_wj3_{}{}{}",
            if keyed { "keyed" } else { "keyless" },
            if nested { "_nested" } else { "" },
            if tmpl { "_fntmpl" } else { "_fn" }
        );
        let decl = if tmpl { "template <class U> friend int ff(U);" } else { "friend int fz();" };
        let body = if nested {
            format!("struct N {{ {decl} private: int p = 3; }};")
        } else {
            format!("{decl} private: int p = 3;")
        };
        let x = format!(
            "#pragma once\nnamespace legacy {{\ntemplate <class T> {}struct C {{ {body} }};\nstruct K {{ int v; }};\n}}\n",
            if keyed { "" } else { rq }
        );
        let obj = format!(
            "{}<int>{}{{}}.p",
            if keyed { "$(C|legacy::C)" } else { "C" },
            if nested { "::N" } else { "" }
        );
        let def = if tmpl {
            format!("template <class U> int ff(U) {{ return {obj}; }}")
        } else {
            format!("inline int fz() {{ return {obj}; }}")
        };
        let f = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{def}\n}}\n");
        let (m, fname) = if tmpl { (mf, "legacy::ff") } else { (mz, "legacy::fz") };
        let pols: &[(&str, &str)] = match (keyed, tmpl) {
            (true, false) => &pz,
            (true, true) => &pf,
            (false, false) => &pzk,
            (false, true) => &pfk,
        };
        fr11_case(
            &t,
            &[("x.h", &x), ("f.h", &f), fc, ("m.cpp", m)],
            &["f.cpp", "m.cpp"],
            pols,
            |pn, r| {
                if keyed {
                    together(&t, pn, r, fname);
                } else {
                    assert!(stays_every(r, fname), "{t} {pn}: {fname} moves:\n{}", r.summary());
                }
            },
        );
    }
    // a friend function template of a plain (non-template) class: unchanged (WB4)
    let xp = "#pragma once\nnamespace legacy {\nstruct C { template <class U> friend int ff(U); private: int p = 3; };\n\
              struct K { int v; };\n}\n";
    let fp = (
        "f.h",
        "#pragma once\n#include \"x.h\"\nnamespace legacy {\ntemplate <class U> int ff(U) { return $(C|legacy::C){}.p; }\n}\n",
    );
    fr11_case(
        "fr11_wj3_plain_fntmpl",
        &[("x.h", xp), fp, fc, ("m.cpp", mf)],
        &["f.cpp", "m.cpp"],
        &pf,
        |pn, r| {
            together("plain", pn, r, "legacy::ff");
        },
    );
}

/// SF-J3 (FR9's regression): `body.inc`, included in the middle of `legacy::v2`'s body,
/// closes `v2`, declares `w` and opens `v3`. Members recorded at the include's span and
/// at the foreign opening's span overlap the opening's other spans; they are exempt from
/// the overlap check because a foreign opening splits its root's nesting, so no block of
/// the root is ever a wrap target (no runs below).
#[test]
fn render_fr11_include_closes_opens() {
    let x = "namespace legacy {\nstruct A { int v; };\nnamespace v2 {\nstruct Y { int v; };\n#include \"body.inc\"\n\
             struct Z { int v; };\n}\nstruct T { int v; };\n}\n";
    let a = format!(
        "#include \"x.h\"\nint f($(legacy::v2::Y) &y) {{ return y.v + $(legacy::w)(); }}\nint fa($(legacy::A) &a) \
         {{ return a.v; }}\nint fz($(legacy::v3::Z) &z) {{ return z.v; }}\nint ft($(legacy::T) &t) {{ return t.v; }}\n{MINE7}"
    );
    let files = [("body.inc", "}\nint w();\nnamespace v3 {\n"), ("x.h", x), ("a.cpp", &a)];
    for (t, pol) in [("none", ""), ("stay_a", "stay legacy::A\n"), ("stay_t", "stay legacy::T\n")] {
        let r = run(&format!("fr11_inc_close_open_{t}"), &files, &one("a.cpp"), pol);
        assert!(
            r.blocks("x.h").iter().all(|b| b.runs.is_empty()),
            "{t}: runs in x.h:\n{}",
            r.summary()
        );
        assert!(
            stays_either(&r, "legacy::A") && stays_either(&r, "legacy::T"),
            "{t}:\n{}",
            r.summary()
        );
    }
}

/// SF-J4: a using-enum declaration is a using-declaration of each enumerator (09 M6):
/// `legacy::b`, found only through `using enum E` in `legacy`, follows the
/// using-enum; once it moves, R2(a) may not keep the spelling, even when `E` stays: the
/// name is requalified fully (`legacy::E::b`). The kept spelling does not compile.
#[test]
fn render_fr11_using_enum_requalifies() {
    let x = "#pragma once\nnamespace legacy {\nenum class E { a, b = 3 };\nusing enum $(E|legacy::E);\ninline int g() \
             { return (int)$(b|~x.h:enum class:legacy::E::b); }\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return (int)$(legacy::b|~x.h:enum class:legacy::E::b) == 3 && \
             $(legacy::g)() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let d =
        "#include \"x.h\"\nint dv() { return (int)$(legacy::b|~x.h:enum class:legacy::E::b); }\n";
    let ps = [("none", ""), ("stay_e", "stay legacy::E\n"), ("stay_g", "stay legacy::g\n"), P_K];
    fr11_case(
        "fr11_uenum",
        &[("x.h", x), ("d.cpp", d), ("m.cpp", m)],
        &["d.cpp", "m.cpp"],
        &ps,
        |_, _| {},
    );
    // The spelling R2(a) would keep, `legacy::b`, under `stay legacy::E`: the using-enum
    // moved with `g`'s block, so the post image does not compile.
    let mk = "#include \"x.h\"\nint main() { return (int)$(legacy::b|=legacy::b) == 3 && $(legacy::g)() == 3 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let r = converge(
        "fr11_uenum_kept",
        &[("x.h", x), ("m.cpp", mk)],
        &one("m.cpp"),
        "stay legacy::E\n",
    );
    assert!(r.stays("legacy::E") && !r.stays("legacy::g"), "{}", r.summary());
    if let Some(cc) = compiler() {
        let dir = r.fx.tree.root().join("zz_post");
        for (rel, pre, marks) in &r.fx.sources {
            std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
            std::fs::write(dir.join(rel), render(&r, rel, pre, marks)).unwrap();
        }
        let (ok, _) = clang(&cc, &dir, "m.cpp", &[]);
        assert!(!ok, "the kept spelling `legacy::b` compiles:\n{}", r.summary());
    }
}

// ===================================================================================
// WP-175 fix round 12. The bug class: a tie that lands on an entity that is not a unit
// (so nothing is kept), or that keeps a user but not a declaration its spelling or
// lookup depends on (so the user's post image no longer compiles).

/// WK1: `rf` is found only by ADL through a closure type (`inline auto mk = [] {...};`,
/// `using L = decltype([] {...});`). The closure is no unit: the declaration owning its
/// lambda is tied to `rf` and stays with it. Before FR12 the tie landed on the closure,
/// recorded nothing, and `mk` (or `L`) moved: `rf(acme::mk)` found no `rf`.
#[test]
fn render_fr12_keyless_adl_through_closure() {
    let r = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let m = "#include \"r.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let var = "#pragma once\nnamespace legacy {\ninline auto mk = [] { return 0; };\nstruct K { int v; };\n}\n";
    let cvar = "#include \"r.h\"\nint caller() { return rf($(legacy::mk)); }\n";
    let alias = "#pragma once\nnamespace legacy {\nusing L = decltype([] { return 0; });\nstruct K { int v; };\n}\n";
    let calias = "#include \"r.h\"\nint caller() { return rf($(legacy::L){}); }\n";
    for (t, x, c, owner) in
        [("var", var, cvar, "legacy::mk"), ("alias", alias, calias, "legacy::L")]
    {
        fr11_case(
            &format!("fr12_wk1_{t}"),
            &[("x.h", x), ("r.h", &r), ("c.cpp", c), ("m.cpp", m)],
            &["c.cpp", "m.cpp"],
            &KL_POLS,
            |pn, d| assert!(stays_either(d, owner), "{t} {pn}: {owner} moves:\n{}", d.summary()),
        );
    }
}

/// Whether the unit of the namespace alias written in `rel` (the member whose span
/// holds `namespace <alias> =`) stays, in every observer that records it.
fn alias_stays(r: &Done, rel: &str) -> bool {
    let path = r.fx.path(rel);
    let pre = &r.fx.sources.iter().find(|(p, _, _)| p == rel).expect("file").1;
    let mut seen = false;
    for (i, _) in pre.match_indices("namespace ") {
        if !pre[i + 10..]
            .split_once('=')
            .is_some_and(|(a, _)| a.trim().chars().all(char::is_alphanumeric))
        {
            continue;
        }
        for obs in &r.fx.extracted {
            for (blob, _) in obs.blobs.values() {
                if blob.file != path {
                    continue;
                }
                let Some(pl) = blob.row(FACT_KIND_MEMBERS) else { continue };
                for op in MembersFact::from_bytes(pl).unwrap().openings {
                    for m in &op.members {
                        if m.lo <= i as u64 && (i as u64) < m.hi {
                            seen = true;
                            if !r.out.stay_set.contains(&m.key) {
                                return false;
                            }
                        }
                    }
                }
            }
        }
    }
    seen
}

/// WK2: a use of the keyless `rf` qualified by a namespace alias under `--from`
/// (`L::rf`, `I::rf`): the alias stays with `rf` as its user does. Before FR12 the user
/// was tied and stayed while the alias moved with its block: `L` named nothing. The
/// alias in another header beside a mover `P` (whose block then splits around it), and
/// the control: the alias in the keyless unit's own pinned opening.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_fr12_keyless_alias_qualifier() {
    let x = format!("#pragma once\nnamespace legacy {{\n{RF}}}\n");
    let y = "#pragma once\nnamespace legacy {\nstruct K { int v; };\ninline int mv() { return 0; }\n}\n";
    let m = "#include \"x.h\"\n#include \"y.h\"\nnamespace legacy { int caller(); int other(); }\nint main() { return \
             $(legacy::caller)() == 3 && $(legacy::other)() == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    // The caller stays, and so does the alias written in `rel` (a keyed unit with no
    // display name: found by its member span); the images link only when both do.
    let held = |rel: &'static str| {
        move |pn: &str, d: &Done| {
            assert!(stays_either(d, "legacy::caller"), "{pn}: the caller moves:\n{}", d.summary());
            assert!(alias_stays(d, rel), "{pn}: the alias in {rel} moves:\n{}", d.summary());
        }
    };
    // the alias in the caller's opening
    let c = "#include \"x.h\"\nnamespace legacy {\nnamespace L = ::legacy;\nint caller() { return L::rf(0); }\n\
             int other() { return 1; }\n}\n";
    fr11_case(
        "fr12_wk2_same_opening",
        &[("x.h", &x), ("y.h", y), ("c.cpp", c), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &[("none", "")],
        held("c.cpp"),
    );
    // the alias in another header, beside a mover
    let a = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace L = ::legacy;\nstruct P { int v = 1; };\n}\n";
    let ca = "#include \"a.h\"\n#include \"y.h\"\nnamespace legacy {\nint caller() { return L::rf(0); }\nint other() \
              { return $(P|legacy::P){}.v; }\n}\n";
    let ma = "#include \"a.h\"\n#include \"y.h\"\nnamespace legacy { int caller(); int other(); }\nint main() { return \
              $(legacy::caller)() == 3 && $(legacy::other)() == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr12_wk2_other_header",
        &[("x.h", &x), ("a.h", a), ("y.h", y), ("c.cpp", ca), ("m.cpp", ma)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_p", "stay legacy::P\n")],
        |pn, d| {
            assert!(stays_either(d, "legacy::caller"), "{pn}: the caller moves:\n{}", d.summary());
            assert!(alias_stays(d, "a.h"), "{pn}: L moves:\n{}", d.summary());
        },
    );
    // an alias of a nested namespace
    let xn = format!("#pragma once\nnamespace legacy {{\nnamespace in {{\n{RF}}}\n}}\n");
    let cn = "#include \"x.h\"\n#include \"y.h\"\nnamespace legacy {\nnamespace I = in;\nint caller() { return I::rf(0); }\n\
              int other() { return 1; }\n}\n";
    fr11_case(
        "fr12_wk2_nested",
        &[("x.h", &xn), ("y.h", y), ("c.cpp", cn), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &[("none", "")],
        held("c.cpp"),
    );
    // control (SF-K1, KM2): the alias in the keyless unit's own opening, used from
    // another `legacy` opening: the alias qualifier is relative, so the caller is tied
    let xc = format!("#pragma once\nnamespace legacy {{\n{RF}namespace L = ::legacy;\n}}\n");
    let cc = "#include \"x.h\"\n#include \"y.h\"\nnamespace legacy {\nint caller() { return L::rf(0); }\n\
              int other() { return 1; }\n}\n";
    fr11_case(
        "fr12_wk2_own_opening",
        &[("x.h", &xc), ("y.h", y), ("c.cpp", cc), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &[("none", "")],
        held("x.h"),
    );
    // the alias as the outer component of a longer qualifier: `L::in::rf`, `L` in another
    // header beside a mover
    let ao = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nnamespace L = ::legacy;\nstruct P { int v = 1; };\n}\n";
    let co = "#include \"a.h\"\n#include \"y.h\"\nnamespace legacy {\nint caller() { return L::in::rf(0); }\nint other() \
              { return $(P|legacy::P){}.v; }\n}\n";
    fr11_case(
        "fr12_wk2_outer_component",
        &[("x.h", &xn), ("a.h", ao), ("y.h", y), ("c.cpp", co), ("m.cpp", ma)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), ("stay_p", "stay legacy::P\n")],
        |pn, d| {
            assert!(stays_either(d, "legacy::caller"), "{pn}: the caller moves:\n{}", d.summary());
            assert!(alias_stays(d, "a.h"), "{pn}: L moves:\n{}", d.summary());
        },
    );
    // the alias in the middle of an absolute qualifier: `legacy::L::rf` (the holder is
    // not tied by the spelling; the alias still is)
    let cm = "#include \"x.h\"\n#include \"y.h\"\nnamespace legacy {\nnamespace L = ::legacy;\nint other() { return 1; }\n}\n\
              namespace legacy {\nint caller() { return legacy::L::rf(0); }\n}\n";
    fr11_case(
        "fr12_wk2_inner_component",
        &[("x.h", &x), ("y.h", y), ("c.cpp", cm), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &[("none", "")],
        |pn, d| {
            assert!(alias_stays(d, "c.cpp"), "{pn}: L moves:\n{}", d.summary());
        },
    );
}

/// WP-217 (audit row 2): ADL's partners are read from Kiln's associated set. `rf(A{})`
/// from file scope finds the keyless `rf` only by ADL, through `A`, which is in the
/// inline namespace `legacy::v1` and so brings `legacy` ([basic.lookup.argdep]/3). `A`
/// is tied to `rf`'s pin and stays. Before WP-217 the class-path prefix test did not see
/// `A` as bringing `rf`'s namespace and the extract failed `unit_unknown`; moved
/// alone, `acme::A` would not find `legacy::rf` and the post image would not compile.
#[test]
fn render_wp217_adl_partner_through_inline_namespace() {
    let x = rf_x(true, false);
    let a = "#pragma once\nnamespace legacy {\ninline namespace v1 { struct A { int v; }; }\n}\n";
    let c = "#include \"x.h\"\n#include \"a.h\"\nint caller() { return rf($(legacy::A){}); }\n";
    let m = "#include \"x.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "wp217_adl_inline",
        &[("x.h", &x), ("a.h", a), ("c.cpp", c), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K],
        |pn, d| assert!(stays_either(d, "legacy::A"), "{pn}: A moves:\n{}", d.summary()),
    );
}

/// WP-217 (audit row 2): a class in a namespace enclosing the keyless `rf`'s brings only
/// its own namespace, not `rf`'s: `X` is no partner of `legacy::d::rf` and moves, while
/// `Y` (in `rf`'s namespace) is tied and stays. The class-path prefix test before
/// WP-217 tied `X` too (an over-pin). The post image calls `rf(acme::X{},
/// legacy::d::Y{})`, which ADL still resolves through `Y`.
#[test]
fn render_wp217_adl_no_partner_from_enclosing_namespace() {
    let rf2 =
        "template <class T, class U> requires ([] { return true; }()) int rf(T, U) { return 3; }\n";
    let x = "#pragma once\nnamespace legacy {\nstruct X { int v; };\n}\n";
    let r = format!(
        "#pragma once\nnamespace legacy {{\nnamespace d {{\nstruct Y {{ int v; }};\n{rf2}}}\nstruct K {{ int v; }};\n}}\n"
    );
    let c = "#include \"x.h\"\n#include \"r.h\"\nint caller() { return rf($(legacy::X){}, legacy::d::Y{}); }\n";
    let m = "#include \"r.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "wp217_adl_enclosing",
        &[("x.h", x), ("r.h", &r), ("c.cpp", c), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &[("none", "")],
        |pn, d| {
            assert!(stays_either(d, "legacy::d::Y"), "{pn}: Y moves:\n{}", d.summary());
            assert!(!stays_either(d, "legacy::X"), "{pn}: X is pinned:\n{}", d.summary());
        },
    );
}

/// WP-217 fix round 1 (review SF-2, X4): ADL reaches the keyless `rf` through the
/// declaration lookup found, a using-declaration `using ::legacy::rf;` in the associated
/// namespace `other`, not through `rf`'s own namespace (which `Z` does not bring). The
/// set `{other}`/`{Z}` reaches `other`, `Z` is the partner, and the plan converges
/// under every policy, its pre and post images compiled, linked and run. Reach that
/// ignores `found` refuses the TU as `Unreached`.
#[test]
fn render_wp217_adl_using_declaration_in_associated_namespace() {
    let x = rf_x(true, false);
    let a = "#pragma once\nnamespace other { struct Z { int v; }; using ::legacy::rf; }\n";
    let c = "#include \"x.h\"\n#include \"a.h\"\nint caller() { return rf(other::Z{}); }\n";
    let m = "#include \"x.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "wp217_adl_usingdecl",
        &[("x.h", &x), ("a.h", a), ("c.cpp", c), ("m.cpp", m)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K],
        |_, _| {},
    );
}

/// Review N-3 (a known over-refusal, fails closed): with `using namespace legacy;` at
/// file scope, ordinary lookup finds `legacy::rf` through the directive and ADL finds
/// it through `other`'s using-declaration (`Both`). Neither the declaration ordinary
/// lookup found (`legacy::rf` itself) nor the entity is in a namespace of the set
/// `{other}`, so the use is `Unreached` and the extract refuses.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, c and m")]
fn render_wp217_n3_using_directive_and_declaration_refuses() {
    let x = rf_x(true, false);
    let a = "#pragma once\nnamespace other { struct Z { int v; }; using ::legacy::rf; }\nusing namespace legacy;\n";
    let c = "#include \"x.h\"\n#include \"a.h\"\nint caller() { return rf(other::Z{}); }\n";
    let m = "#include \"x.h\"\nint caller();\nint main() { return caller() == 3 && legacy::K{}.v == 0 ? 0 : 1; }\n";
    let e = fold_error(
        "wp217_n3",
        &[("x.h", &x), ("a.h", a), ("c.cpp", c), ("m.cpp", m)],
        &[("c.cpp", &[]), ("m.cpp", &[])],
        "",
    );
    assert!(
        e.starts_with(
            "extract: unit_unknown: legacy::rf under --from has no unit key and is found by \
             argument-dependent lookup while the recorded associated set holds neither"
        ),
        "{e}"
    );
}

/// SF-K1 (KM1, KM3, KM4) and SF-K2 (KM5): the holder ties re-check k's mutants showed
/// untested. KM1: an ordinary-plus-ADL call (`rf(dep::D{})` from `legacy`: ADL finds
/// nothing, ordinary lookup finds `rf`) ties its holder. KM3: a use in a lambda at
/// namespace scope ties the variable owning the lambda. KM4: a dependent `rf(t)`
/// instantiated in an observer, found by ADL through `K`: the instantiation's row ties
/// `K` and the template. KM5: the same template instantiated by no observer: only the
/// definition-time lookup's found row ties it.
#[test]
fn render_fr12_keyless_holder_rows() {
    let stays = |names: &'static [&'static str]| {
        move |pn: &str, d: &Done| {
            for n in names {
                assert!(stays_either(d, n), "{pn}: {n} moves:\n{}", d.summary());
            }
        }
    };
    // KM1: `A` is in an inline namespace inside `legacy`, so the call is ordinary-plus-ADL
    // (`Both`). The holder tie keeps `dcall`; WP-217: `A` brings `legacy` through `v1`
    // (Kiln's set holds `legacy`), so ADL's tie keeps `A` too (before WP-217 the
    // class-path prefix test did not reach `A`: SF-K3). (`rf(dep::D{})`, whose ADL finds
    // nothing, is recorded as unqualified.)
    let x = rf_x(true, false);
    let a1 = "#pragma once\nnamespace legacy {\ninline namespace v1 { struct A { int v; }; }\n}\n";
    let c1 = "#include \"x.h\"\n#include \"a.h\"\nnamespace legacy {\nint dcall() { return rf($(A|legacy::A){}); }\n\
              int other() { return 1; }\n}\n";
    let m1 = "#include \"x.h\"\nnamespace legacy { int dcall(); int other(); }\nint main() { return \
              $(legacy::dcall)() == 3 && $(legacy::other)() == 1 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr12_km1_both",
        &[("x.h", &x), ("a.h", a1), ("c.cpp", c1), ("m.cpp", m1)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_o", "stay legacy::other\n")],
        stays(&["legacy::dcall", "legacy::A"]),
    );
    // KM3
    let y3 = "#pragma once\n#include \"x.h\"\nnamespace legacy {\ninline auto v = [] { return rf(0); };\nint g();\n}\n";
    let d3 = "#include \"y.h\"\nnamespace legacy { int g() { return 0; } }\n";
    let m3 = "#include \"y.h\"\nint main() { return $(legacy::v)() == 3 && $(legacy::g)() == 0 && \
              $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr12_km3_lambda_var",
        &[("x.h", &x), ("y.h", y3), ("d.cpp", d3), ("m.cpp", m3)],
        &["d.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_g", "stay legacy::g\n")],
        stays(&["legacy::v"]),
    );
    // KM4: `call` is written before `rf`, so only the instantiation finds it
    let x4 = "#pragma once\nnamespace legacy {\nstruct K { int v; };\ntemplate <class T> int call(T t) { return rf(t); }\n}\n";
    let r4 = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let m4 = "#include \"r.h\"\nint main() { return $(legacy::call)($(legacy::K){}) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr12_km4_two_phase",
        &[("x.h", x4), ("r.h", &r4), ("m.cpp", m4)],
        &["m.cpp"],
        &[("none", ""), ("stay_call", "stay legacy::call\n")],
        stays(&["legacy::K", "legacy::call"]),
    );
    // KM5: no observer instantiates `tcall`
    let t5 = "#pragma once\n#include \"x.h\"\nnamespace legacy {\ntemplate <class T> int tcall(T t) { return rf(t); }\n\
              int g();\n}\n";
    let d5 = "#include \"t.h\"\nnamespace legacy { int g() { return 0; } }\n";
    let m5 = "#include \"t.h\"\nint main() { return $(legacy::g)() == 0 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr12_km5_uninstantiated",
        &[("x.h", &x), ("t.h", t5), ("d.cpp", d5), ("m.cpp", m5)],
        &["d.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_g", "stay legacy::g\n")],
        stays(&["legacy::tcall"]),
    );
    // SF-L2 (re-check l, mutant LM7): ordinary lookup (through a using-directive at file
    // scope, which ties nothing) and ADL (through `mk`'s closure type, in `rf`'s
    // namespace) both find `rf`: `RefLookup::Both`. The association row ties `mk` to `rf`
    // (recorded at `rf`'s span), so `mk` stays. The `_dep` variant shows the tie is not
    // redundant for the pinned callee: a dependency declares `acme::rf(F &)`, so `mk`
    // moved would make `rf(acme::mk)` ambiguous.
    let xb = "#pragma once\nnamespace legacy {\ninline auto mk = [] { return 0; };\nstruct K { int v; };\n}\n";
    let rb = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let cb =
        "#include \"r.h\"\nusing namespace legacy;\nint caller() { return rf($(legacy::mk)); }\n";
    let mb = "#include \"r.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let dep = "#pragma once\nnamespace acme {\ntemplate <class F> int rf(F &) { return 7; }\n}\n";
    let cbd = format!("#include \"dep/acme.h\"\n{cb}");
    let both = |pn: &str, d: &Done| {
        let s = d.summary();
        assert!(tied_at(d, "r.h", "legacy::rf", "legacy::mk"), "{pn}: mk not tied:\n{s}");
        assert!(stays_either(d, "legacy::mk"), "{pn}: mk moves:\n{s}");
    };
    fr11_case(
        "sfl2_both_closure",
        &[("x.h", xb), ("r.h", &rb), ("c.cpp", cb), ("m.cpp", mb)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K],
        both,
    );
    fr11_case(
        "sfl2_both_closure_dep",
        &[("x.h", xb), ("r.h", &rb), ("dep/acme.h", dep), ("c.cpp", &cbd), ("m.cpp", mb)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K],
        both,
    );
}

/// WK1 and WK2 fail closed when the declaration the tie needs is held by no unit: ADL
/// through a closure written in an explicit instantiation's declarator (a parameter of
/// no function), and a namespace alias declared in a `static_assert`'s lambda (owned by
/// the namespace's own text). Both pre images compile, link and run.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, b and the like")]
fn render_fr12_keyless_unheld_fails_closed() {
    let x = "#pragma once\nnamespace legacy {\nstruct K { int v; };\ntemplate <class T> int sp(T t) { return rf(t); }\n}\n";
    let r = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let y = "#include \"r.h\"\nnamespace legacy {\ntemplate int sp(decltype([] { return 0; }));\nstruct Q { int v = 2; };\n}\n\
             int yv() { return legacy::Q{}.v; }\n";
    let m = "#include \"r.h\"\nint yv();\nint main() { return yv() == 2 && legacy::K{}.v == 0 ? 0 : 1; }\n";
    let e = fold_error(
        "fr12_wk1_unheld",
        &[("x.h", x), ("r.h", &r), ("y.cpp", y), ("m.cpp", m)],
        &[("y.cpp", &[]), ("m.cpp", &[])],
        "",
    );
    assert!(
        e.starts_with(
            "extract: unit_unknown: legacy::rf under --from has no unit key and is found by \
             argument-dependent lookup through a closure type owned by no declaration"
        ),
        "{e}"
    );
    let rfc =
        "template <class T> requires ([] { return true; }()) constexpr int rf(T) { return 3; }\n";
    let x2 = format!("#pragma once\nnamespace legacy {{\n{rfc}struct K {{ int v; }};\n}}\n");
    let y2 = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nstatic_assert([] { namespace L = ::legacy; return \
              L::rf(0) == 3; }());\nstruct Q { int v = 2; };\n}\n";
    let m2 = "#include \"y.h\"\nint main() { return legacy::Q{}.v == 2 && legacy::K{}.v == 0 ? 0 : 1; }\n";
    let e = fold_error(
        "fr12_wk2_unheld",
        &[("x.h", &x2), ("y.h", y2), ("m.cpp", m2)],
        &one("m.cpp"),
        "",
    );
    assert!(
        e.starts_with(
            "extract: unit_unknown: a use of legacy::rf (under --from, no unit key) is qualified \
             by namespace alias L under --from, which no unit holds"
        ),
        "{e}"
    );
    if let Some(cc) = compiler() {
        let t = Tree::new(
            &common::work_root(),
            "fr12_unheld_pre",
            &[
                ("x.h", x.as_bytes()),
                ("r.h", r.as_bytes()),
                ("y.cpp", y.as_bytes()),
                ("m.cpp", m.as_bytes()),
                ("x2.h", x2.replace("x.h", "x2.h").as_bytes()),
                ("y2.h", y2.replace("x.h", "x2.h").as_bytes()),
                ("m2.cpp", m2.replace("y.h", "y2.h").as_bytes()),
            ],
        )
        .expect("create tree");
        for (srcs, exe) in [(&["y.cpp", "m.cpp"][..], "a.out"), (&["m2.cpp"][..], "b.out")] {
            let dir = t.root();
            let o = std::process::Command::new(&cc)
                .args(["-std=c++20", "-Wno-everything"])
                .arg(format!("-I{}", dir.display()))
                .args(srcs.iter().map(|m| dir.join(m)))
                .arg("-o")
                .arg(dir.join(exe))
                .output()
                .expect("run clang++");
            assert!(o.status.success(), "{exe}: {}", String::from_utf8_lossy(&o.stderr));
            let st = std::process::Command::new(dir.join(exe)).status().expect("run");
            assert!(st.success(), "{exe} exits {st}");
        }
    }
}

// ===================================================================================
// WP-175 follow-ups from re-check l (SF-L1, SF-L2, N-L3).

/// Whether some observer records the unit displayed as `partner` as a member at the span
/// of `rel`'s keyless unit named `unit` (its `unkeyed` entry): the WJ2 tie of `partner`
/// to the keyless unit (`spec/migrate.md` §4.4: a keyed partner is recorded at each span
/// of the keyless unit, whose root pin pins it; the fold joins the observers' rows).
fn tied_at(r: &Done, rel: &str, unit: &str, partner: &str) -> bool {
    let path = r.fx.path(rel);
    let key = key_either(r, partner);
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file != path {
                continue;
            }
            let Some(pl) = blob.row(FACT_KIND_MEMBERS) else { continue };
            for op in MembersFact::from_bytes(pl).unwrap().openings {
                for u in op.unkeyed.iter().filter(|u| u.name.starts_with(unit)) {
                    if op.members.iter().any(|m| (m.lo, m.hi) == (u.lo, u.hi) && m.key == key) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// x.h: the keyless `rf` (as `rf` writes it) and `K`; y.h: `unit` and `int g();`; d.cpp
/// defines `g`; m.cpp
/// checks that `use` is 3. Under `none`, `stay legacy::K` and `stay legacy::g`, both
/// observer orders, each image compiled, linked and run; then `check`.
fn rl_case(tag: &str, rf: &str, unit: &str, use_: &str, check: impl Fn(&str, &Done)) {
    let x = format!("#pragma once\nnamespace legacy {{\n{rf}struct K {{ int v; }};\n}}\n");
    let y = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{unit}int g();\n}}\n");
    let d = "#include \"y.h\"\nnamespace legacy { int g() { return 0; } }\n";
    let m = format!(
        "#include \"y.h\"\nint main() {{ return ({use_}) == 3 && $(legacy::g)() == 0 && \
         $(legacy::K){{}}.v == 0 ? 0 : 1; }}\n"
    );
    fr11_case(
        tag,
        &[("x.h", &x), ("y.h", &y), ("d.cpp", d), ("m.cpp", &m)],
        &["d.cpp", "m.cpp"],
        &[("none", ""), P_K, ("stay_g", "stay legacy::g\n")],
        check,
    );
}

/// SF-L1 (re-check l, mutant LM1): a closure-owner chain of three and four links, a
/// lambda in a default argument of a lambda's parameter, nested. The use of the keyless
/// `rf` is held by the variable owning the outermost lambda: it is tied to `rf` (recorded
/// at `rf`'s span) and stays, while `g` beside it moves unless pinned. A walk that stops
/// after two links ties a closure, which records nothing: `f3` moved and its post image
/// called an `rf` that `acme` does not declare.
#[test]
fn render_sfl1_closure_owner_chains() {
    let f3 = "inline auto f3 = [](int a = [](int b = [](int c = rf(0)) { return c; }()) \
              { return b; }()) { return a; };\n";
    let f4 = "inline auto f4 = [](int a = [](int b = [](int c = [](int d = rf(0)) { return d; }()) \
              { return c; }()) { return b; }()) { return a; };\n";
    for (n, unit) in [("f3", f3), ("f4", f4)] {
        let owner = format!("legacy::{n}");
        rl_case(&format!("sfl1_{n}"), RF, unit, &format!("$({owner})()"), |pn, r| {
            let s = r.summary();
            assert!(tied_at(r, "x.h", "legacy::rf", &owner), "{pn}: {owner} not tied:\n{s}");
            assert!(stays_either(r, &owner), "{pn}: {owner} moves:\n{s}");
            assert!(pn == "stay_g" || !stays_either(r, "legacy::g"), "{pn}: g held:\n{s}");
        });
    }
}

/// A keyless `rf` that is `constexpr`, for uses a constant expression evaluates.
const RFC: &str =
    "template <class T> requires ([] { return true; }()) constexpr int rf(T) { return 3; }\n";

/// N-L3 (re-check l): a lambda in a requires-expression whose body is at namespace scope:
/// a concept's (`requires { [] {...}; }`, the nested requirement that calls it, and a
/// requires-expression nested in a nested requirement) and a function template's
/// requires-clause. The walk looks past the `RequiresExprBody` to the concept or
/// template owning the lambda. Before, it stopped at the body, which has no key, and the
/// extract failed closed. A keyed concept is tied to the keyless `rf` (recorded at
/// `rf`'s span) and stays, and `g` beside it moves unless pinned (a use attributed to the
/// opening's text instead would pin `y.h`'s root). The function template is keyless
/// itself (a lambda in its requires-clause, so its use is not marked): `y.h` stays
/// whole. The plain form `requires (T t) { rf(t); }` is unchanged.
#[test]
fn render_nl3_requires_expression_lambda() {
    let cases = [
        (
            "concept_lambda",
            RF,
            "template <class T> concept Cn = requires { [] { return rf(T{}); }; };\n",
            "($(legacy::Cn)<int> ? 3 : 0)",
            Some("legacy::Cn"),
        ),
        (
            "concept_lambda_call",
            RFC,
            "template <class T> concept Cn = requires { requires [] { return rf(T{}) == 3; }(); };\n",
            "($(legacy::Cn)<int> ? 3 : 0)",
            Some("legacy::Cn"),
        ),
        (
            "concept_nested",
            RF,
            "template <class T> concept Cn = requires { requires requires { [] { return rf(T{}); }; }; };\n",
            "($(legacy::Cn)<int> ? 3 : 0)",
            Some("legacy::Cn"),
        ),
        (
            // SF-F1 (review of the follow-ups, mutants R2, R3): a requires-expression in
            // a lambda in a requires-expression (the walk past the outer body is longer)
            "nested_in_lambda",
            RFC,
            "template <class T> concept C1 = requires { requires [] { return requires { requires [] \
             { return rf(T{}) == 3; }(); }; }(); };\n",
            "($(legacy::C1)<int> ? 3 : 0)",
            Some("legacy::C1"),
        ),
        (
            // SF-F1 (R2): a lambda in a default argument of a lambda in a
            // requires-expression: the step is taken again after the owner hop
            "lambda_default_in_req",
            RFC,
            "template <class T> concept C2 = requires { requires [](int a = [] { return rf(T{}); }()) \
             { return a == 3; }(); };\n",
            "($(legacy::C2)<int> ? 3 : 0)",
            Some("legacy::C2"),
        ),
        (
            "fn_requires_clause",
            RF,
            "template <class T> requires requires { [] { return rf(T{}); }; } int ft(T) { return 3; }\n",
            "legacy::ft(0)",
            None,
        ),
        (
            "concept_plain",
            RF,
            "template <class T> concept Cn = requires (T t) { rf(t); };\n",
            "($(legacy::Cn)<int> ? 3 : 0)",
            Some("legacy::Cn"),
        ),
    ];
    for (t, rf, unit, use_, owner) in cases {
        rl_case(&format!("nl3_{t}"), rf, unit, use_, |pn, r| {
            let s = r.summary();
            let Some(owner) = owner else {
                assert!(all_stay(r, "y.h"), "{t} {pn}: y.h does not stay whole:\n{s}");
                return;
            };
            assert!(tied_at(r, "x.h", "legacy::rf", owner), "{t} {pn}: {owner} not tied:\n{s}");
            assert!(stays_either(r, owner), "{t} {pn}: {owner} moves:\n{s}");
            assert!(pn == "stay_g" || !stays_either(r, "legacy::g"), "{t} {pn}: g held:\n{s}");
        });
    }
    // The same step in `block_scope_ties` (MF-H1): a function declared at block scope in
    // a lambda in a concept's requires-expression is recorded at the concept's span (its
    // writer) and the two are on one side under every policy. Before, the writer was
    // the body, which has no key, and the extract failed closed. SF-F1 (review of the
    // follow-ups, mutants R3, R4): the lambda in a default argument of a lambda in the
    // requires-expression (the step after the owner hop), and a requires-expression in
    // a lambda in a requires-expression (a longer walk).
    let bss = [
        ("direct", "[] { int bx(); return bx(); };"),
        ("dfl", "requires [](int a = [] { int bx(); return 0; }()) { return a == 0; }();"),
        (
            "nested",
            "requires [] { return requires { requires [] { int bx(); return true; }(); }; }();",
        ),
    ];
    for (t, req) in bss {
        let xb = format!(
            "#pragma once\nnamespace legacy {{\ntemplate <class T> concept Cb = requires {{ {req} }};\n\
             struct K {{ int v; }};\n}}\n"
        );
        let mb = "#include \"x.h\"\nint main() { return $(legacy::Cb)<int> && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
        fr11_case(
            &format!("nl3_block_scope_{t}"),
            &[("x.h", &xb), ("m.cpp", mb)],
            &["m.cpp"],
            &[("none", ""), P_K, ("stay_cb", "stay legacy::Cb\n")],
            |pn, r| {
                let s = r.summary();
                assert!(
                    recorded_with(r, "x.h", "legacy::Cb", "legacy::bx"),
                    "{t} {pn}: no tie:\n{s}"
                );
                let cb = stays_either(r, "legacy::Cb");
                assert_eq!(cb, stays_either(r, "legacy::bx"), "{t} {pn}: Cb and bx split:\n{s}");
                // `bx` is declared only (S2): it stays, and holds `Cb` through the tie.
                assert!(cb, "{t} {pn}: Cb moves:\n{s}");
            },
        );
    }
}

/// Whether some observer records the unit displayed as `entity` as a member at a span of
/// `rel` where the unit displayed as `writer` is a member: MF-H1's tie of a block-scope
/// declaration to the unit whose text writes it (`spec/migrate.md` §2.2, kind 3).
fn recorded_with(r: &Done, rel: &str, writer: &str, entity: &str) -> bool {
    let path = r.fx.path(rel);
    let (wk, ek) = (key_either(r, writer), key_either(r, entity));
    r.fx.extracted.iter().any(|obs| {
        obs.blobs.values().any(|(blob, _)| {
            blob.file == path
                && blob.row(FACT_KIND_MEMBERS).is_some_and(|pl| {
                    MembersFact::from_bytes(pl).unwrap().openings.iter().any(|op| {
                        op.members.iter().any(|w| {
                            w.key == wk
                                && op
                                    .members
                                    .iter()
                                    .any(|e| e.key == ek && (e.lo, e.hi) == (w.lo, w.hi))
                        })
                    })
                })
        })
    })
}

/// The owners of a closure in other declaration parts (the follow-ups' variants of
/// N-L3, each under `none`, `stay legacy::K` and `stay legacy::g`, both orders): a
/// default template argument, a `noexcept` specifier, a `decltype` in a trailing return
/// type, a class template's default member initializer, a variable template's
/// initializer, an `explicit` specifier, and a requires-expression (body at namespace
/// scope) in a default template argument, a `noexcept` specifier and a variable
/// template's initializer. Each owner is keyed: it is tied to the keyless `rf` and
/// stays, and `g` beside it moves unless pinned. Then the shapes whose `y.h` stays
/// whole: a keyless owner (a deduction guide whose requires-clause holds a lambda,
/// directly or in a requires-expression, and a class template likewise; WJ1 ties the
/// guide's primary), and a `static_assert` (its text is the opening's, attributed by
/// position, N-L2), directly or through a requires-expression.
#[test]
fn render_nl3_owner_variants() {
    let tied = [
        (
            "dta",
            "template <class T, int N = [] { return rf(0); }()> int dta(T) { return N; }\n",
            "$(legacy::dta)(0)",
            "legacy::dta",
        ),
        (
            "noexcept",
            "inline int ne() noexcept([] { return rf(0) == 3; }()) { return 3; }\n",
            "$(legacy::ne)()",
            "legacy::ne",
        ),
        (
            "trailing_decltype",
            "inline auto dt() -> decltype([] { return rf(0); }()) { return 3; }\n",
            "$(legacy::dt)()",
            "legacy::dt",
        ),
        (
            "ct_nsdmi",
            "template <class T> struct Ns { int v = [] { return rf(T{}); }(); };\n",
            "$(legacy::Ns)<int>{}.v",
            "legacy::Ns",
        ),
        (
            "var_template",
            "template <class T> inline int vt = [] { return rf(T{}); }();\n",
            "$(legacy::vt)<int>",
            "legacy::vt",
        ),
        (
            "explicit",
            "struct Ex { explicit([] { return rf(0) == 0; }()) Ex(int) {} int v = 3; };\n",
            "$(legacy::Ex)(0).v",
            "legacy::Ex",
        ),
        (
            "dta_reqexpr",
            "template <class T, bool B = requires { [] { return rf(T{}); }; }> int db(T) { return B ? 3 : 0; }\n",
            "$(legacy::db)(0)",
            "legacy::db",
        ),
        (
            "noexcept_reqexpr",
            "template <class T> int nr(T) noexcept(requires { [] { return rf(T{}); }; }) { return 3; }\n",
            "$(legacy::nr)(0)",
            "legacy::nr",
        ),
        (
            "var_reqexpr",
            "template <class T> inline bool vr = requires { [] { return rf(T{}); }; };\n",
            "($(legacy::vr)<int> ? 3 : 0)",
            "legacy::vr",
        ),
    ];
    for (t, unit, use_, owner) in tied {
        rl_case(&format!("nl3v_{t}"), RFC, unit, use_, |pn, r| {
            let s = r.summary();
            assert!(tied_at(r, "x.h", "legacy::rf", owner), "{t} {pn}: {owner} not tied:\n{s}");
            assert!(stays_either(r, owner), "{t} {pn}: {owner} moves:\n{s}");
            assert!(pn == "stay_g" || !stays_either(r, "legacy::g"), "{t} {pn}: g held:\n{s}");
        });
    }
    let whole = [
        (
            "dguide_reqexpr",
            "template <class T> struct Dg { Dg(T) {} int v = 3; };\ntemplate <class T> requires requires { [] { return rf(T{}); }; } Dg(T) -> Dg<T>;\n",
            "$(legacy::Dg){0}.v",
        ),
        (
            "dguide_clause",
            "template <class T> struct Dg { Dg(T) {} int v = 3; };\ntemplate <class T> requires ([] { return rf(T{}) == 3; }()) Dg(T) -> Dg<T>;\n",
            "$(legacy::Dg){0}.v",
        ),
        (
            "ct_reqexpr",
            "template <class T> requires requires { [] { return rf(T{}); }; } struct Cr { int v = 3; };\n",
            "legacy::Cr<int>{}.v",
        ),
        ("static_assert", "static_assert([] { return rf(0) == 3; }());\n", "3"),
        ("sa_reqexpr", "static_assert(requires { [] { return rf(0); }; });\n", "3"),
    ];
    for (t, unit, use_) in whole {
        rl_case(&format!("nl3v_{t}"), RFC, unit, use_, |pn, r| {
            assert!(all_stay(r, "y.h"), "{t} {pn}: y.h does not stay whole:\n{}", r.summary());
        });
    }
}

// ===================================================================================
// WP-221: declarations that share the text of one macro invocation.

/// The member spans recorded for `rel`'s openings, with the keys at each.
fn spans_of(r: &Done, rel: &str) -> BTreeMap<(u64, u64), BTreeSet<Digest>> {
    let p = r.fx.path(rel);
    let mut m: BTreeMap<(u64, u64), BTreeSet<Digest>> = BTreeMap::new();
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file != p {
                continue;
            }
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                for op in MembersFact::from_bytes(pl).unwrap().openings {
                    for u in op.members {
                        m.entry((u.lo, u.hi)).or_default().insert(u.key);
                    }
                }
            }
        }
    }
    m
}

/// The byte range of the first occurrence of `needle` in `rel`'s pre image.
fn range_of(r: &Done, rel: &str, needle: &str) -> (u64, u64) {
    let src = &r.fx.sources.iter().find(|(f, _, _)| f == rel).expect("file").1;
    let lo = src.find(needle).unwrap_or_else(|| panic!("no `{needle}` in {rel}")) as u64;
    (lo, lo + needle.len() as u64)
}

/// `x.h` holding `x` in `namespace legacy`, observed by `m.cpp` returning `use ? 0 : 1`,
/// folded under no policy and under `stay N` for each of `stays`; the pre and post
/// images compile (clang 19, `-fsyntax-only`). `check` sees each result.
fn wp221_case(tag: &str, x: &str, use_: &str, stays: &[&str], check: impl Fn(&str, &Done)) {
    let xh = format!("namespace legacy {{\n{x}}}\n");
    let m = format!("#include \"x.h\"\nint main() {{ return {use_} ? 0 : 1; }}\n");
    let pols: Vec<(String, String)> = std::iter::once(("none".to_owned(), String::new()))
        .chain(
            stays.iter().map(|n| (format!("stay_{}", n.replace("::", "_")), format!("stay {n}\n"))),
        )
        .collect();
    for (pn, pol) in pols {
        let t = format!("wp221_{tag}_{pn}");
        let r = run(&t, &[("x.h", &xh), ("m.cpp", &m)], &one("m.cpp"), &pol);
        check(&pn, &r);
    }
}

/// Asserts that `whole` (a needle in `x.h`) is one member span holding each of `units`,
/// that no member span lies inside it or crosses it, and that the units have one
/// disposition.
fn one_text(pn: &str, r: &Done, whole: &str, units: &[&str]) {
    let s = r.summary();
    let (lo, hi) = range_of(r, "x.h", whole);
    let spans = spans_of(r, "x.h");
    let at = spans.get(&(lo, hi)).unwrap_or_else(|| {
        panic!("{pn}: `{whole}` ({lo}..{hi}) is no member span: {:?}\n{s}", spans.keys())
    });
    for u in units {
        assert!(at.contains(&key_either(r, u)), "{pn}: {u} is not at `{whole}`: {spans:?}\n{s}");
    }
    for &(a, b) in spans.keys() {
        assert!(
            (a, b) == (lo, hi) || b <= lo || hi <= a,
            "{pn}: member span {a}..{b} overlaps `{whole}` ({lo}..{hi})\n{s}"
        );
    }
    let first = stays_either(r, units[0]);
    for u in &units[1..] {
        assert_eq!(stays_either(r, u), first, "{pn}: {} and {u} split:\n{s}", units[0]);
    }
}

/// WP-221, LLVM's `FloatingPointMode.h` (`LLVM_DECLARE_ENUM_AS_BITMASK(FPClassTest,
/// fcPosInf);`): one invocation writes two explicit specialisations, the second ending
/// at the `;` after it, so their spans (the invocation's range, and from it to the `;`)
/// overlap: once `unit_unknown: overlapping_members` for every TU including the header
/// (65 of 75 in LLVM `lib/IR`). They are one text, recorded at the union, with one
/// disposition under every policy; the images compile.
#[test]
fn render_wp221_macro_writes_two_specialisations() {
    let x = "template <class T> struct IsB { static const bool v = false; };\n\
             template <class T> struct Big { static const int value = 0; };\n\
             #define DECLARE_BITMASK(E, L) template <> struct IsB<E> { static const bool v = true; }; \\\n\
             \x20 template <> struct Big<E> { static const int value = L; }\n\
             enum class E : unsigned { a = 1, b = 2 };\nDECLARE_BITMASK($(E|legacy::E), 2);\nstruct K { int v; };\n";
    let use_ = "$(legacy::IsB)<$(legacy::E)>::v && $(legacy::Big)<$(legacy::E)>::value == 2 \
                && $(legacy::K){}.v == 0";
    let stays = ["legacy::IsB", "legacy::Big", "legacy::E", "legacy::K"];
    wp221_case("spec", x, use_, &stays, |pn, r| {
        one_text(
            pn,
            r,
            "DECLARE_BITMASK(E, 2);",
            &["legacy::IsB<legacy::E>", "legacy::Big<legacy::E>"],
        );
    });
}

/// The `BitmaskEnum.h` model: `x.h`'s text with the using-declarations written by
/// `ENABLE_BITMASK_OPERATORS();` (`by_macro`) or directly, and an observer using the
/// operators by ADL on enumeration `F`. The reference `detail::any` is marked: in the
/// macro body it is a tier 2 reference, edited at the definition (`09` §9.2).
fn wp221_using_model(by_macro: bool) -> (String, &'static str) {
    let x = "namespace detail {\n\
             template <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n\
             template <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); }\n\
             template <class E> constexpr bool any(E e) { return unsigned(e) != 0; }\n}\n\
             #define ENABLE_BITMASK_OPERATORS() using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|; \\\n\
             \x20 using $(detail|~x.h:constexpr E operator&:legacy::detail)::operator&; \\\n\
             \x20 using $(detail::any|legacy::detail::any)\n\
             ENABLE_BITMASK_OPERATORS();\nenum class F : unsigned { x = 1, y = 2 };\nstruct K { int v; };\n";
    let x = if by_macro {
        x.to_owned()
    } else {
        x.replace(
            "ENABLE_BITMASK_OPERATORS();",
            "using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|; \
             using $(detail|~x.h:constexpr E operator&:legacy::detail)::operator&; \
             using $(detail::any|legacy::detail::any);",
        )
    };
    (x, "any(($(legacy::F)::x | $(legacy::F)::y) & $(legacy::F)::y) && $(legacy::K){}.v == 0")
}

/// WP-221, LLVM's `BitmaskEnum.h` (`LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();`): one
/// invocation writes several using-declarations, the last ending at the `;` after it.
/// No member span crosses the invocation's; the images compile (the observer uses the
/// operators by ADL). `stay legacy::F` is
/// [`render_wp221_adl_through_using_declaration_split`]'s.
#[test]
fn render_wp221_macro_writes_using_declarations() {
    let (x, use_) = wp221_using_model(true);
    let stays = ["legacy::K", "legacy::detail::any"];
    wp221_case("using", &x, use_, &stays, |pn, r| {
        let (lo, hi) = range_of(r, "x.h", "ENABLE_BITMASK_OPERATORS();");
        let spans = spans_of(r, "x.h");
        assert!(spans.contains_key(&(lo, hi)), "{pn}: {:?}\n{}", spans.keys(), r.summary());
        for &(a, b) in spans.keys() {
            assert!(
                (a, b) == (lo, hi) || b <= lo || hi <= a,
                "{pn}: member span {a}..{b} overlaps the invocation ({lo}..{hi})\n{}",
                r.summary()
            );
        }
    });
}

/// Found by WP-221 (not its doing; the same with no macro): under `stay legacy::F` the
/// using-declarations through which ADL on `F` finds `detail::operator|` move to `acme`
/// while `F` stays, so `x | y` in the observer finds no operator (a wrong image, which
/// the compile check catches). Keyed units found by ADL through a using-declaration in an
/// associated namespace are not tied to it. Kept as the finding's reproduction.
#[test]
fn render_wp221_adl_through_using_declaration_split() {
    for by_macro in [false, true] {
        let (x, use_) = wp221_using_model(by_macro);
        let tag = if by_macro { "adl_using_macro" } else { "adl_using_direct" };
        wp221_case(tag, &x, use_, &["legacy::F"], |_, _| {});
    }
}

/// WP-221, LLVM 19.1.7's `ADT/BitmaskEnum.h` and `ADT/FloatingPointMode.h` (`llvm`
/// written `legacy`; the macros verbatim but for `llvm::to_underlying` and
/// `NextPowerOf2`, written here): every TU including `FloatingPointMode.h` failed
/// `overlapping_members` at both invocations. Each invocation's units are one member
/// span, nothing crosses it, and the images of an observer using the bitmask operators
/// (`|`, `&=`, `~`, `any` by ADL) and `BitWidth` (on an enumeration whose enumerator list
/// holds `LLVM_MARK_AS_BITMASK_ENUM(B)`) compile. The body references
/// `::legacy::BitmaskEnumDetail` are tier 2 (`09` §9.2), marked.
#[test]
fn render_wp221_llvm_bitmask_model() {
    wp221_llvm_bitmask("none", "");
}

/// [`render_wp221_adl_through_using_declaration_split`]'s finding in LLVM's own shape:
/// under `stay legacy::FPClassTest` the using-declarations that
/// `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` writes move to `acme` while `FPClassTest`
/// stays, so ADL on `FPClassTest` no longer finds `any` or the operators (`fcNan | fcInf`
/// becomes the built-in `|` on `unsigned`). WP-221 makes this TU extract (it refused
/// `overlapping_members` before), so the finding now reaches LLVM.
#[test]
fn render_wp221_llvm_bitmask_stay_enum_adl_split() {
    wp221_llvm_bitmask("stay_fpclasstest", "stay legacy::FPClassTest\n");
}

fn wp221_llvm_bitmask(pn: &str, pol: &str) {
    let detail =
        |op: &str| format!("$(::legacy::BitmaskEnumDetail|~bm.h:{op}:legacy::BitmaskEnumDetail)");
    let mut enable = String::new();
    for (n, needle) in [
        ("operator~", "constexpr E operator~"),
        ("operator|", "constexpr E operator|"),
        ("operator&", "constexpr E operator&"),
        ("operator^", "constexpr E operator^"),
        ("operator|=", "E &operator|="),
        ("operator&=", "E &operator&="),
        ("operator^=", "E &operator^="),
    ] {
        let _ = writeln!(
            enable,
            "  using {}::{n};                                  \\",
            detail(needle)
        );
    }
    let bm = format!(
        "#include <cstdint>\n#include <type_traits>\n\
         #define LLVM_MARK_AS_BITMASK_ENUM(LargestValue)                                \\\n\
         \x20 LLVM_BITMASK_LARGEST_ENUMERATOR = LargestValue\n\
         #define LLVM_DECLARE_ENUM_AS_BITMASK(Enum, LargestValue)                       \\\n\
         \x20 template <> struct is_bitmask_enum<Enum> : std::true_type {{}};                \\\n\
         \x20 template <> struct largest_bitmask_enum_bit<Enum> {{                          \\\n\
         \x20   static constexpr std::underlying_type_t<Enum> value = LargestValue;        \\\n\
         \x20 }}\n\
         #define LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()                               \\\n\
         {enable}\
         \x20 /* Force a semicolon at the end of this macro. */                            \\\n\
         \x20 using {any}::any\n\
         namespace legacy {{\n\
         template <typename E, typename Enable = void>\n\
         struct is_bitmask_enum : std::false_type {{}};\n\
         template <typename E>\n\
         struct is_bitmask_enum<\n    E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>>\n\
         \x20   : std::true_type {{}};\n\
         template <typename E, typename Enable = void> struct largest_bitmask_enum_bit;\n\
         template <typename E>\n\
         struct largest_bitmask_enum_bit<\n    E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>> {{\n\
         \x20 using UnderlyingTy = std::underlying_type_t<E>;\n\
         \x20 static constexpr UnderlyingTy value =\n\
         \x20     static_cast<UnderlyingTy>(E::LLVM_BITMASK_LARGEST_ENUMERATOR);\n}};\n\
         constexpr std::uint64_t NextPowerOf2(std::uint64_t A) {{\n\
         \x20 A |= (A >> 1); A |= (A >> 2); A |= (A >> 4); A |= (A >> 8); A |= (A >> 16); A |= (A >> 32);\n\
         \x20 return A + 1;\n}}\n\
         namespace BitmaskEnumDetail {{\n\
         template <typename E> constexpr std::underlying_type_t<E> Mask() {{\n\
         \x20 return NextPowerOf2($(largest_bitmask_enum_bit|legacy::largest_bitmask_enum_bit)<E>::value) - 1;\n}}\n\
         template <typename E> constexpr std::underlying_type_t<E> Underlying(E Val) {{\n\
         \x20 return static_cast<std::underlying_type_t<E>>(Val);\n}}\n\
         constexpr unsigned bitWidth(uint64_t Value) {{\n\
         \x20 return Value ? 1 + bitWidth(Value >> 1) : 0;\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         constexpr bool any(E Val) {{\n  return Val != static_cast<E>(0);\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         constexpr E operator~(E Val) {{\n  return static_cast<E>(~Underlying(Val) & Mask<E>());\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         constexpr E operator|(E LHS, E RHS) {{\n  return static_cast<E>(Underlying(LHS) | Underlying(RHS));\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         constexpr E operator&(E LHS, E RHS) {{\n  return static_cast<E>(Underlying(LHS) & Underlying(RHS));\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         constexpr E operator^(E LHS, E RHS) {{\n  return static_cast<E>(Underlying(LHS) ^ Underlying(RHS));\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         E &operator|=(E &LHS, E RHS) {{\n  LHS = LHS | RHS;\n  return LHS;\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         E &operator&=(E &LHS, E RHS) {{\n  LHS = LHS & RHS;\n  return LHS;\n}}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         E &operator^=(E &LHS, E RHS) {{\n  LHS = LHS ^ RHS;\n  return LHS;\n}}\n\
         }} // namespace BitmaskEnumDetail\n\n\
         LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         constexpr unsigned BitWidth = BitmaskEnumDetail::bitWidth(\n\
         \x20   uint64_t{{static_cast<std::underlying_type_t<E>>(E::LLVM_BITMASK_LARGEST_ENUMERATOR)}});\n\
         }} // namespace llvm\n",
        any = detail("constexpr bool any"),
    );
    let fp = "#include \"bm.h\"\nnamespace legacy {\nenum FPClassTest : unsigned {\n  fcNone = 0,\n\n\
              \x20 fcSNan = 0x0001,\n  fcQNan = 0x0002,\n  fcNegInf = 0x0004,\n  fcNegNormal = 0x0008,\n\
              \x20 fcNegSubnormal = 0x0010,\n  fcNegZero = 0x0020,\n  fcPosZero = 0x0040,\n\
              \x20 fcPosSubnormal = 0x0080,\n  fcPosNormal = 0x0100,\n  fcPosInf = 0x0200,\n\n\
              \x20 fcNan = fcSNan | fcQNan,\n  fcInf = fcPosInf | fcNegInf,\n\
              \x20 fcNormal = fcPosNormal | fcNegNormal,\n  fcSubnormal = fcPosSubnormal | fcNegSubnormal,\n\
              \x20 fcZero = fcPosZero | fcNegZero,\n  fcPosFinite = fcPosNormal | fcPosSubnormal | fcPosZero,\n\
              \x20 fcNegFinite = fcNegNormal | fcNegSubnormal | fcNegZero,\n  fcFinite = fcPosFinite | fcNegFinite,\n\
              \x20 fcPositive = fcPosFinite | fcPosInf,\n  fcNegative = fcNegFinite | fcNegInf,\n\n\
              \x20 fcAllFlags = fcNan | fcInf | fcFinite,\n};\n\n\
              LLVM_DECLARE_ENUM_AS_BITMASK($(FPClassTest|legacy::FPClassTest), /* LargestValue */ $(fcPosInf|~fp.h:fcPosInf =:legacy::fcPosInf));\n\n\
              $(FPClassTest|legacy::FPClassTest) fneg($(FPClassTest|legacy::FPClassTest) Mask);\n$(FPClassTest|legacy::FPClassTest) inverse_fabs($(FPClassTest|legacy::FPClassTest) Mask);\n\
              enum class Flags : unsigned { A = 1, B = 2, LLVM_MARK_AS_BITMASK_ENUM(B) };\n}\n";
    let m = "#include \"fp.h\"\nint main() {\n\
             \x20 auto t = $(legacy::fcNan|~fp.h:fcNan =:legacy::fcNan) | $(legacy::fcInf|~fp.h:fcInf =:legacy::fcInf);\n\
             \x20 t &= ~$(legacy::fcSNan|~fp.h:fcSNan =:legacy::fcSNan);\n\
             \x20 static_assert($(legacy::BitWidth)<$(legacy::Flags)> == 2);\n\
             \x20 auto f = $(legacy::Flags)::A | $(legacy::Flags)::B;\n\
             \x20 return any(t) && any(f) && $(legacy::fneg)(t) == t ? 0 : 1;\n}\n";
    {
        let tag = format!("wp221_llvm_bitmask_{pn}");
        let r = run(&tag, &[("bm.h", &bm), ("fp.h", fp), ("m.cpp", m)], &one("m.cpp"), pol);
        let s = r.summary();
        for (rel, whole) in [
            ("bm.h", "LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();"),
            ("fp.h", "LLVM_DECLARE_ENUM_AS_BITMASK(FPClassTest, /* LargestValue */ fcPosInf);"),
        ] {
            let (lo, hi) = range_of(&r, rel, whole);
            let spans = spans_of(&r, rel);
            assert!(spans.contains_key(&(lo, hi)), "{tag} {rel}: {:?}\n{s}", spans.keys());
            for &(a, b) in spans.keys() {
                assert!((a, b) == (lo, hi) || b <= lo || hi <= a, "{tag} {rel}: {a}..{b}\n{s}");
            }
        }
        // `fneg` is declared only (S2): it stays under every policy.
        assert!(stays_either(&r, "legacy::fneg"), "{tag}:\n{s}");
        assert_eq!(stays_either(&r, "legacy::FPClassTest"), pn != "none", "{tag}:\n{s}");
    }
}

/// WP-221, libc++ 19's `__memory/pointer_traits.h:43` (`_LIBCPP_CLASS_TRAITS_HAS_XXX(
/// __has_pointer, pointer);`, the 194 re-check: every libc++ TU including it refused
/// `overlapping_members` at 1614..1666 and 1614..1667): one invocation writes a class
/// template and its own partial specialisation, the specialisation ending at the `;`
/// after it; two invocations in a row. Each invocation is one member span holding its
/// template; the images compile under every policy, with the namespace written plainly
/// and by an owned macro (`_LIBCPP_BEGIN_NAMESPACE_STD`). The body's `false_type`,
/// `true_type` and `void_t` are tier 2 references (`09` §9.2), marked.
#[test]
fn render_wp221_libcxx_class_traits_has_xxx() {
    let body = "struct false_type { static const bool value = false; };\n\
                struct true_type { static const bool value = true; };\n\
                template <class...> using void_t = void;\n\
                // clang-format off\n\
                #define CLASS_TRAITS_HAS_XXX(NAME, PROPERTY) \\\n\
                \x20 template <class _Tp, class = void> \\\n\
                \x20 struct NAME : $(false_type|legacy::false_type) {}; \\\n\
                \x20 template <class _Tp> \\\n\
                \x20 struct NAME<_Tp, $(void_t|legacy::void_t)<typename _Tp::PROPERTY> > : $(true_type|legacy::true_type) {}\n\
                // clang-format on\n\n\
                CLASS_TRAITS_HAS_XXX(has_pointer, pointer);\n\
                CLASS_TRAITS_HAS_XXX(has_element_type, element_type);\n\
                struct P { using element_type = int; };\nstruct K { int v; };\n";
    let use_ = "!$(legacy::has_pointer)<$(legacy::K)>::value && \
                $(legacy::has_element_type)<$(legacy::P)>::value";
    let stays = [
        "legacy::has_pointer",
        "legacy::has_element_type",
        "legacy::false_type",
        "legacy::void_t",
        "legacy::K",
    ];
    let check = |pn: &str, r: &Done| {
        one_text(pn, r, "CLASS_TRAITS_HAS_XXX(has_pointer, pointer);", &["legacy::has_pointer"]);
        one_text(
            pn,
            r,
            "CLASS_TRAITS_HAS_XXX(has_element_type, element_type);",
            &["legacy::has_element_type"],
        );
    };
    wp221_case("libcxx_has_xxx", body, use_, &stays, check);
    // The namespace opened and closed by an owned macro: its name is renamed at the
    // definition when the block moves (`09` §9.3 row 1), marked by `K`'s side.
    let m = format!("#include \"x.h\"\nint main() {{ return {use_} ? 0 : 1; }}\n");
    let xh = format!(
        "#define BEGIN_NS namespace $(legacy|~x.h:struct K:legacy) {{\n#define END_NS }}\n\
         BEGIN_NS\n{body}END_NS\n"
    );
    for (pn, pol) in [("none", ""), ("stay_k", "stay legacy::K\n")] {
        let t = format!("wp221_libcxx_has_xxx_macro_ns_{pn}");
        let r = run(&t, &[("x.h", &xh), ("m.cpp", &m)], &one("m.cpp"), pol);
        check(pn, &r);
    }
}

/// WP-221 variants (the brief's list): each relocates under no policy and under each
/// `stay`, and the images compile. The shapes whose units share a macro invocation are
/// recorded at one span with one disposition (`one_text`).
#[test]
fn render_wp221_variants() {
    let k = "struct K { int v; };\n";
    // An enumeration with a fixed underlying type and a macro in its enumerator list.
    wp221_case(
        "enum_macro_enumerator",
        &format!(
            "#define LAST(x) LARGEST = x\nenum class E : unsigned {{ a = 1, b = 2, LAST(b) }};\n{k}"
        ),
        "$(legacy::E)::LARGEST == $(legacy::E)::b && $(legacy::K){}.v == 0",
        &["legacy::E", "legacy::K"],
        |_, _| {},
    );
    // A class and a variable in one declaration, and a class whose `;` is on its own line.
    wp221_case(
        "struct_var",
        &format!("struct S {{ int v; }} s;\n{k}"),
        "$(legacy::s).v == 0 && $(legacy::S){}.v == 0 && $(legacy::K){}.v == 0",
        &["legacy::S", "legacy::s", "legacy::K"],
        |pn, r| assert_eq!(stays_either(r, "legacy::S"), stays_either(r, "legacy::s"), "{pn}"),
    );
    wp221_case(
        "struct_semi_line",
        &format!("struct S {{ int v; }}\n;\n{k}"),
        "$(legacy::S){}.v == 0 && $(legacy::K){}.v == 0",
        &["legacy::S", "legacy::K"],
        |_, _| {},
    );
    // `typedef enum {...} E;`.
    wp221_case(
        "typedef_enum",
        &format!("typedef enum {{ ea = 1 }} E;\n{k}"),
        "$(legacy::E)(1) == 1 && $(legacy::K){}.v == 0",
        &["legacy::E", "legacy::K"],
        |_, _| {},
    );
    // Members written out of their class at namespace scope: definitions, explicit
    // instantiations and an explicit specialisation (Kiln's context for an explicit
    // instantiation of a member is its class: no `member_outside_its_declaration`).
    wp221_case(
        "out_of_line_members",
        &format!(
            "template <class T> struct R {{ static int h; static int get(); }};\n\
             template <class T> int R<T>::h = 1;\n\
             template <class T> int R<T>::get() {{ return h; }}\n\
             template int R<int>::h;\ntemplate int R<int>::get();\n\
             template <> int R<char>::h = 2;\n\
             struct S {{ static int x; int f(); }};\nint S::x = 3;\ninline int S::f() {{ return x; }}\n{k}"
        ),
        "$(legacy::R)<int>::get() == 1 && $(legacy::R)<char>::h == 2 && $(legacy::S)::x == 3 \
         && $(legacy::S){}.f() == 3 && $(legacy::K){}.v == 0",
        &["legacy::R", "legacy::S", "legacy::K"],
        |_, _| {},
    );
    // A declaration ended by a macro expanding to `;`.
    wp221_case(
        "macro_semi",
        &format!("#define SEMI ;\ninline int a = 1 SEMI\n{k}"),
        "$(legacy::a) == 1 && $(legacy::K){}.v == 0",
        &["legacy::a", "legacy::K"],
        |_, _| {},
    );
    // A declaration followed by a macro expanding to its `;` and another declaration,
    // whose `;` follows the invocation: the two share the invocation's text.
    wp221_case(
        "macro_more",
        &format!("#define MORE ; inline int b = 2\ninline int a = 1 MORE;\n{k}"),
        "$(legacy::a) == 1 && $(legacy::b) == 2 && $(legacy::K){}.v == 0",
        &["legacy::a", "legacy::b", "legacy::K"],
        |pn, r| one_text(pn, r, "inline int a = 1 MORE;", &["legacy::a", "legacy::b"]),
    );
    // Two declarations on one line: a wrap may land between them.
    wp221_case(
        "two_on_line",
        &format!("inline int a = 1; inline int b = 2;\n{k}"),
        "$(legacy::a) == 1 && $(legacy::b) == 2 && $(legacy::K){}.v == 0",
        &["legacy::a", "legacy::b", "legacy::K"],
        |pn, r| {
            if pn == "stay_legacy_a" {
                assert!(!stays_either(r, "legacy::b"), "{pn}:\n{}", r.summary());
            }
        },
    );
    // Two invocations joined by one declaration (`S` opens in `OPEN` and closes in
    // `CLOSE`): `a`, `S` and `b` are one text, transitively.
    wp221_case(
        "macro_chain",
        &format!(
            "#define OPEN inline int a = 1; struct S {{\n#define CLOSE }} ; inline int b = 2\n\
             OPEN int v; CLOSE;\n{k}"
        ),
        "$(legacy::a) == 1 && $(legacy::b) == 2 && $(legacy::S){}.v == 0 && $(legacy::K){}.v == 0",
        &["legacy::a", "legacy::S", "legacy::b", "legacy::K"],
        |pn, r| {
            one_text(pn, r, "OPEN int v; CLOSE;", &["legacy::a", "legacy::S", "legacy::b"]);
        },
    );
    // A macro writing a whole declaration and the head of the next, which the file
    // finishes.
    wp221_case(
        "macro_head",
        &format!(
            "#define HEAD inline int a = 1; template <class T>\nHEAD struct T1 {{ int v = 3; }};\n{k}"
        ),
        "$(legacy::a) == 1 && $(legacy::T1)<int>{}.v == 3 && $(legacy::K){}.v == 0",
        &["legacy::a", "legacy::T1", "legacy::K"],
        |pn, r| one_text(pn, r, "HEAD struct T1 { int v = 3; };", &["legacy::a", "legacy::T1"]),
    );
}

/// WP-221 fix round 1 (its review's finding 2, `zz_review221_q1_args`): a declaration
/// spelled in a macro's arguments has the argument spelling as its member span (Kiln's
/// `editable_file_range`), not the invocation; two such declarations of one invocation
/// are one group at the union of their spellings, which holds neither `PAIR(` nor its
/// `)`. One text, one disposition, and the images compile under every policy; a
/// declaration ending past the invocation (`ID(...) { int u; };`) is the same.
#[test]
fn render_wp221_argument_spelled_spans() {
    wp221_case(
        "args_pair",
        "#define PAIR(a, b) a b\nstruct J { int j; };\nPAIR(struct A { int v; };, struct B { int w; };)\nstruct K { int k; };\n",
        "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::B){}.w == 0 && $(legacy::K){}.k == 0",
        &["legacy::J", "legacy::A", "legacy::B", "legacy::K"],
        |pn, r| {
            one_text(
                pn,
                r,
                "struct A { int v; };, struct B { int w; };",
                &["legacy::A", "legacy::B"],
            );
            if pn == "stay_legacy_A" {
                assert!(!stays_either(r, "legacy::K"), "{pn}: K over-stays\n{}", r.summary());
            }
        },
    );
    wp221_case(
        "args_id",
        "#define ID(x) x\nstruct J { int j; };\nID(struct A { int v; }; struct C) { int u; };\nstruct K { int k; };\n",
        "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::C){}.u == 0 && $(legacy::K){}.k == 0",
        &["legacy::J", "legacy::A", "legacy::C", "legacy::K"],
        |pn, r| {
            let s = r.summary();
            assert_eq!(stays_either(r, "legacy::A"), stays_either(r, "legacy::C"), "{pn}:\n{s}");
        },
    );
}

/// WP-228 (WP-221 fix round 1, finding 3): a macro writes a using-directive naming a
/// sibling namespace together with a class. `macro_using_ties` ties the macro-written
/// directive to every keyed unit lexically declared in `inner` before it (`inner::I`), so
/// `M(A);`'s shared span holds both `legacy::A` and `legacy::inner::I`. Under
/// `stay legacy::A` or `stay legacy::inner::I` (or `stay legacy::inner::*`), `MacroBody`
/// pins the other end and both stay in `legacy` while `J` and `K` still move; under no
/// policy or `stay legacy::J` / `stay legacy::K`, both move cleanly to `acme`. Every
/// image compiles with clang 19.
#[test]
fn render_wp221_macro_written_using_directive_keeps_its_namespace() {
    let x = "namespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
             #define M(n) using namespace inner; struct n { int v; }\nM(A);\nstruct K { int k; };\n";
    let use_ = "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner::I){}.i == 0";
    wp221_case(
        "udir_inner",
        x,
        use_,
        &["legacy::J", "legacy::A", "legacy::K", "legacy::inner::I"],
        |pn, r| {
            let s = r.summary();
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::I"]);
            match pn {
                "stay_legacy_A" | "stay_legacy_inner_I" => {
                    assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{pn}:\n{s}");
                    assert!(stays_either(r, "legacy::A"), "{pn}:\n{s}");
                    assert!(stays_either(r, "legacy::inner::I"), "{pn}:\n{s}");
                    assert!(!stays_either(r, "legacy::J"), "{pn}: J over-stays\n{s}");
                    assert!(!stays_either(r, "legacy::K"), "{pn}: K over-stays\n{s}");
                }
                _ => {
                    assert!(!r.refused_any(0, "x.h"), "{pn}:\n{s}");
                    assert!(!stays_either(r, "legacy::A"), "{pn}:\n{s}");
                    assert!(!stays_either(r, "legacy::inner::I"), "{pn}:\n{s}");
                }
            }
        },
    );
}

/// WP-228 controls: (1) the same using-directive without a macro has no macro tie, so
/// under `stay legacy::A` only `A` stays while `inner::I`, `J` and `K` move; (2) a
/// macro-written using-directive naming an external namespace `::ext` ties nothing, so
/// under `stay legacy::A` only `A` stays with zero refusals.
#[test]
fn render_wp228_controls() {
    let x_plain = "namespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
                   using namespace inner;\nstruct A { int v; };\nstruct K { int k; };\n";
    let use_plain = "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                     && $(legacy::inner::I){}.i == 0";
    wp221_case(
        "wp228_ctrl_plain",
        x_plain,
        use_plain,
        &["legacy::J", "legacy::A", "legacy::K"],
        |pn, r| {
            let s = r.summary();
            assert!(!r.refused_any(0, "x.h"), "{pn}:\n{s}");
            assert!(!stays_either(r, "legacy::inner::I"), "{pn}: inner::I over-stays\n{s}");
            assert_eq!(stays_either(r, "legacy::A"), pn == "stay_legacy_A", "{pn}:\n{s}");
        },
    );

    let x_ext = "namespace ext { struct E { int e; }; }\nnamespace legacy {\n\
                 struct J { int j; };\n\
                 #define M(n) using namespace ::ext; struct n { int v; }\nM(A);\n\
                 struct K { int k; };\n}\n";
    let m_ext = "#include \"x.h\"\nint main() { return $(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 \
                 && $(legacy::K){}.k == 0 && ext::E{}.e == 0 ? 0 : 1; }\n";
    for (pn, pol) in [
        ("none", ""),
        ("stay_J", "stay legacy::J\n"),
        ("stay_A", "stay legacy::A\n"),
        ("stay_K", "stay legacy::K\n"),
    ] {
        let t = format!("wp228_ctrl_ext_{pn}");
        let r = run(&t, &[("x.h", x_ext), ("m.cpp", m_ext)], &one("m.cpp"), pol);
        let s = r.summary();
        assert!(!r.refused_any(0, "x.h"), "{pn}:\n{s}");
        assert_eq!(stays_either(&r, "legacy::A"), pn == "stay_A", "{pn}:\n{s}");
        assert_eq!(stays_either(&r, "legacy::J"), pn == "stay_J", "{pn}:\n{s}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{s}");
    }
}

/// WP-228 variant 1: a macro-written using-declaration of a type (`using inner::I;`)
/// sharing its span with a class (`struct n { I x; }`). Relative qualifier ties the
/// macro-written using-declaration to `inner::I`, so `A` and `inner::I` share one
/// disposition under every policy (including `stay legacy::inner::*`). Controls: external
/// `using ::ext::T;` ties nothing; globally-qualified `using ::legacy::inner::I;` ties
/// nothing (preserving WP-227's `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` contract).
#[test]
fn render_wp228_macro_using_declaration_of_type() {
    let x = "namespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
             #define M(n) using inner::I; struct n { I x; }\nM(A);\nstruct K { int k; };\n";
    let use_ = "$(legacy::J){}.j == 0 && $(legacy::A){}.x.i == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner::I){}.i == 0";
    let xh = format!("namespace legacy {{\n{x}}}\n");
    let m = format!("#include \"x.h\"\nint main() {{ return {use_} ? 0 : 1; }}\n");
    for (pn, pol) in [
        ("none", ""),
        ("stay_J", "stay legacy::J\n"),
        ("stay_A", "stay legacy::A\n"),
        ("stay_K", "stay legacy::K\n"),
        ("stay_I", "stay legacy::inner::I\n"),
        ("stay_inner_star", "stay legacy::inner::*\n"),
    ] {
        let tag = format!("wp228_using_type_{pn}");
        let r = run(&tag, &[("x.h", &xh), ("m.cpp", &m)], &one("m.cpp"), pol);
        let sum = r.summary();
        one_text(pn, &r, "M(A);", &["legacy::A", "legacy::inner::I"]);
        let coupled = matches!(pn, "stay_A" | "stay_I" | "stay_inner_star");
        assert_eq!(stays_either(&r, "legacy::A"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::inner::I"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::J"), pn == "stay_J", "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{sum}");
    }

    // Control: external `using ::ext::T;` ties nothing outside the macro span.
    let x_ext = "namespace ext { struct T { int t; }; }\nnamespace legacy {\n\
                 struct J { int j; };\n\
                 #define M(n) using ::ext::T; struct n { T x; }\nM(A);\n\
                 struct K { int k; };\n}\n";
    let m_ext = "#include \"x.h\"\nint main() { return $(legacy::J){}.j == 0 && $(legacy::A){}.x.t == 0 \
                 && $(legacy::K){}.k == 0 ? 0 : 1; }\n";
    let r = run(
        "wp228_using_type_ext_stay_A",
        &[("x.h", x_ext), ("m.cpp", m_ext)],
        &one("m.cpp"),
        "stay legacy::A\n",
    );
    assert!(stays_either(&r, "legacy::A"), "{}", r.summary());
    assert!(!stays_either(&r, "legacy::J"), "{}", r.summary());
    assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());

    // Control: globally qualified `using ::legacy::inner::I;` (tier 2) does NOT tie `inner::I`.
    let x_glob = "namespace legacy {\nnamespace inner { struct I { int i; }; }\n\
                  #define M(n) using $(::legacy::inner::I|legacy::inner::I); struct n { int v; }\nM(A);\n\
                  struct K { int k; };\n}\n";
    let m_glob = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                  && $(legacy::inner::I){}.i == 0 ? 0 : 1; }\n";
    let r = run(
        "wp228_using_type_global_stay_A",
        &[("x.h", x_glob), ("m.cpp", m_glob)],
        &one("m.cpp"),
        "stay legacy::A\n",
    );
    assert!(stays_either(&r, "legacy::A"), "{}", r.summary());
    assert!(
        !stays_either(&r, "legacy::inner::I"),
        "global using over-pinned inner::I:\n{}",
        r.summary()
    );
}

/// WP-228 variant 2: a macro-written namespace alias (`namespace alias = inner;`) sharing
/// its span with a class (`struct n { alias::I x; }`). Under `stay legacy::A`,
/// `stay legacy::inner::I` or `stay legacy::inner::*`, `A`, `alias`, and `inner::I` all
/// stay together in `legacy` while `J` and `K` move; under `none` / `stay J` / `stay K`,
/// all move to `acme`. Control: `namespace alias = ::ext;` ties nothing outside.
#[test]
fn render_wp228_macro_namespace_alias() {
    let x = "namespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
             #define M(n) namespace alias = inner; struct n { alias::I x; }\nM(A);\nstruct K { int k; };\n";
    let use_ = "$(legacy::J){}.j == 0 && $(legacy::A){}.x.i == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner::I){}.i == 0";
    let xh = format!("namespace legacy {{\n{x}}}\n");
    let m = format!("#include \"x.h\"\nint main() {{ return {use_} ? 0 : 1; }}\n");
    for (pn, pol) in [
        ("none", ""),
        ("stay_J", "stay legacy::J\n"),
        ("stay_A", "stay legacy::A\n"),
        ("stay_K", "stay legacy::K\n"),
        ("stay_I", "stay legacy::inner::I\n"),
        ("stay_inner_star", "stay legacy::inner::*\n"),
    ] {
        let tag = format!("wp228_ns_alias_{pn}");
        let r = run(&tag, &[("x.h", &xh), ("m.cpp", &m)], &one("m.cpp"), pol);
        let sum = r.summary();
        one_text(pn, &r, "M(A);", &["legacy::A", "legacy::inner::I"]);
        let coupled = matches!(pn, "stay_A" | "stay_I" | "stay_inner_star");
        assert_eq!(stays_either(&r, "legacy::A"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::inner::I"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::J"), pn == "stay_J", "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{sum}");
    }

    // Control: external `namespace alias = ::ext;`.
    let x_ext = "namespace ext { struct E { int e; }; }\nnamespace legacy {\n\
                 struct J { int j; };\n\
                 #define M(n) namespace alias = ::ext; struct n { alias::E x; }\nM(A);\n\
                 struct K { int k; };\n}\n";
    let m_ext = "#include \"x.h\"\nint main() { return $(legacy::J){}.j == 0 && $(legacy::A){}.x.e == 0 \
                 && $(legacy::K){}.k == 0 ? 0 : 1; }\n";
    let r = run(
        "wp228_ns_alias_ext_stay_A",
        &[("x.h", x_ext), ("m.cpp", m_ext)],
        &one("m.cpp"),
        "stay legacy::A\n",
    );
    assert!(stays_either(&r, "legacy::A"), "{}", r.summary());
    assert!(!stays_either(&r, "legacy::J"), "{}", r.summary());
    assert!(!stays_either(&r, "legacy::K"), "{}", r.summary());
}

/// WP-228 variant 3: two using-directives in one macro (`using namespace inner1;
/// using namespace inner2; struct n { int v; }`). Both namespaces are held with `A`.
#[test]
fn render_wp228_two_directives_in_one_macro() {
    let x = "namespace inner1 { struct I1 { int i; }; }\n\
             namespace inner2 { struct I2 { int i; }; }\n\
             struct J { int j; };\n\
             #define M(n) using namespace inner1; using namespace inner2; struct n { int v; }\n\
             M(A);\nstruct K { int k; };\n";
    let use_ = "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner1::I1){}.i == 0 && $(legacy::inner2::I2){}.i == 0";
    wp221_case(
        "wp228_two_udirs",
        x,
        use_,
        &["legacy::J", "legacy::A", "legacy::K", "legacy::inner1::I1", "legacy::inner2::I2"],
        |pn, r| {
            let s = r.summary();
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner1::I1", "legacy::inner2::I2"]);
            let coupled =
                matches!(pn, "stay_legacy_A" | "stay_legacy_inner1_I1" | "stay_legacy_inner2_I2");
            assert_eq!(stays_either(r, "legacy::A"), coupled, "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::inner1::I1"), coupled, "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::inner2::I2"), coupled, "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::J"), pn == "stay_legacy_J", "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
        },
    );
}

/// WP-228 variant 4: the using-directive AFTER the class in the macro, both when the
/// trailing `;` is outside the invocation (`M(A);`, spans differ by 1 byte before merge)
/// and when `;` is inside the macro (`M(A)`, spans are already equal before merge).
#[test]
fn render_wp228_directive_after_class() {
    let use_ = "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner::I){}.i == 0";
    let x_outer_semi = "namespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
                        #define M(n) struct n { int v; }; using namespace inner\n\
                        M(A);\nstruct K { int k; };\n";
    wp221_case(
        "wp228_after_semi_out",
        x_outer_semi,
        use_,
        &["legacy::J", "legacy::A", "legacy::K", "legacy::inner::I"],
        |pn, r| {
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::I"]);
        },
    );

    let x_inner_semi = "namespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
                        #define M(n) struct n { int v; }; using namespace inner;\n\
                        M(A)\nstruct K { int k; };\n";
    wp221_case(
        "wp228_after_semi_in",
        x_inner_semi,
        use_,
        &["legacy::J", "legacy::A", "legacy::K", "legacy::inner::I"],
        |pn, r| {
            one_text(pn, r, "M(A)", &["legacy::A", "legacy::inner::I"]);
        },
    );
}

/// WP-228 variant 5: a nested namespace (`inner::deep`), with a sibling `inner::S` outside
/// `deep`. Only `inner::deep::D` (not `inner::S`) is tied to `M(A);`.
#[test]
fn render_wp228_nested_namespace() {
    let x = "namespace inner { struct S { int s; }; namespace deep { struct D { int d; }; } }\n\
             struct J { int j; };\n\
             #define M(n) using namespace inner::deep; struct n { int v; }\n\
             M(A);\nstruct K { int k; };\n";
    let use_ = "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner::S){}.s == 0 && $(legacy::inner::deep::D){}.d == 0";
    let xh = format!("namespace legacy {{\n{x}}}\n");
    let m = format!("#include \"x.h\"\nint main() {{ return {use_} ? 0 : 1; }}\n");
    for (pn, pol) in [
        ("none", ""),
        ("stay_A", "stay legacy::A\n"),
        ("stay_S", "stay legacy::inner::S\n"),
        ("stay_D", "stay legacy::inner::deep::D\n"),
        ("stay_deep_star", "stay legacy::inner::deep::*\n"),
        ("stay_inner_star", "stay legacy::inner::*\n"),
    ] {
        let tag = format!("wp228_nested_{pn}");
        let r = run(&tag, &[("x.h", &xh), ("m.cpp", &m)], &one("m.cpp"), pol);
        let sum = r.summary();
        one_text(pn, &r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
        let coupled = matches!(pn, "stay_A" | "stay_D" | "stay_deep_star" | "stay_inner_star");
        assert_eq!(stays_either(&r, "legacy::A"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::inner::deep::D"), coupled, "{pn}:\n{sum}");
        // `inner::S` is outside `inner::deep`: staying `A` does not pin `S`, and staying `S` does not pin `A`.
        assert_eq!(
            stays_either(&r, "legacy::inner::S"),
            matches!(pn, "stay_S" | "stay_inner_star"),
            "{pn}:\n{sum}"
        );
    }
}

/// WP-228 variant 6: `stay legacy::inner::*` (reverse direction: `inner` stays while `A`
/// would otherwise move). `MacroBody` pins `A` so both stay in `legacy`, while `J` and `K`
/// still move; every image compiles with clang 19.
#[test]
fn render_wp228_stay_inner_wildcard() {
    let x = "namespace legacy {\nnamespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
             #define M(n) using namespace inner; struct n { int v; }\nM(A);\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 \
             && $(legacy::K){}.k == 0 && $(legacy::inner::I){}.i == 0 ? 0 : 1; }\n";
    let r = run(
        "wp228_stay_inner_star",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::inner::*\n",
    );
    let s = r.summary();
    one_text("stay_inner_star", &r, "M(A);", &["legacy::A", "legacy::inner::I"]);
    assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{s}");
    assert!(stays_either(&r, "legacy::A"), "{s}");
    assert!(stays_either(&r, "legacy::inner::I"), "{s}");
    assert!(!stays_either(&r, "legacy::J"), "J over-stays:\n{s}");
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{s}");
}

/// WP-228 extra variants:
/// 1. Macro-written `using enum inner::E;` sharing its span with a class.
/// 2. Macro-written `using namespace al;` through a namespace alias `namespace al = inner;`.
/// 3. Unshared macro-written `using namespace inner;` (no co-written class): follows `inner`
///    in both directions with zero refusals and zero over-pinning of `A`.
/// 4. Two invocations `M(A); M(B);`: staying `A` pins `inner::I` and then `B`, while `K` moves.
/// 5. Empty `namespace inner {}` (or populated only after `M(A);`): fails closed `unit_unknown`.
#[test]
fn render_wp228_extra_variants() {
    // 1. Macro-written `using enum inner::E;`.
    let x_ue = "namespace inner { enum class E { e0 = 0 }; }\nstruct J { int j; };\n\
                #define M(n) using enum inner::E; struct n { int v; }\nM(A);\nstruct K { int k; };\n";
    let use_ue = "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                  && int($(legacy::inner::E)::e0) == 0";
    wp221_case(
        "wp228_using_enum",
        x_ue,
        use_ue,
        &["legacy::J", "legacy::A", "legacy::K", "legacy::inner::E"],
        |pn, r| {
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::E"]);
        },
    );

    // 2. Macro-written `using namespace al;` via a namespace alias `al = inner`.
    let x_via_al = "namespace inner { struct I { int i; }; }\nnamespace al = inner;\n\
                    #define M(n) using namespace al; struct n { int v; }\nM(A);\nstruct K { int k; };\n";
    let use_via_al =
        "$(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 && $(legacy::inner::I){}.i == 0";
    wp221_case(
        "wp228_udir_via_alias",
        x_via_al,
        use_via_al,
        &["legacy::A", "legacy::inner::I", "legacy::K"],
        |pn, r| {
            let s = r.summary();
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::I"]);
            // Verify `al`'s key sits at `M(A);`'s span too so `al` moves/stays with `M(A);`.
            let al_span = range_of(r, "x.h", "namespace al = inner;");
            let m_span = range_of(r, "x.h", "M(A);");
            let spans = spans_of(r, "x.h");
            let al_keys = spans.get(&al_span).expect("al span");
            let m_keys = spans.get(&m_span).expect("M(A) span");
            assert!(
                al_keys.iter().all(|k| m_keys.contains(k)),
                "{pn}: alias `al` not tied to M(A): {spans:?}\n{s}"
            );
            assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
        },
    );

    // 3. Unshared macro-written using-directive (no class in the macro): follows `inner` cleanly.
    let x_unshared = "namespace inner { struct I { int i; }; }\nstruct J { int j; };\n\
                      #define USE_INNER using namespace inner\nUSE_INNER;\n\
                      struct A { int v; };\nstruct K { int k; };\n";
    let use_unshared = "$(legacy::J){}.j == 0 && $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                        && $(legacy::inner::I){}.i == 0";
    wp221_case(
        "wp228_unshared_udir",
        x_unshared,
        use_unshared,
        &["legacy::A", "legacy::inner::I"],
        |pn, r| {
            let s = r.summary();
            assert!(!r.refused_any(0, "x.h"), "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::A"), pn == "stay_legacy_A", "{pn}:\n{s}");
            assert_eq!(
                stays_either(r, "legacy::inner::I"),
                pn == "stay_legacy_inner_I",
                "{pn}:\n{s}"
            );
        },
    );

    // 4. Two invocations `M(A); M(B);` under `stay legacy::A`: `inner::I` and `B` stay, `K` moves.
    let x_two = "namespace inner { struct I { int i; }; }\n\
                 #define M(n) using namespace inner; struct n { int v; }\n\
                 M(A);\nM(B);\nstruct K { int k; };\n";
    let use_two = "$(legacy::A){}.v == 0 && $(legacy::B){}.v == 0 && $(legacy::K){}.k == 0 \
                   && $(legacy::inner::I){}.i == 0";
    wp221_case("wp228_two_invocations", x_two, use_two, &["legacy::A", "legacy::K"], |pn, r| {
        let s = r.summary();
        let stay_a = pn == "stay_legacy_A";
        assert_eq!(stays_either(r, "legacy::A"), stay_a, "{pn}:\n{s}");
        assert_eq!(stays_either(r, "legacy::B"), stay_a, "{pn}:\n{s}");
        assert_eq!(stays_either(r, "legacy::inner::I"), stay_a, "{pn}:\n{s}");
        assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
    });

    // 5. Empty `namespace inner {}` and `inner` populated only after `M(A);`: fail closed.
    let m_empty = "#include \"x.h\"\nint main() { return 0; }\n";
    for (tag, x_bad) in [
        (
            "empty_ns",
            "namespace legacy {\nnamespace inner {}\n\
             #define M(n) using namespace inner; struct n { int v; }\nM(A);\n}\n",
        ),
        (
            "populated_after",
            "namespace legacy {\nnamespace inner {}\n\
             #define M(n) using namespace inner; struct n { int v; }\nM(A);\n\
             namespace inner { struct I { int i; }; }\n}\n",
        ),
    ] {
        let Err(e) = Fixture::try_build(
            &format!("wp228_{tag}"),
            &[("x.h", x_bad), ("m.cpp", m_empty)],
            &one("m.cpp"),
        ) else {
            panic!("{tag}: expected fail-closed unit_unknown");
        };
        assert!(
            e.starts_with("unit_unknown:") && e.contains("no keyed unit declared before it"),
            "{tag}: {e}"
        );
    }
}

/// WP-228 FR1 MF-1: a macro-written using-directive nominates a namespace (`inner`) whose
/// only prior member sits inside a nested namespace (`namespace inner::deep { struct D; }`).
/// Walking lexical namespace parents in `ns_units` attributes `inner::deep::D` to `inner`,
/// so `M(A);` holds both `legacy::A` and `legacy::inner::deep::D`, and every policy renders
/// and compiles with clang 19. Kills mutant M9 (stopping at the first lexical namespace).
#[test]
fn render_wp228_directive_nominates_parent_of_members() {
    let x = "namespace inner::deep { struct D { int d; }; }\n\
             #define M(n) using namespace inner; struct n { int v; }\n\
             M(A);\nstruct K { int k; };\n";
    let use_ =
        "$(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 && $(legacy::inner::deep::D){}.d == 0";
    wp221_case(
        "wp228_parent_of_members",
        x,
        use_,
        &["legacy::A", "legacy::inner::deep::D", "legacy::K"],
        |pn, r| {
            let s = r.summary();
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
            let coupled = matches!(pn, "stay_legacy_A" | "stay_legacy_inner_deep_D");
            assert_eq!(stays_either(r, "legacy::A"), coupled, "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::inner::deep::D"), coupled, "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
        },
    );
}

/// WP-228 FR1 MF-1 variants (parent-of-members bug class, all clang-19 compiled):
/// 1. 3-level nesting (`inner::mid::leaf::L`) nominated via `using namespace inner;`.
/// 2. Macro-written `namespace alias = inner;` where `inner`'s only prior member is in
///    `inner::deep`.
/// 3. Inline child namespace (`namespace inner { inline namespace v1 { struct D {}; } }`)
///    nominated via `using namespace inner;`.
/// 4. Empty `namespace inner::deep {}` before `M(A);` with `D` only after `M(A);` ->
///    fails closed with `unit_unknown`.
#[test]
fn render_wp228_parent_of_members_variants() {
    // 1. 3-level nesting: `inner::mid::leaf::L` nominated by `using namespace inner;`.
    let x3 = "namespace inner::mid::leaf { struct L { int l; }; }\n\
              #define M(n) using namespace inner; struct n { int v; }\n\
              M(A);\nstruct K { int k; };\n";
    let use3 = "$(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner::mid::leaf::L){}.l == 0";
    wp221_case(
        "wp228_parent_3level",
        x3,
        use3,
        &["legacy::A", "legacy::inner::mid::leaf::L", "legacy::K"],
        |pn, r| {
            let s = r.summary();
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::mid::leaf::L"]);
            assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
        },
    );

    // 2. `namespace alias = inner;` where `inner`'s only prior member is in `inner::deep`.
    let x_al = "namespace inner::deep { struct D { int d; }; }\n\
                #define M(n) namespace alias = inner; struct n { alias::deep::D x; }\n\
                M(A);\nstruct K { int k; };\n";
    let use_al = "$(legacy::A){}.x.d == 0 && $(legacy::K){}.k == 0 \
                  && $(legacy::inner::deep::D){}.d == 0";
    wp221_case(
        "wp228_parent_alias",
        x_al,
        use_al,
        &["legacy::A", "legacy::inner::deep::D", "legacy::K"],
        |pn, r| {
            let s = r.summary();
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
            assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
        },
    );

    // 3. Inline child namespace `inner::inline v1 { struct D {}; }` nominated by `inner`.
    let x_inl = "namespace inner { inline namespace v1 { struct D { int d; }; } }\n\
                 #define M(n) using namespace inner; struct n { D x; }\n\
                 M(A);\nstruct K { int k; };\n";
    let use_inl = "$(legacy::A){}.x.d == 0 && $(legacy::K){}.k == 0 \
                   && $(legacy::inner::D){}.d == 0";
    wp221_case(
        "wp228_parent_inline_child",
        x_inl,
        use_inl,
        &["legacy::A", "legacy::inner::D", "legacy::K"],
        |pn, r| {
            let s = r.summary();
            one_text(pn, r, "M(A);", &["legacy::A", "legacy::inner::D"]);
            assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
        },
    );

    // 4. `inner::deep` populated only AFTER `M(A);` -> fails closed with `unit_unknown`.
    let x_after = "namespace legacy {\nnamespace inner::deep {}\n\
                   #define M(n) using namespace inner; struct n { int v; }\nM(A);\n\
                   namespace inner::deep { struct D { int d; }; }\n}\n";
    let m_after = "#include \"x.h\"\nint main() { return 0; }\n";
    let Err(e) = Fixture::try_build(
        "wp228_parent_populated_after",
        &[("x.h", x_after), ("m.cpp", m_after)],
        &one("m.cpp"),
    ) else {
        panic!("expected fail-closed unit_unknown for nested members declared only after M(A)");
    };
    assert!(
        e.starts_with("unit_unknown:") && e.contains("no keyed unit declared before it"),
        "parent_populated_after: {e}"
    );
}

/// WP-228 FR1 N-2: documents and pins the global-qualifier rule across all four forms:
/// - Namespace-targeting forms (`using namespace ::legacy::inner;`, `namespace alias =
///   ::legacy::inner;`) target a namespace (U1/U3, not R2/R7 entity requalification), so
///   they tie to `inner`'s prior units even when globally qualified (`MacroBody` keeps
///   `inner` and `A` together under `stay legacy::A` and `stay legacy::inner::I`, compiling
///   even with zero macro-body edits).
/// - Entity-targeting forms (`using ::legacy::inner::I;`, `using enum ::legacy::inner::E;`)
///   target a keyed entity: a global path resolves identically from `legacy` and `acme` and
///   votes unanimously at tier 2 (preserving WP-227's `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()`
///   contract), so they stay untied and do not over-pin `inner::I` / `inner::E`.
#[test]
fn render_wp228_global_qualifier_distinction() {
    // 1a. Globally qualified `using namespace ::legacy::inner;` (marked for tier-2 full move).
    let x_udir_mark = "namespace legacy {\nnamespace inner { struct I { int i; }; }\n\
                       #define M(n) using namespace $(::legacy::inner|~x.h:struct I:legacy::inner); struct n { int v; }\n\
                       M(A);\nstruct K { int k; };\n}\n";
    let m_udir = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                  && $(legacy::inner::I){}.i == 0 ? 0 : 1; }\n";
    for (pn, pol) in [
        ("none", ""),
        ("stay_A", "stay legacy::A\n"),
        ("stay_I", "stay legacy::inner::I\n"),
        ("stay_K", "stay legacy::K\n"),
    ] {
        let tag = format!("wp228_n2_udir_global_{pn}");
        let r = run(&tag, &[("x.h", x_udir_mark), ("m.cpp", m_udir)], &one("m.cpp"), pol);
        let sum = r.summary();
        one_text(pn, &r, "M(A);", &["legacy::A", "legacy::inner::I"]);
        let coupled = matches!(pn, "stay_A" | "stay_I");
        assert_eq!(stays_either(&r, "legacy::A"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::inner::I"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{sum}");
    }

    // 1b. Unmarked `using namespace ::legacy::inner;` under `stay legacy::A` and `stay legacy::inner::I`:
    // compiles with zero macro-body edits because both `A` and `inner::I` stay in `legacy`.
    let x_udir_plain = "namespace legacy {\nnamespace inner { struct I { int i; }; }\n\
                        #define M(n) using namespace ::legacy::inner; struct n { int v; }\n\
                        M(A);\nstruct K { int k; };\n}\n";
    for (pn, pol) in [("stay_A", "stay legacy::A\n"), ("stay_I", "stay legacy::inner::I\n")] {
        let tag = format!("wp228_n2_udir_global_unmarked_{pn}");
        let r = run(&tag, &[("x.h", x_udir_plain), ("m.cpp", m_udir)], &one("m.cpp"), pol);
        one_text(pn, &r, "M(A);", &["legacy::A", "legacy::inner::I"]);
        assert!(stays_either(&r, "legacy::A"), "{pn}:\n{}", r.summary());
        assert!(stays_either(&r, "legacy::inner::I"), "{pn}:\n{}", r.summary());
    }

    // 2. Globally qualified `namespace alias = ::legacy::inner;` is also tied.
    let x_al = "namespace legacy {\nnamespace inner { struct I { int i; }; }\n\
                #define M(n) namespace alias = $(::legacy::inner|~x.h:struct I:legacy::inner); struct n { alias::I x; }\n\
                M(A);\nstruct K { int k; };\n}\n";
    let m_al = "#include \"x.h\"\nint main() { return $(legacy::A){}.x.i == 0 && $(legacy::K){}.k == 0 \
                && $(legacy::inner::I){}.i == 0 ? 0 : 1; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_A", "stay legacy::A\n"), ("stay_I", "stay legacy::inner::I\n")]
    {
        let tag = format!("wp228_n2_alias_global_{pn}");
        let r = run(&tag, &[("x.h", x_al), ("m.cpp", m_al)], &one("m.cpp"), pol);
        one_text(pn, &r, "M(A);", &["legacy::A", "legacy::inner::I"]);
        let coupled = matches!(pn, "stay_A" | "stay_I");
        assert_eq!(stays_either(&r, "legacy::A"), coupled, "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::inner::I"), coupled, "{pn}:\n{}", r.summary());
    }

    // 3. Globally qualified `using enum ::legacy::inner::E;` stays untied (tier-2 entity form).
    let x_ue = "namespace legacy {\nnamespace inner { enum class E { e0 = 0 }; }\n\
                #define M(n) using enum $(::legacy::inner::E|legacy::inner::E); struct n { int v; }\n\
                M(A);\nstruct K { int k; };\n}\n";
    let m_ue = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                && int($(legacy::inner::E)::e0) == 0 ? 0 : 1; }\n";
    let r = run(
        "wp228_n2_using_enum_global_stay_A",
        &[("x.h", x_ue), ("m.cpp", m_ue)],
        &one("m.cpp"),
        "stay legacy::A\n",
    );
    assert!(stays_either(&r, "legacy::A"), "{}", r.summary());
    assert!(
        !stays_either(&r, "legacy::inner::E"),
        "global using enum over-pinned inner::E:\n{}",
        r.summary()
    );
}

/// Asserts that every unit key at `alias` (in `alias_file`) is also recorded at `inv` (in
/// `inv_file`), so a macro invocation naming or chaining through `alias` keeps `alias` on
/// its side.
fn assert_alias_tied(
    tag: &str,
    r: &Done,
    alias_file: &str,
    alias: &str,
    inv_file: &str,
    inv: &str,
) {
    let al_spans = spans_of(r, alias_file);
    let inv_spans = spans_of(r, inv_file);
    let al_keys = al_spans.get(&range_of(r, alias_file, alias)).cloned().unwrap_or_default();
    let inv_keys = inv_spans.get(&range_of(r, inv_file, inv)).cloned().unwrap_or_default();
    assert!(
        !al_keys.is_empty(),
        "{tag}: alias {alias:?} has no span in {alias_file}: {al_spans:?}"
    );
    assert!(
        al_keys.iter().all(|k| inv_keys.contains(k)),
        "{tag}: alias {alias:?} ({al_keys:?}) not tied to {inv:?} ({inv_keys:?})\n{}",
        r.summary()
    );
}

/// WP-228 FR2 WA-1: an alias reached through another alias (`al2 = al1`, `al1 = inner`)
/// must be tied transitively across every macro-written form — entity form (`using
/// namespace al2;`), qualifier form (`using namespace al2::deep;`), and using-declaration
/// (`using al2::deep::D;`) — under `none`, `stay A`, `stay D`, and `stay K`, compiling and
/// running under `clang++-19`.
#[test]
fn render_wp228_directive_through_alias_chain() {
    let m = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
             && $(legacy::inner::deep::D){}.d == 0 ? 0 : 1; }\n";
    let pols = [
        ("none", ""),
        ("stay_A", "stay legacy::A\n"),
        ("stay_D", "stay legacy::inner::deep::D\n"),
        ("stay_K", "stay legacy::K\n"),
    ];
    for (shape, macro_def) in [
        ("udir_entity", "#define M(n) using namespace al2; struct n { int v; }\n"),
        ("udir_qual", "#define M(n) using namespace al2::deep; struct n { int v; }\n"),
        ("using_decl", "#define M(n) using al2::deep::D; struct n { D x; int v; }\n"),
    ] {
        let x = format!(
            "#pragma once\nnamespace legacy {{\n\
             namespace inner::deep {{ struct D {{ int d; }}; }}\n\
             namespace al1 = inner;\nnamespace al2 = al1;\n\
             {macro_def}M(A);\nstruct K {{ int k; }};\n}}\n"
        );
        for (pn, pol) in pols {
            let tag = format!("wp228_wa1_{shape}_{pn}");
            let r = run(&tag, &[("x.h", &x), ("m.cpp", m)], &one("m.cpp"), pol);
            link_run(&tag, &r, &["m.cpp"]);
            let sum = r.summary();
            one_text(&tag, &r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
            assert_alias_tied(&tag, &r, "x.h", "namespace al1 = inner;", "x.h", "M(A);");
            assert_alias_tied(&tag, &r, "x.h", "namespace al2 = al1;", "x.h", "M(A);");
            let coupled = matches!(pn, "stay_A" | "stay_D");
            assert_eq!(stays_either(&r, "legacy::A"), coupled, "{tag}:\n{sum}");
            assert_eq!(stays_either(&r, "legacy::inner::deep::D"), coupled, "{tag}:\n{sum}");
            assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{tag}:\n{sum}");
        }
    }
}

/// WP-228 FR2 WA-1 variants of the alias-chain bug class, all compiled and linked under
/// `clang++-19`:
/// 1. 3-alias chain (`al3 = al2 = al1 = inner`, entity and qualifier forms);
/// 2. chain through an inline namespace (`inner::inline v1`);
/// 3. chain crossing headers (`a.h` -> `b.h` -> `x.h`);
/// 4. chain whose middle alias is macro-written (`#define MAKE_AL2 namespace al2 = al1;`).
#[test]
#[allow(clippy::too_many_lines, reason = "covers all four required WA-1 alias-chain variants")]
fn render_wp228_alias_chain_variants() {
    let pols = [
        ("none", ""),
        ("stay_A", "stay legacy::A\n"),
        ("stay_D", "stay legacy::inner::deep::D\n"),
        ("stay_K", "stay legacy::K\n"),
    ];
    let m_deep = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                  && $(legacy::inner::deep::D){}.d == 0 ? 0 : 1; }\n";

    // Variant 1: 3-alias chain (`al3 = al2 = al1 = inner`), entity & qualifier forms.
    for (shape, macro_def) in [
        ("3hop_entity", "#define M(n) using namespace al3; struct n { int v; }\n"),
        ("3hop_qual", "#define M(n) using namespace al3::deep; struct n { int v; }\n"),
    ] {
        let x = format!(
            "#pragma once\nnamespace legacy {{\n\
             namespace inner::deep {{ struct D {{ int d; }}; }}\n\
             namespace al1 = inner;\nnamespace al2 = al1;\nnamespace al3 = al2;\n\
             {macro_def}M(A);\nstruct K {{ int k; }};\n}}\n"
        );
        for (pn, pol) in pols {
            let tag = format!("wp228_wa1_{shape}_{pn}");
            let r = run(&tag, &[("x.h", &x), ("m.cpp", m_deep)], &one("m.cpp"), pol);
            link_run(&tag, &r, &["m.cpp"]);
            one_text(&tag, &r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
            assert_alias_tied(&tag, &r, "x.h", "namespace al1 = inner;", "x.h", "M(A);");
            assert_alias_tied(&tag, &r, "x.h", "namespace al2 = al1;", "x.h", "M(A);");
            assert_alias_tied(&tag, &r, "x.h", "namespace al3 = al2;", "x.h", "M(A);");
        }
    }

    // Variant 2: chain through an inline namespace (`al1 = inner` and `al1 = inner::v1`).
    let m_inl = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
                 && $(legacy::inner::D){}.d == 0 ? 0 : 1; }\n";
    for (shape, al1_line) in [
        ("inline_parent", "namespace al1 = inner;"),
        ("inline_direct", "namespace al1 = inner::v1;"),
    ] {
        let x = format!(
            "#pragma once\nnamespace legacy {{\n\
             namespace inner {{ inline namespace v1 {{ struct D {{ int d; }}; }} }}\n\
             {al1_line}\nnamespace al2 = al1;\n\
             #define M(n) using namespace al2; struct n {{ int v; }}\n\
             M(A);\nstruct K {{ int k; }};\n}}\n"
        );
        for (pn, pol) in [
            ("none", ""),
            ("stay_A", "stay legacy::A\n"),
            ("stay_D", "stay legacy::inner::D\n"),
            ("stay_K", "stay legacy::K\n"),
        ] {
            let tag = format!("wp228_wa1_{shape}_{pn}");
            let r = run(&tag, &[("x.h", &x), ("m.cpp", m_inl)], &one("m.cpp"), pol);
            link_run(&tag, &r, &["m.cpp"]);
            one_text(&tag, &r, "M(A);", &["legacy::A", "legacy::inner::D"]);
            assert_alias_tied(&tag, &r, "x.h", al1_line, "x.h", "M(A);");
            assert_alias_tied(&tag, &r, "x.h", "namespace al2 = al1;", "x.h", "M(A);");
        }
    }

    // Variant 3: chain crossing headers (`a.h` -> `b.h` -> `x.h`).
    let ah = "#pragma once\nnamespace legacy {\nnamespace inner::deep { struct D { int d; }; }\n\
              namespace al1 = inner;\n}\n";
    let bh = "#pragma once\n#include \"a.h\"\nnamespace legacy {\nnamespace al2 = al1;\n}\n";
    let xh = "#pragma once\n#include \"b.h\"\nnamespace legacy {\n\
              #define M(n) using namespace al2; struct n { int v; }\n\
              M(A);\nstruct K { int k; };\n}\n";
    for (pn, pol) in pols {
        let tag = format!("wp228_wa1_cross_hdr_{pn}");
        let r = run(
            &tag,
            &[("a.h", ah), ("b.h", bh), ("x.h", xh), ("m.cpp", m_deep)],
            &one("m.cpp"),
            pol,
        );
        link_run(&tag, &r, &["m.cpp"]);
        one_text(&tag, &r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
        assert_alias_tied(&tag, &r, "a.h", "namespace al1 = inner;", "x.h", "M(A);");
        assert_alias_tied(&tag, &r, "b.h", "namespace al2 = al1;", "x.h", "M(A);");
    }

    // Variant 4: chain whose middle alias is macro-written.
    let x_mid = "#pragma once\nnamespace legacy {\n\
                 namespace inner::deep { struct D { int d; }; }\n\
                 namespace al1 = inner;\n\
                 #define MAKE_AL2 namespace al2 = al1\n\
                 MAKE_AL2;\nnamespace al3 = al2;\n\
                 #define M(n) using namespace al3; struct n { int v; }\n\
                 M(A);\nstruct K { int k; };\n}\n";
    for (pn, pol) in pols {
        let tag = format!("wp228_wa1_macro_mid_{pn}");
        let r = run(&tag, &[("x.h", x_mid), ("m.cpp", m_deep)], &one("m.cpp"), pol);
        link_run(&tag, &r, &["m.cpp"]);
        one_text(&tag, &r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
        assert_alias_tied(&tag, &r, "x.h", "namespace al1 = inner;", "x.h", "M(A);");
        assert_alias_tied(&tag, &r, "x.h", "MAKE_AL2;", "x.h", "M(A);");
        assert_alias_tied(&tag, &r, "x.h", "namespace al3 = al2;", "x.h", "M(A);");
    }
}

/// WP-228 FR2 MF-2 (kills mutant X1): a macro-written namespace alias `namespace al3 = al2;`
/// chaining through `al2 -> al1 -> inner` must tie both `al2` and `al1` to `M(A);` via
/// `push_alias_chain` (where `alias_refs` has no qualifier, so only `NamespaceAlias`'s chain
/// walk ties `al2` and `al1`).
#[test]
fn render_wp228_macro_namespace_alias_chain() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace inner::deep { struct D { int d; }; }\n\
             namespace al1 = inner;\nnamespace al2 = al1;\n\
             #define M(n) namespace al3 = al2; struct n { int v; }\n\
             M(A);\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
             && $(legacy::inner::deep::D){}.d == 0 ? 0 : 1; }\n";
    for (pn, pol) in [
        ("none", ""),
        ("stay_A", "stay legacy::A\n"),
        ("stay_D", "stay legacy::inner::deep::D\n"),
        ("stay_K", "stay legacy::K\n"),
    ] {
        let tag = format!("wp228_x1_macro_alias_chain_{pn}");
        let r = run(&tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
        link_run(&tag, &r, &["m.cpp"]);
        one_text(&tag, &r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
        assert_alias_tied(&tag, &r, "x.h", "namespace al1 = inner;", "x.h", "M(A);");
        assert_alias_tied(&tag, &r, "x.h", "namespace al2 = al1;", "x.h", "M(A);");
    }
}

/// WP-228 FR2 MF-2 (kills mutant X2): review-1 alias-qualifier probes (`alias_qual`,
/// `alias_qual_arg`, and all five `alias_ties` shapes) landed as permanent non-`zz` tests,
/// asserting that `al` is tied to `M(A);`/`M(A, al);` and that every post-image compiles
/// and runs under `clang++-19`.
#[test]
fn render_wp228_directive_alias_qualifiers() {
    let m_deep = "#include \"x.h\"\nint main() { return $(legacy::A){}.x.d == 0 \
                  && $(legacy::K){}.k == 0 && $(legacy::inner::deep::D){}.d == 0 ? 0 : 1; }\n";
    let m_ext = "#include \"x.h\"\nint main() { return $(legacy::A){}.x.e == 0 \
                 && $(legacy::K){}.k == 0 ? 0 : 1; }\n";
    let m_inner = "#include \"x.h\"\nint main() { return $(legacy::A){}.x.i == 0 \
                   && $(legacy::K){}.k == 0 && $(legacy::inner::I){}.i == 0 ? 0 : 1; }\n";

    let x_qual = "#pragma once\nnamespace legacy {\n\
                  namespace inner { namespace deep { struct D { int d; }; } }\n\
                  namespace al = inner;\n\
                  #define M(n) using namespace al::deep; struct n { D x; }\n\
                  M(A);\nstruct K { int k; };\n}\n";
    let x_qual_arg = "#pragma once\nnamespace legacy {\n\
                      namespace inner { namespace deep { struct D { int d; }; } }\n\
                      namespace al = inner;\n\
                      #define M(n, q) using namespace q::deep; struct n { D x; }\n\
                      M(A, al);\nstruct K { int k; };\n}\n";
    let x_ext = "#pragma once\nnamespace ext { struct E { int e; }; }\nnamespace legacy {\n\
                 namespace al = ::ext;\n\
                 #define M(n) using namespace al; struct n { E x; }\n\
                 M(A);\nstruct K { int k; };\n}\n";
    let x_ext_arg = "#pragma once\nnamespace ext { struct E { int e; }; }\nnamespace legacy {\n\
                     namespace al = ::ext;\n\
                     #define M(n, ns) using namespace ns; struct n { E x; }\n\
                     M(A, al);\nstruct K { int k; };\n}\n";
    let x_arg_inner = "#pragma once\nnamespace legacy {\n\
                       namespace inner { struct I { int i; }; }\nnamespace al = inner;\n\
                       #define M(n, ns) using namespace ns; struct n { I x; }\n\
                       M(A, al);\nstruct K { int k; };\n}\n";

    for (shape, x, m, al_line, inv, extra_stay) in [
        (
            "qual",
            x_qual,
            m_deep,
            "namespace al = inner;",
            "M(A);",
            Some("stay legacy::inner::deep::D\n"),
        ),
        (
            "qual_arg",
            x_qual_arg,
            m_deep,
            "namespace al = inner;",
            "M(A, al);",
            Some("stay legacy::inner::deep::D\n"),
        ),
        ("ext", x_ext, m_ext, "namespace al = ::ext;", "M(A);", None),
        ("ext_arg", x_ext_arg, m_ext, "namespace al = ::ext;", "M(A, al);", None),
        (
            "arg_inner",
            x_arg_inner,
            m_inner,
            "namespace al = inner;",
            "M(A, al);",
            Some("stay legacy::inner::I\n"),
        ),
    ] {
        let mut pols = vec![("none", ""), ("stay_A", "stay legacy::A\n")];
        if let Some(st) = extra_stay {
            pols.push(("stay_target", st));
        }
        for (pn, pol) in pols {
            let tag = format!("wp228_x2_{shape}_{pn}");
            let r = run(&tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
            link_run(&tag, &r, &["m.cpp"]);
            assert_alias_tied(&tag, &r, "x.h", al_line, "x.h", inv);
        }
    }
}

/// WP-228 FR2 MF-2 (kills mutant X3): a nested namespace opened inside `extern "C++"`
/// inside `inner` still counts as a lexical child of `inner` in the `ns_units` parent walk.
#[test]
fn render_wp228_linkage_between_namespaces() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace inner { extern \"C++\" { namespace deep { struct D { int d; }; } } }\n\
             #define M(n) using namespace inner; struct n { int v; }\n\
             M(A);\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 && $(legacy::K){}.k == 0 \
             && $(legacy::inner::deep::D){}.d == 0 ? 0 : 1; }\n";
    for (pn, pol) in [
        ("none", ""),
        ("stay_A", "stay legacy::A\n"),
        ("stay_D", "stay legacy::inner::deep::D\n"),
        ("stay_K", "stay legacy::K\n"),
    ] {
        let tag = format!("wp228_x3_linkage_between_{pn}");
        let r = run(&tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
        link_run(&tag, &r, &["m.cpp"]);
        one_text(&tag, &r, "M(A);", &["legacy::A", "legacy::inner::deep::D"]);
    }
}

/// WP-228 FR2 N-1 (`ns_units` `unit_key_why` errors): an indeterminate unit (`Err(Some(_))`)
/// declared inside `inner` before a macro-written using-directive fails closed with
/// `unit_unknown` even when `inner` also holds a keyed unit (`struct I`); by contrast, a
/// content-keyed `using` declaration (`Err(None)`) inside `inner` is ignored when a keyed
/// unit is present and still fails closed (`no keyed unit`) when it is `inner`'s only member.
#[test]
fn render_wp228_unkeyed_member_in_target_ns_fails_closed() {
    // 1. Indeterminate unit (`NoKey::Indeterminate`) alongside keyed `struct I` -> fail closed.
    let x_indet = format!(
        "#pragma once\nnamespace legacy {{\n\
         namespace inner {{\nstruct I {{ int i; }};\n{RF}}}\n\
         #define M(n) using namespace inner; struct n {{ int v; }}\n\
         M(A);\nstruct K {{ int k; }};\n}}\n"
    );
    let m_indet = "#include \"x.h\"\nint main() { return 0; }\n";
    let Err(e) = Fixture::try_build(
        "wp228_n1_indet_member",
        &[("x.h", &x_indet), ("m.cpp", m_indet)],
        &one("m.cpp"),
    ) else {
        panic!("indeterminate member in target namespace must fail closed");
    };
    assert!(
        e.starts_with("unit_unknown:") && e.contains("holds unkeyed unit legacy::inner::rf"),
        "indeterminate member in target ns: {e}"
    );

    // 2. Content-keyed `static_assert` alone in `inner` -> fails closed (`no keyed unit`).
    let x_only_sa = "#pragma once\nnamespace legacy {\n\
                     namespace inner { static_assert(true); }\n\
                     #define M(n) using namespace inner; struct n { int v; }\n\
                     M(A);\nstruct K { int k; };\n}\n";
    let Err(e2) = Fixture::try_build(
        "wp228_n1_only_static_assert",
        &[("x.h", x_only_sa), ("m.cpp", m_indet)],
        &one("m.cpp"),
    ) else {
        panic!("target namespace with only static_assert must fail closed");
    };
    assert!(
        e2.starts_with("unit_unknown:") && e2.contains("no keyed unit declared before it"),
        "only-static_assert target ns: {e2}"
    );

    // 3. Control: `using other::X;` in `inner` (whose `Using` decl is keyed, while its
    //    `UsingShadow` is `Err(None)`) ties cleanly and compiles & runs under clang++-19.
    let x_with_using = "#pragma once\nnamespace legacy {\n\
                        namespace other { struct X { int x; }; }\n\
                        namespace inner { using $(other|~x.h:struct X:legacy::other)::X; }\n\
                        #define M(n) using namespace inner; struct n { int v; }\n\
                        M(A);\nstruct K { int k; };\n}\n";
    let m_with_using = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 0 \
                        && $(legacy::K){}.k == 0 && $(legacy::other::X){}.x == 0 ? 0 : 1; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_A", "stay legacy::A\n"), ("stay_X", "stay legacy::other::X\n")]
    {
        let tag = format!("wp228_n1_only_using_{pn}");
        let r = run(&tag, &[("x.h", x_with_using), ("m.cpp", m_with_using)], &one("m.cpp"), pol);
        link_run(&tag, &r, &["m.cpp"]);
    }
}

/// WP-228 FR2 N-2: a macro-written globally qualified `using ::legacy::inner::f;` whose
/// overload targets (`f(int)` and `f(long)`) split across `legacy` and `acme`. Documents
/// today's behaviour (macro form and plain control both compile, link, and return `2`
/// under `clang++-19` across `none`, `stay f(int)`, and `stay f(long)`); this split-overload
/// case is noted in `docs/wp/WP-228.md` and `docs/wp/WP-227.md` for WP-227's U2.
#[test]
fn render_wp228_global_using_overload_split() {
    let m = "#include \"x.h\"\nint main() { return $(legacy::A){}.v == 2 \
             && $(legacy::K){}.k == 0 ? 0 : 1; }\n";
    for (shape, x) in [
        (
            "macro",
            "#pragma once\nnamespace legacy {\n\
             namespace inner { inline int f(int) { return 1; } }\n\
             namespace inner { inline int f(long) { return 2; } }\n\
             #define M(n) using $(::legacy::inner::f|legacy::inner::f(long)); \
             struct n { int v = $(f|legacy::inner::f(long))(0L); }\n\
             M(A);\nstruct K { int k; };\n}\n",
        ),
        (
            "plain",
            "#pragma once\nnamespace legacy {\n\
             namespace inner { inline int f(int) { return 1; } }\n\
             namespace inner { inline int f(long) { return 2; } }\n\
             using $(::legacy::inner::f|legacy::inner::f(long));\n\
             #define M(n) struct n { int v = $(f|legacy::inner::f(long))(0L); }\n\
             M(A);\nstruct K { int k; };\n}\n",
        ),
    ] {
        for (pn, pol) in [
            ("none", ""),
            ("stay_fi", "stay legacy::inner::f(int)\n"),
            ("stay_fl", "stay legacy::inner::f(long)\n"),
        ] {
            let tag = format!("wp228_n2_gov_{shape}_{pn}");
            let r = run(&tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
            link_run(&tag, &r, &["m.cpp"]);
        }
    }
}

/// One F1 case (WP-221 fix round 1): `x.h` (its text written whole) observed by `m.cpp`,
/// folded under each `(name, policy)`; the images compile, link and exit 0, so an
/// argument-dependent lookup that binds otherwise after the move (a silent change) fails
/// too. `check` sees each result.
fn f1_case(tag: &str, x: &str, m: &str, pols: &[(&str, &str)], check: impl Fn(&str, &Done)) {
    for &(pn, pol) in pols {
        let t = format!("wp221_f1_{tag}_{pn}");
        let r = run(&t, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), pol);
        link_run(&t, &r, &["m.cpp"]);
        check(pn, &r);
    }
}

/// Asserts that the member span of `needle` in `x.h` holds `name`'s key: the
/// using-declaration there keeps `name`'s disposition (the F1 tie).
fn using_tied(pn: &str, r: &Done, needle: &str, name: &str) {
    let (lo, _) = range_of(r, "x.h", needle);
    let spans = spans_of(r, "x.h");
    let k = key_either(r, name);
    assert!(
        spans.iter().any(|(&(a, b), keys)| a <= lo && lo < b && keys.contains(&k)),
        "{pn}: `{needle}` is not tied to {name}: {spans:?}\n{}",
        r.summary()
    );
}

/// WP-221 fix round 1, F1 (its review's Q4, the pitfalls row N60), narrowed by WP-227
/// (F1-ADL package 1): ADL on a staying enumeration `F` finds `detail::operator|` through
/// the using-declaration beside it in `legacy`. Before WP-221, `stay legacy::F` moved the
/// using-declaration to `acme`; the post image still compiled and `pick(fx | fy)` chose
/// `pick(unsigned)` (exit 1). Under WP-227's use-driven tie, `using detail::operator|;`
/// ties to its bringer `F` (so it stays under `stay legacy::F`) and NOT to the unrelated
/// class `K` (so under `stay legacy::K`, `F` and the using-declaration move together).
#[test]
fn render_wp221_f1_adl_using_silent() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let pols = [("none", ""), ("stay_F", "stay legacy::F\n"), ("stay_K", "stay legacy::K\n")];
    f1_case("silent", x, m, &pols, |pn, r| {
        using_tied(pn, r, "using detail::operator|;", "legacy::F");
        let (lo, _) = range_of(r, "x.h", "using detail::operator|;");
        let k_key = key_either(r, "legacy::K");
        assert!(
            !spans_of(r, "x.h")
                .iter()
                .any(|(&(a, b), keys)| a <= lo && lo < b && keys.contains(&k_key)),
            "{pn}: unrelated legacy::K must not be tied to using detail::operator|;\n{}",
            r.summary()
        );
        assert_eq!(stays_either(r, "legacy::F"), pn == "stay_F", "{pn}:\n{}", r.summary());
    });
}

/// WP-221 fix round 1, F1 variants. Each fails (does not compile, or exits 1) without
/// the tie under its `stay`:
/// - an operator template on a class (`P{1} == P{2}`), not an enumeration;
/// - a function found by ADL, not an operator (`tag(g1)`; the observer's global
///   `tag(unsigned)` takes it otherwise);
/// - a using-declaration of a function from a namespace outside `legacy`
///   (`using ::ext::describe;`; the observer's `describe(...)` takes it otherwise);
/// - in an inline namespace of `legacy` (`legacy::v1`, whose classes bring `legacy`).
#[test]
fn render_wp221_f1_adl_using_variants() {
    fn pols(v: &[(String, String)]) -> Vec<(&str, &str)> {
        v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
    }
    let both = |n: &str| -> [(String, String); 3] {
        [
            ("none".to_owned(), String::new()),
            (format!("stay_{n}"), format!("stay legacy::{n}\n")),
            ("stay_K".to_owned(), "stay legacy::K\n".to_owned()),
        ]
    };
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class T> bool operator==(const T &, const T &) { return true; }\n}\n\
             using $(detail|~x.h:bool operator==:legacy::detail)::operator==;\n\
             struct P { int v; };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::P){1} == $(legacy::P){2} ? $(legacy::K){}.k : 1; }\n";
    f1_case("op_class", x, m, &pols(&both("P")), |pn, r| {
        using_tied(pn, r, "using detail::operator==;", "legacy::P");
    });
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> int tag(E) { return 0; }\n}\n\
             using $(detail|~x.h:int tag(E):legacy::detail)::tag;\n\
             enum G { g1 = 1 };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint tag(unsigned) { return 1; }\n\
             int main() { return tag($(legacy::g1|~x.h:g1 =:legacy::g1)) + $(legacy::K){}.k; }\n";
    f1_case("function", x, m, &pols(&both("G")), |pn, r| {
        using_tied(pn, r, "using detail::tag;", "legacy::G");
    });
    let x = "namespace ext {\ntemplate <class T> int describe(const T &) { return 0; }\n}\n\
             namespace legacy {\nusing ::ext::describe;\nstruct S { int v; };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint describe(...) { return 1; }\n\
             int main() { return describe($(legacy::S){}) + $(legacy::K){}.k; }\n";
    f1_case("outside", x, m, &pols(&both("S")), |pn, r| {
        using_tied(pn, r, "using ::ext::describe;", "legacy::S");
    });
    let x = "namespace ext {\ntemplate <class T> int describe(const T &) { return 0; }\n}\n\
             namespace legacy {\nusing ::ext::describe;\ninline namespace v1 { struct S { int v; }; }\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint describe(...) { return 1; }\n\
             int main() { return describe($(legacy::v1::S|legacy::S){}) + $(legacy::K){}.k; }\n";
    let v =
        [("none".to_owned(), String::new()), ("stay_S".to_owned(), "stay legacy::S\n".to_owned())];
    f1_case("inline", x, m, &pols(&v), |pn, r| {
        using_tied(pn, r, "using ::ext::describe;", "legacy::S");
    });
}

/// WP-221 fix round 1, F1 control: a using-declaration of a type or a variable brings no
/// function ADL could find, so it ties nothing. Under `stay legacy::A`, `K` moves.
#[test]
fn render_wp221_f1_using_of_a_type_ties_nothing() {
    let x = "namespace ext {\nstruct T { int t; };\ninline int ev = 0;\n}\n\
             namespace legacy {\nusing ::ext::T;\nusing ::ext::ev;\nstruct A { int v; };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::A){}.v + $(legacy::K){}.k + ext::T{}.t + ext::ev; }\n";
    let pols = [("none", ""), ("stay_A", "stay legacy::A\n")];
    f1_case("type_control", x, m, &pols, |pn, r| {
        let s = r.summary();
        assert!(!stays_either(r, "legacy::K"), "{pn}: K over-stays\n{s}");
        assert_eq!(stays_either(r, "legacy::A"), pn == "stay_A", "{pn}:\n{s}");
    });
}

/// The text of Kiln request KM1's shape: an explicit specialisation declared in one
/// opening of `legacy` and defined, with a member function defined in its body, in a later
/// one; `g` follows it.
const KM1_FWD: &str =
    "namespace legacy {\ntemplate <class T> struct C;\ntemplate <> struct C<char>;\n}\n";
const KM1_DEF: &str = "namespace legacy {\ntemplate <> struct C<char> { static int f() { return 1; } };\ninline int g() { return 2; }\n}\n";
const KM1_USE: &str = "#include \"x.h\"\nint main() { return $(legacy::g)() == 2 && $(legacy::C)<char>::f() == 1 ? 0 : 1; }\n";

/// WP-221 finding (Kiln request KM1; libc++ `__string/char_traits.h`, every TU including
/// `<string>`): once the explicit specialisation `C<char>`, declared in an earlier opening,
/// is defined with a member function in its body, Kiln lists the specialisation and every
/// later declaration of that opening (`g`) as members of the earlier opening, and none
/// for this one. Nothing then held `f`'s text but `f` itself, recorded for `C<char>`, so
/// `stay legacy::C` wrapped `f` inside the class body (a post image that does not
/// compile). A declaration written inside another declaration is no member of an
/// opening: the extract fails closed, in one file and across two, and in libc++'s shape
/// (a class template after the specialisation, whose members once overlapped it).
#[test]
fn render_wp221_kiln_km1_fails_closed() {
    let base = "template <class C_, class I_, I_ E_>\nstruct base_ {\n  using char_type = C_;\n  static I_ eof() { return E_; }\n};\n";
    let libcxx_def = format!(
        "namespace legacy {{\ntemplate <> struct C<char> {{ static int f() {{ return 1; }} }};\n{base}}}\n"
    );
    let cases: [(&str, Vec<(&str, String)>); 3] = [
        ("one_file", vec![("x.h", format!("{KM1_FWD}{KM1_DEF}"))]),
        (
            "two_files",
            vec![("fwd.h", KM1_FWD.to_owned()), ("x.h", format!("#include \"fwd.h\"\n{KM1_DEF}"))],
        ),
        (
            "libcxx",
            vec![
                ("fwd.h", KM1_FWD.to_owned()),
                ("x.h", format!("#include \"fwd.h\"\n{libcxx_def}")),
            ],
        ),
    ];
    for (t, files) in &cases {
        let m = "#include \"x.h\"\nint main() { return 0; }\n";
        let mut fs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (*a, b.as_str())).collect();
        fs.push(("m.cpp", m));
        let Err(e) = Fixture::try_build(&format!("wp221_km1_{t}"), &fs, &one("m.cpp")) else {
            panic!("{t}: the extract did not fail closed");
        };
        assert!(
            e.starts_with("unit_unknown: member_outside_its_declaration: ")
                && e.contains("legacy::C<char>::f()")
                && e.contains(
                    "is written inside legacy::C<char>, which is no member of this opening"
                ),
            "{t}: {e}"
        );
    }
}

/// The outcome Kiln request KM1 is for: with `C<char>` and `g` listed in the opening that
/// writes them, every policy renders and compiles.
#[test]
#[ignore = "Kiln request KM1: a declaration after a specialisation's definition is listed in an earlier opening"]
fn render_wp221_kiln_km1_renders() {
    for (t, files) in [
        ("one_file", vec![("x.h".to_owned(), format!("{KM1_FWD}{KM1_DEF}"))]),
        (
            "two_files",
            vec![
                ("fwd.h".to_owned(), KM1_FWD.to_owned()),
                ("x.h".to_owned(), format!("#include \"fwd.h\"\n{KM1_DEF}")),
            ],
        ),
    ] {
        for (pn, pol) in
            [("none", ""), ("stay_g", "stay legacy::g\n"), ("stay_c", "stay legacy::C\n")]
        {
            let mut fs: Vec<(&str, &str)> =
                files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
            fs.push(("m.cpp", KM1_USE));
            let _ = run(&format!("wp221_km1r_{t}_{pn}"), &fs, &one("m.cpp"), pol);
        }
    }
}

// ===================================================================================
// WP-227 (F1-ADL package 1): interim use-driven ADL & ordinary using-declaration tie.

/// Runs `slip_digest` verification comparing the rendered `zz_pre` and `zz_post` images
/// for every observer `obs`, returning `Ok(())` iff pre and post digests match with zero
/// causes (or `Err` describing any mismatch/cause).
fn verify_rendered_images(
    dir_pre: &Path,
    dir_post: &Path,
    obs: &[(&str, &[&str])],
    kept: &[Digest],
) -> Result<(), String> {
    let parse_side = |dir: &Path,
                      main: &str,
                      extra_args: &[&str],
                      rules: &slip_model::keys::RuleTable,
                      kept_keys: &[Digest]|
     -> Result<slip_digest::Output, String> {
        let dir_owned = dir.to_path_buf();
        let main_owned = main.to_owned();
        let args_owned: Vec<String> = extra_args.iter().map(|&s| s.to_owned()).collect();
        let rules_owned = rules.clone();
        let kept_owned = kept_keys.to_vec();
        std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let dir_str = dir_owned.to_string_lossy().into_owned();
                let mut words: Vec<String> = vec!["kiln".into(), "-std=c++20".into()];
                words.extend(args_owned);
                words.extend([
                    format!("-I{dir_str}"),
                    format!("-I{dir_str}/dep"),
                    "-c".into(),
                    main_owned.clone(),
                ]);
                let command = slip_model::Command {
                    directory: dir_str.clone().into_bytes(),
                    argv: words.into_iter().map(String::into_bytes).collect(),
                    env: Vec::new(),
                };
                let main_path = dir_owned.join(&main_owned);
                let bytes = std::fs::read(&main_path).unwrap_or_default();
                let main_ref = slip_model::FileRef {
                    path: format!("{dir_str}/{main_owned}").into_bytes(),
                    size: bytes.len() as u64,
                    content: slip_model::hash::content_digest(&bytes),
                };
                let entry = slip_model::Observer {
                    id: command.observer_id(),
                    command,
                    language: slip_model::Language::Cxx,
                    cost_hint: main_ref.size,
                    main: main_ref,
                    origins: vec![slip_model::Origin { configuration: 0, entry: 0 }],
                };
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                let dir_prefix = format!("{}/", dir_owned.to_string_lossy());
                let own = Ownership {
                    owned: vec![b"/src".to_vec()],
                    readonly: vec![b"/src/dep".to_vec()],
                    rebuilt: Vec::new(),
                };
                let (_, out) = slip_kiln::parse_observer_with(
                    &entry,
                    slip_model::Phase::Verify,
                    1,
                    opts,
                    |unit| {
                        if unit.errors() > 0 {
                            return Err(format!("parse errors: {}", unit.errors()));
                        }
                        let subject_path = |f: FileId| -> Vec<u8> {
                            let Some(p) = unit.real_path(f) else { return Vec::new() };
                            let s = String::from_utf8_lossy(p);
                            if let Some(rel) = s.strip_prefix(&dir_prefix) {
                                format!("/src/{rel}").into_bytes()
                            } else {
                                p.to_vec()
                            }
                        };
                        let ro =
                            slip_digest::ReadOnlyFiles::new(Some(&own), unit.sm(), &subject_path);
                        let input = slip_digest::Input {
                            ast: unit.ast(),
                            sm: unit.sm(),
                            subject_path: &subject_path,
                            inclusions: unit.inclusions(),
                        };
                        let read_only = if rules_owned.is_empty() {
                            slip_digest::ReadOnly::EVERY_FILE
                        } else {
                            slip_digest::ReadOnly::files(&ro)
                        };
                        let d_opts = slip_digest::Options {
                            rules: &rules_owned,
                            read_only,
                            existing: &[],
                            existing_local: &[],
                            existing_openings: &[],
                            detail: slip_digest::Detail::All,
                            names: true,
                            rule_use: !rules_owned.is_empty(),
                            reach_net: false,
                            owned_lists: false,
                        };
                        Ok(if kept_owned.is_empty() {
                            slip_digest::digest(&input, &d_opts)
                        } else {
                            slip_digest::digest_kept(&input, &d_opts, &kept_owned)
                        })
                    },
                )
                .map_err(|e| format!("parse_observer_with: {e}"))?;
                out.ok_or_else(|| "no unit produced".to_owned())?
            })
            .expect("spawn verify thread")
            .join()
            .expect("join verify thread")
    };

    let pre_rules = slip_model::keys::RuleTable::empty();
    let rev_rule = MigrateRule::parse("acme", "legacy").unwrap().to_key_rule();
    let post_rules =
        slip_model::keys::RuleTable::new(vec![rev_rule]).map_err(|e| format!("rule table: {e}"))?;
    for &(main, extra_args) in obs {
        let pre = parse_side(dir_pre, main, extra_args, &pre_rules, &[])?;
        let post = parse_side(dir_post, main, extra_args, &post_rules, kept)?;
        if pre.causes != post.causes {
            return Err(format!(
                "{main}: causes mismatch (pre={:?} post={:?})",
                pre.causes, post.causes
            ));
        }
        if pre.digests != post.digests {
            return Err(format!(
                "{main}: digest mismatch (pre={:?} post={:?})",
                pre.digests, post.digests
            ));
        }
    }
    Ok(())
}

/// Runs render + `clang++-19` compile + link + run (exit 0) + `slip_digest` verify.
fn run_verified(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    mains: &[&str],
    policy: &str,
) -> Done {
    let r = run(tag, files, obs, policy);
    link_run(tag, &r, mains);
    let mut kept: Vec<Digest> = r.out.stay_set.kept.clone();
    kept.sort_unstable();
    let root = r.fx.tree.root();
    verify_rendered_images(&root.join("zz_pre"), &root.join("zz_post"), obs, &kept)
        .unwrap_or_else(|e| panic!("{tag}: slip verify failed: {e}\n{}", r.summary()));
    r
}

/// Asserts that the member span of `needle` in `file` does NOT hold `name`'s key.
fn using_not_tied_in(pn: &str, r: &Done, file: &str, needle: &str, name: &str) {
    let (lo, _) = range_of(r, file, needle);
    let spans = spans_of(r, file);
    let k = key_either(r, name);
    assert!(
        !spans.iter().any(|(&(a, b), keys)| a <= lo && lo < b && keys.contains(&k)),
        "{pn}: `{needle}` in {file} must NOT be tied to {name}: {spans:?}\n{}",
        r.summary()
    );
}

/// WP-227 §7 `f1`: F1 brief repro under `stay legacy::F`. `using detail::operator|;`
/// stays with `F`, `K` moves, verified by `slip_digest` and `clang++-19` (exit 0); the
/// old wrong image (where `using detail::operator|;` moves to `acme` while `F` stays in
/// `legacy`) is rejected by BOTH `slip_digest` verify and `clang++-19` (exits 1).
#[test]
fn adl_hold_f1() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r = run_verified(
        "adl_hold_f1",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    using_tied("stay_F", &r, "using detail::operator|;", "legacy::F");
    using_not_tied_in("stay_F", &r, "x.h", "using detail::operator|;", "legacy::K");
    assert!(stays_either(&r, "legacy::F"), "{}", r.summary());
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());

    // Rejected verify fixture: the old wrong split image where `using detail::operator|;`
    // moved into `acme` while `F` stayed in `legacy`.
    let bad_dir = r.fx.tree.root().join("bad_post");
    std::fs::create_dir_all(&bad_dir).unwrap();
    let bad_x = "namespace acme {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
                 using detail::operator|;\n}\n\
                 namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\n}\n\
                 namespace acme {\nstruct K { int v; };\n}\n";
    let bad_m = "#include \"x.h\"\nint pick(legacy::F f) { return 0; }\nint pick(unsigned) { return 1; }\n\
                 int main() { return pick(legacy::fx | legacy::fy) + acme::K{}.v; }\n";
    std::fs::write(bad_dir.join("x.h"), bad_x).unwrap();
    std::fs::write(bad_dir.join("m.cpp"), bad_m).unwrap();
    let kept = vec![key_either(&r, "legacy::F")];
    let err =
        verify_rendered_images(&r.fx.tree.root().join("zz_pre"), &bad_dir, &one("m.cpp"), &kept)
            .expect_err("wrong split image must be rejected by slip verify");
    assert!(err.contains("digest mismatch"), "unexpected verify err: {err}");
    if let Some(cc) = compiler() {
        let bin = bad_dir.join("bad.out");
        let st = std::process::Command::new(&cc)
            .args(["-std=c++20", "-I"])
            .arg(&bad_dir)
            .arg(bad_dir.join("m.cpp"))
            .arg("-o")
            .arg(&bin)
            .status()
            .expect("compile bad image");
        assert!(st.success(), "wrong split image should still compile (silent miscompile)");
        let run_st = std::process::Command::new(&bin).status().expect("run bad.out");
        assert_eq!(
            run_st.code(),
            Some(1),
            "wrong split image must select pick(unsigned) -> exit 1"
        );
    }
}

/// WP-227 §7 `f1_control`: same F1 shape under `stay legacy::K`. `F` and the
/// using-declaration move together to `acme`; nothing is held besides `K`.
#[test]
fn adl_hold_f1_control() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r = run_verified(
        "adl_hold_f1_control",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::K\n",
    );
    assert!(stays_either(&r, "legacy::K"), "{}", r.summary());
    assert!(!stays_either(&r, "legacy::F"), "F over-stays under stay K:\n{}", r.summary());
    assert_eq!(r.out.stay_set.entries.len(), 1, "only K should stay:\n{}", r.summary());
}

/// WP-227 §7 `two_enums`: F1 plus `enum G` also using `|` alongside unrelated `struct K`.
/// Under `stay legacy::F`, `G` is tied (stays with `F` and `using`), while `K` moves.
#[test]
fn adl_hold_two_enums() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nenum G : unsigned { gx = 1, gy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick($(legacy::G)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) \
             + pick($(legacy::gx|~x.h:gx =:legacy::gx) | $(legacy::gy|~x.h:gy =:legacy::gy)) + $(legacy::K){}.v; }\n";
    let r = run_verified(
        "adl_hold_two_enums",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    using_tied("stay_F", &r, "using detail::operator|;", "legacy::F");
    using_tied("stay_F", &r, "using detail::operator|;", "legacy::G");
    using_not_tied_in("stay_F", &r, "x.h", "using detail::operator|;", "legacy::K");
    assert!(stays_either(&r, "legacy::F"), "{}", r.summary());
    assert!(stays_either(&r, "legacy::G"), "G must stay (tied):\n{}", r.summary());
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

/// WP-227 §7 `named_adl_using`: `using detail::combine;` called by ADL as
/// `combine(legacy::fx)`. Under `stay legacy::F`, `using` stays with `F` and `K` moves;
/// under `stay legacy::K`, `F` and `using` move together.
#[test]
fn adl_hold_named_adl_using() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> int combine(E) { return 0; }\n}\n\
             using $(detail|~x.h:int combine(E):legacy::detail)::combine;\n\
             enum F : unsigned { fx = 1 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint combine(unsigned) { return 1; }\n\
             int main() { return combine($(legacy::fx|~x.h:fx =:legacy::fx)) + $(legacy::K){}.v; }\n";
    for (pn, pol) in [("none", ""), ("stay_F", "stay legacy::F\n"), ("stay_K", "stay legacy::K\n")]
    {
        let r = run_verified(
            &format!("adl_hold_named_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_tied(pn, &r, "using detail::combine;", "legacy::F");
        using_not_tied_in(pn, &r, "x.h", "using detail::combine;", "legacy::K");
        assert_eq!(stays_either(&r, "legacy::F"), pn == "stay_F", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 §7 `using_from_outside`: `using ::ext::operator|;` in `legacy` (external target
/// outside `--from`). Under `stay legacy::F`, `using` stays with `F` and `K` moves.
#[test]
fn adl_hold_using_from_outside() {
    let x = "namespace ext {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             namespace legacy {\nusing ::ext::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    for (pn, pol) in [("none", ""), ("stay_F", "stay legacy::F\n"), ("stay_K", "stay legacy::K\n")]
    {
        let r = run_verified(
            &format!("adl_hold_outside_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_tied(pn, &r, "using ::ext::operator|;", "legacy::F");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::operator|;", "legacy::K");
        assert_eq!(stays_either(&r, "legacy::F"), pn == "stay_F", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 §7 `using_type_no_tie`: using-declarations of a type and a variable tie nothing
/// (mutant control).
#[test]
fn adl_hold_using_type_no_tie() {
    let x = "namespace ext {\nstruct T { int t; };\ninline int ev = 0;\n}\n\
             namespace legacy {\nusing ::ext::T;\nusing ::ext::ev;\nstruct A { int v; };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::A){}.v + $(legacy::K){}.k + ext::T{}.t + ext::ev; }\n";
    for (pn, pol) in [("none", ""), ("stay_A", "stay legacy::A\n")] {
        let r = run_verified(
            &format!("adl_hold_type_no_tie_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_not_tied_in(pn, &r, "x.h", "using ::ext::T;", "legacy::A");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::T;", "legacy::K");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::ev;", "legacy::A");
        assert_eq!(stays_either(&r, "legacy::A"), pn == "stay_A", "{pn}:\n{}", r.summary());
        assert!(!stays_either(&r, "legacy::K"), "{pn}: K over-stays\n{}", r.summary());
    }
}

/// WP-227 §7 `directive_ignored`: `using namespace detail;` in place of `using detail::operator|;`.
/// ADL ignores using-directives ([basic.lookup.argdep]/4.1), so pre-image selects the
/// built-in `unsigned` operator; no ADL tie is created and every split verifies.
#[test]
fn adl_hold_directive_ignored() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using namespace detail;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    // Built-in `|` returns `unsigned`, so `pick(unsigned)` (returning 0 here) is selected.
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 1; }\nint pick(unsigned) { return 0; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    for (pn, pol) in [("none", ""), ("stay_F", "stay legacy::F\n"), ("stay_K", "stay legacy::K\n")]
    {
        let r = run_verified(
            &format!("adl_hold_directive_ignored_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        assert_eq!(stays_either(&r, "legacy::F"), pn == "stay_F", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 §7 `spec_row`: R7 (`template <class T> T merge(T a, T b) { return a | b; }`) in
/// a read-only header `dep/merge.h`, instantiated with `legacy::F`. The only call to `|`
/// is a specialisation row (`SpecRef`), whose `entity` is `detail::operator|<legacy::F>`;
/// `origin()` maps it to `detail::operator|` so I-a ties `using` to `F` (and not `K`).
/// Kills M1 and M4!
#[test]
fn adl_hold_spec_row() {
    let ro = "#pragma once\ntemplate <class T> auto merge(T a, T b) { return a | b; }\n";
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"dep/merge.h\"\n#include \"x.h\"\n\
             int pick($(legacy::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick(merge($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy))) + $(legacy::K){}.v; }\n";
    for (pn, pol) in [("none", ""), ("stay_F", "stay legacy::F\n"), ("stay_K", "stay legacy::K\n")]
    {
        let r = run_verified(
            &format!("adl_hold_spec_row_{pn}"),
            &[("dep/merge.h", ro), ("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_tied(pn, &r, "using detail::operator|;", "legacy::F");
        using_not_tied_in(pn, &r, "x.h", "using detail::operator|;", "legacy::K");
        assert_eq!(stays_either(&r, "legacy::F"), pn == "stay_F", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 §7 `macro_using`: the `LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE()` shape with two
/// bitmask enums (`FPClassTest`, `Flags`) and two unrelated classes (`Unrelated`, `Other`).
/// Under `stay legacy::FPClassTest`, the Round 1 `MacroBody` pin set must hold ONLY the
/// bringers (`Flags`, besides already-staying `FPClassTest`) and the macro's own
/// using-declarations — never `Unrelated`, never `Other`, never `BitmaskEnumDetail::*`.
#[test]
fn adl_hold_macro_using() {
    let x = "#define ENABLE_BITMASK_IN_NS() \\\n\
               using $(::legacy::detail|~x.h:constexpr E operator|:legacy::detail)::operator|; \\\n\
               using $(::legacy::detail|~x.h:constexpr E operator&:legacy::detail)::operator&; \\\n\
               using $(::legacy::detail|~x.h:constexpr bool any:legacy::detail)::any\n\
             namespace legacy {\n\
             namespace detail {\n\
             template <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n\
             template <class E> constexpr E operator&(E a, E b) { return E(unsigned(a) & unsigned(b)); }\n\
             template <class E> constexpr bool any(E e) { return unsigned(e) != 0; }\n\
             }\n\
             ENABLE_BITMASK_IN_NS();\n\
             enum FPClassTest : unsigned { fcNan = 1, fcInf = 2 };\n\
             enum class Flags : unsigned { A = 1, B = 2 };\n\
             struct Unrelated { int u; };\n\
             struct Other { int o; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int pick($(legacy::FPClassTest)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() {\n\
               auto t = $(legacy::fcNan|~x.h:fcNan =:legacy::fcNan) | $(legacy::fcInf|~x.h:fcInf =:legacy::fcInf);\n\
               auto f = $(legacy::Flags)::A | $(legacy::Flags)::B;\n\
               return pick(t) == 0 && any(t) && any(f) && $(legacy::Unrelated){}.u == 0 && $(legacy::Other){}.o == 0 ? 0 : 1;\n\
             }\n";
    let r = run_verified(
        "adl_hold_macro_using",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::FPClassTest\n",
    );
    let s = r.summary();
    assert!(stays_either(&r, "legacy::FPClassTest"), "{s}");
    assert!(stays_either(&r, "legacy::Flags"), "Flags bringer must stay:\n{s}");
    assert!(!stays_either(&r, "legacy::Unrelated"), "Unrelated over-stays:\n{s}");
    assert!(!stays_either(&r, "legacy::Other"), "Other over-stays:\n{s}");
    // Verify the Round 1 MacroBody pin set contains ONLY bringers + macro's using-decls.
    let mb_pins: BTreeSet<Digest> = r.rounds[0]
        .iter()
        .filter(|s| s.file == "x.h" && s.kind == BlockRefusalKind::MacroBody)
        .flat_map(|s| s.pins.iter().copied())
        .collect();
    assert!(!mb_pins.is_empty(), "expected MacroBody refusal in round 1:\n{s}");
    assert!(mb_pins.contains(&key_either(&r, "legacy::Flags")), "Flags missing from pins:\n{s}");
    assert!(!mb_pins.contains(&key_either(&r, "legacy::Unrelated")), "Unrelated in pins:\n{s}");
    assert!(!mb_pins.contains(&key_either(&r, "legacy::Other")), "Other in pins:\n{s}");
    let (lo, hi) = range_of(&r, "x.h", "ENABLE_BITMASK_IN_NS();");
    let span_keys = &spans_of(&r, "x.h")[&(lo, hi)];
    assert!(span_keys.contains(&key_either(&r, "legacy::FPClassTest")), "{s}");
    assert!(span_keys.contains(&key_either(&r, "legacy::Flags")), "{s}");
    assert!(!span_keys.contains(&key_either(&r, "legacy::Unrelated")), "{s}");
    assert!(!span_keys.contains(&key_either(&r, "legacy::Other")), "{s}");
}

/// WP-227 §7 `llvm_stay_fpclasstest` (local LLVM `BitmaskEnum.h` + `FloatingPointMode.h`
/// model with unrelated sibling types):
/// - under no policy: 0 extra stayers from `adl_using_ties` (only S2 `fneg`/`inverse_fabs`),
///   0 refusals, 1 round;
/// - under `stay legacy::FPClassTest`: only `FPClassTest`, `Flags`, and the macro's 8
///   using-declarations stay (besides S2), while `UnrelatedA`, `UnrelatedB`, `BitWidth`,
///   and all `BitmaskEnumDetail::*` templates move cleanly.
#[test]
fn adl_hold_llvm_stay_fpclasstest() {
    let detail =
        |op: &str| format!("$(::legacy::BitmaskEnumDetail|~bm.h:{op}:legacy::BitmaskEnumDetail)");
    let mut enable = String::new();
    for (n, needle) in [
        ("operator~", "constexpr E operator~"),
        ("operator|", "constexpr E operator|"),
        ("operator&", "constexpr E operator&"),
        ("operator^", "constexpr E operator^"),
        ("operator|=", "E &operator|="),
        ("operator&=", "E &operator&="),
        ("operator^=", "E &operator^="),
    ] {
        let _ = writeln!(enable, "  using {}::{n}; \\", detail(needle));
    }
    let bm = format!(
        "#include <cstdint>\n#include <type_traits>\n\
         #define LLVM_MARK_AS_BITMASK_ENUM(LargestValue) LLVM_BITMASK_LARGEST_ENUMERATOR = LargestValue\n\
         #define LLVM_DECLARE_ENUM_AS_BITMASK(Enum, LargestValue) \\\n\
           template <> struct is_bitmask_enum<Enum> : std::true_type {{}}; \\\n\
           template <> struct largest_bitmask_enum_bit<Enum> {{ static constexpr std::underlying_type_t<Enum> value = LargestValue; }}\n\
         #define LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE() \\\n\
         {enable}\
           using {any}::any\n\
         namespace legacy {{\n\
         template <typename E, typename Enable = void> struct is_bitmask_enum : std::false_type {{}};\n\
         template <typename E> struct is_bitmask_enum<E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>> : std::true_type {{}};\n\
         template <typename E, typename Enable = void> struct largest_bitmask_enum_bit;\n\
         template <typename E> struct largest_bitmask_enum_bit<E, std::enable_if_t<sizeof(E::LLVM_BITMASK_LARGEST_ENUMERATOR) >= 0>> {{\n\
           static constexpr std::underlying_type_t<E> value = static_cast<std::underlying_type_t<E>>(E::LLVM_BITMASK_LARGEST_ENUMERATOR);\n\
         }};\n\
         constexpr std::uint64_t NextPowerOf2(std::uint64_t A) {{\n\
           A |= (A >> 1); A |= (A >> 2); A |= (A >> 4); A |= (A >> 8); A |= (A >> 16); A |= (A >> 32); return A + 1;\n\
         }}\n\
         namespace BitmaskEnumDetail {{\n\
         template <typename E> constexpr std::underlying_type_t<E> Mask() {{ return NextPowerOf2($(largest_bitmask_enum_bit|legacy::largest_bitmask_enum_bit)<E>::value) - 1; }}\n\
         template <typename E> constexpr std::underlying_type_t<E> Underlying(E Val) {{ return static_cast<std::underlying_type_t<E>>(Val); }}\n\
         constexpr unsigned bitWidth(uint64_t Value) {{ return Value ? 1 + bitWidth(Value >> 1) : 0; }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> constexpr bool any(E Val) {{ return Val != static_cast<E>(0); }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> constexpr E operator~(E Val) {{ return static_cast<E>(~Underlying(Val) & Mask<E>()); }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> constexpr E operator|(E LHS, E RHS) {{ return static_cast<E>(Underlying(LHS) | Underlying(RHS)); }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> constexpr E operator&(E LHS, E RHS) {{ return static_cast<E>(Underlying(LHS) & Underlying(RHS)); }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> constexpr E operator^(E LHS, E RHS) {{ return static_cast<E>(Underlying(LHS) ^ Underlying(RHS)); }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> E &operator|=(E &LHS, E RHS) {{ LHS = LHS | RHS; return LHS; }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> E &operator&=(E &LHS, E RHS) {{ LHS = LHS & RHS; return LHS; }}\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>> E &operator^=(E &LHS, E RHS) {{ LHS = LHS ^ RHS; return LHS; }}\n\
         }}\n\
         LLVM_ENABLE_BITMASK_ENUMS_IN_NAMESPACE();\n\
         template <typename E, typename = std::enable_if_t<$(is_bitmask_enum|legacy::is_bitmask_enum)<E>::value>>\n\
         constexpr unsigned BitWidth = BitmaskEnumDetail::bitWidth(uint64_t{{static_cast<std::underlying_type_t<E>>(E::LLVM_BITMASK_LARGEST_ENUMERATOR)}});\n\
         }}\n",
        any = detail("constexpr bool any"),
    );
    let fp = "#include \"bm.h\"\nnamespace legacy {\n\
              enum FPClassTest : unsigned { fcNone = 0, fcSNan = 1, fcQNan = 2, fcPosInf = 4, fcNan = fcSNan | fcQNan };\n\
              LLVM_DECLARE_ENUM_AS_BITMASK($(FPClassTest|legacy::FPClassTest), $(fcPosInf|~fp.h:fcPosInf =:legacy::fcPosInf));\n\
              $(FPClassTest|legacy::FPClassTest) fneg($(FPClassTest|legacy::FPClassTest) Mask);\n\
              enum class Flags : unsigned { A = 1, B = 2, LLVM_MARK_AS_BITMASK_ENUM(B) };\n\
              struct UnrelatedA { int a; };\n\
              struct UnrelatedB { int b; };\n\
              }\n";
    let m = "#include \"fp.h\"\n\
             int pick($(legacy::FPClassTest)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() {\n\
               auto t = $(legacy::fcNan|~fp.h:fcNan =:legacy::fcNan) | $(legacy::fcPosInf|~fp.h:fcPosInf =:legacy::fcPosInf);\n\
               t &= ~$(legacy::fcSNan|~fp.h:fcSNan =:legacy::fcSNan);\n\
               static_assert($(legacy::BitWidth)<$(legacy::Flags)> == 2);\n\
               auto f = $(legacy::Flags)::A | $(legacy::Flags)::B;\n\
               return pick(t) == 0 && any(t) && any(f) && $(legacy::UnrelatedA){}.a == 0 && $(legacy::UnrelatedB){}.b == 0 ? 0 : 1;\n\
             }\n";
    let files = [("bm.h", bm.as_str()), ("fp.h", fp), ("m.cpp", m)];
    // No policy: 0 extra stayers from `adl_using_ties`, 1 round, 0 refusals.
    let r_none = run_verified("adl_hold_llvm_none", &files, &one("m.cpp"), &["m.cpp"], "");
    assert_eq!(r_none.rounds.len(), 1, "expected 1 round under no policy:\n{}", r_none.summary());
    assert!(!stays_either(&r_none, "legacy::FPClassTest"), "{}", r_none.summary());
    assert!(!stays_either(&r_none, "legacy::Flags"), "{}", r_none.summary());
    assert!(!stays_either(&r_none, "legacy::UnrelatedA"), "{}", r_none.summary());
    assert!(!stays_either(&r_none, "legacy::UnrelatedB"), "{}", r_none.summary());

    // `stay legacy::FPClassTest`: only bringers + macro using-decls stay; unrelated types
    // and BitmaskEnumDetail helpers move cleanly.
    let r_stay = run_verified(
        "adl_hold_llvm_stay_fp",
        &files,
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::FPClassTest\n",
    );
    let s = r_stay.summary();
    assert!(stays_either(&r_stay, "legacy::FPClassTest"), "{s}");
    assert!(stays_either(&r_stay, "legacy::Flags"), "{s}");
    assert!(!stays_either(&r_stay, "legacy::UnrelatedA"), "UnrelatedA over-stays:\n{s}");
    assert!(!stays_either(&r_stay, "legacy::UnrelatedB"), "UnrelatedB over-stays:\n{s}");
    assert!(!stays_either(&r_stay, "legacy::BitWidth"), "BitWidth over-stays:\n{s}");
    assert!(
        !stays_either(&r_stay, "legacy::BitmaskEnumDetail::operator|"),
        "BitmaskEnumDetail::operator| over-stays:\n{s}"
    );
}

/// WP-227 variant (kills M3): multi-namespace ADL call `combine(legacy::F{}, legacy::other::X{})`
/// where `using detail::combine;` is ONLY in `legacy` (not in `legacy::other`). The tie
/// must bind ONLY `legacy::F` (bringer of `legacy`), NOT `legacy::other::X` (bringer of
/// `legacy::other`).
#[test]
fn adl_hold_variant_ia_multi_ns_bringers_only() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class A, class B> int combine(A, B) { return 0; }\n}\n\
             using $(detail|~x.h:int combine(A, B):legacy::detail)::combine;\n\
             struct F { int f; };\n\
             namespace other { struct X { int x; }; }\n\
             }\n";
    let m = "#include \"x.h\"\nint combine(...) { return 1; }\n\
             int main() { return combine($(legacy::F){}, $(legacy::other::X){}); }\n";
    for (pn, pol) in
        [("none", ""), ("stay_F", "stay legacy::F\n"), ("stay_X", "stay legacy::other::X\n")]
    {
        let r = run_verified(
            &format!("adl_hold_multi_ns_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_tied(pn, &r, "using detail::combine;", "legacy::F");
        using_not_tied_in(pn, &r, "x.h", "using detail::combine;", "legacy::other::X");
        assert_eq!(stays_either(&r, "legacy::F"), pn == "stay_F", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::other::X"), pn == "stay_X", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 variant: I-a with `how == Both` (called from inside `namespace legacy`), class
/// template specialization `legacy::Box<int>` as bringer, and `using` inside an inline
/// namespace `legacy::inline v1`.
#[test]
fn adl_hold_variant_ia_both_template_bringer_and_inline_ns() {
    let x = "namespace ext {\ntemplate <class T> int tag(T) { return 0; }\n}\n\
             namespace legacy {\ninline namespace v1 { using ::ext::tag; }\n\
             template <class T> struct Box { T v; };\n\
             inline int in_legacy() { return tag($(Box|legacy::Box)<int>{0}); }\n\
             struct K { int k; };\n\
             }\n";
    let m = "#include \"x.h\"\nint tag(...) { return 1; }\n\
             int main() { return tag($(legacy::Box)<int>{0}) + $(legacy::in_legacy)() + $(legacy::K){}.k; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_Box", "stay legacy::Box\n"), ("stay_K", "stay legacy::K\n")]
    {
        let r = run_verified(
            &format!("adl_hold_both_tmpl_inl_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_tied(pn, &r, "using ::ext::tag;", "legacy::Box");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::tag;", "legacy::K");
        assert_eq!(stays_either(&r, "legacy::Box"), pn == "stay_Box", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 variant: R3 (`Unattributed` associated namespace brought only by a template
/// template argument `legacy::TT` — not in `AdlSet::classes()` or `AdlSet::enums()`)
/// MUST fail closed with `unit_unknown:` rather than dropping the tie silently.
#[test]
fn adl_hold_variant_ia_unattributed_fails_closed() {
    let x = "namespace m { template <template <class> class X> struct W {}; }\n\
             namespace detail { template <template <class> class X> int g(m::W<X>) { return 0; } }\n\
             namespace legacy {\nusing detail::g;\ntemplate <class> struct TT {};\n}\n";
    let m = "#include \"x.h\"\nint main() { return g(m::W<legacy::TT>{}); }\n";
    let Err(err) =
        Fixture::try_build("adl_hold_unattr", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"))
    else {
        panic!("R3 Unattributed ADL set must fail closed");
    };
    assert!(
        err.starts_with("unit_unknown:")
            && err.contains("no recorded associated class or enumeration brings"),
        "unexpected error: {err}"
    );
}

/// WP-227 variant (kills M2): I-b ordinary route with `RefRole::Operator` (external
/// operand type `::ext::P` so ADL does NOT search `legacy`!) and `RefRole::UdSuffix`
/// (`42_k`). Under `stay legacy::use_op` or `stay legacy::use_lit`, the corresponding
/// `using` stays with its holder while unrelated `legacy::K` moves.
#[test]
fn adl_hold_variant_ib_operator_and_ud_suffix() {
    let x = "namespace ext {\nstruct P { int v; };\nconstexpr int operator+(P a, P b) { return a.v + b.v; }\n\
             constexpr int operator\"\"_k(unsigned long long v) { return int(v) - 42; }\n}\n\
             namespace legacy {\n\
             using ::ext::operator+;\n\
             using ::ext::operator\"\"_k;\n\
             inline int use_op() { return ::ext::P{0} + ::ext::P{0}; }\n\
             inline int use_lit() { return 42_k; }\n\
             struct K { int k; };\n\
             }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::use_op)() + $(legacy::use_lit)() + $(legacy::K){}.k; }\n";
    for (pn, pol) in [
        ("none", ""),
        ("stay_op", "stay legacy::use_op()\n"),
        ("stay_lit", "stay legacy::use_lit()\n"),
        ("stay_K", "stay legacy::K\n"),
    ] {
        let r = run_verified(
            &format!("adl_hold_ib_op_ud_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_tied(pn, &r, "using ::ext::operator+;", "legacy::use_op");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::operator+;", "legacy::use_lit");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::operator+;", "legacy::K");
        using_tied(pn, &r, "using ::ext::operator\"\"_k;", "legacy::use_lit");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::operator\"\"_k;", "legacy::use_op");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::operator\"\"_k;", "legacy::K");
        assert_eq!(stays_either(&r, "legacy::use_op"), pn == "stay_op", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::use_lit"), pn == "stay_lit", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 variant (kills I-b enclosure mutant): I-b with a holder in a nested
/// sub-namespace `legacy::sub` (enclosed by `legacy` -> tied!), a holder in a sibling
/// namespace `legacy::sib` (NOT enclosed by `legacy::other` -> NOT tied!), and a
/// dependent template in `legacy` (both uninstantiated `FoundSet` and instantiated
/// `SpecRef`) calling a `using`-imported function and operator.
#[test]
fn adl_hold_variant_ib_nested_vs_sibling_and_dep_found() {
    let x = "namespace ext {\nstruct P { int v; };\nconstexpr int operator+(P a, P b) { return a.v + b.v; }\n\
             constexpr int dep_fn(P a) { return a.v; }\n}\n\
             namespace legacy {\n\
             using ::ext::operator+;\n\
             using ::ext::dep_fn;\n\
             namespace sub { inline int sub_op() { return ::ext::P{0} + ::ext::P{0}; } }\n\
             template <class T> inline int dep_inst(T a, T b) { return (a + b) + dep_fn(a); }\n\
             template <class T> inline int dep_uninst(T a, T b) { return (a + b) + dep_fn(a); }\n\
             namespace other { using ::ext::operator+; /* other_op */ }\n\
             namespace sib { inline int sib_op() { return ::ext::P{0} + ::ext::P{0}; } }\n\
             struct K { int k; };\n\
             }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::sub::sub_op)() + $(legacy::dep_inst)(::ext::P{0}, ::ext::P{0}) \
             + $(legacy::sib::sib_op)() + $(legacy::K){}.k; }\n";
    for (pn, pol) in [
        ("none", ""),
        ("stay_sub", "stay legacy::sub::sub_op()\n"),
        ("stay_dep", "stay legacy::dep_inst\n"),
        ("stay_K", "stay legacy::K\n"),
    ] {
        let r = run_verified(
            &format!("adl_hold_ib_nest_dep_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        // `legacy`'s `using ::ext::operator+;` ties to `sub_op`, `dep_inst`, `dep_uninst`, `sib_op` (all under `legacy`), NOT `K`.
        using_tied(pn, &r, "using ::ext::operator+;", "legacy::sub::sub_op");
        using_tied(pn, &r, "using ::ext::operator+;", "legacy::dep_inst");
        using_tied(pn, &r, "using ::ext::operator+;", "legacy::dep_uninst");
        using_tied(pn, &r, "using ::ext::dep_fn;", "legacy::dep_inst");
        using_tied(pn, &r, "using ::ext::dep_fn;", "legacy::dep_uninst");
        using_not_tied_in(pn, &r, "x.h", "using ::ext::operator+;", "legacy::K");
        // `legacy::other`'s `using ::ext::operator+;` does NOT enclose `legacy::sib::sib_op`!
        using_not_tied_in(
            pn,
            &r,
            "x.h",
            "using ::ext::operator+; /* other_op */",
            "legacy::sib::sib_op",
        );
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    }
}

/// WP-227 variant (kills I-c mutant): using-declarations naming `begin`, `end`, and `get`
/// keep WP-221's coarse tie until Kiln WP-3886 records `Implicit` rows, so range-`for`
/// and structured bindings stay valid under `stay legacy::Range` / `stay legacy::Pair`.
#[test]
fn adl_hold_variant_ic_begin_end_get() {
    let x = "#include <cstddef>\n#include <utility>\n\
             namespace legacy {\n\
             namespace detail {\n\
               template <class R> int *begin(R &r) { return r.data; }\n\
               template <class R> int *end(R &r) { return r.data + 2; }\n\
               template <std::size_t I, class P> int get(const P &p) { return I == 0 ? p.a : p.b; }\n\
             }\n\
             using $(detail|~x.h:int *begin:legacy::detail)::begin;\n\
             using $(detail|~x.h:int *end:legacy::detail)::end;\n\
             using $(detail|~x.h:int get:legacy::detail)::get;\n\
             struct Range { int data[2]; };\n\
             struct Pair { int a; int b; };\n\
             }\n\
             namespace std {\n\
               template <> struct tuple_size<$(legacy::Pair)> : integral_constant<size_t, 2> {};\n\
               template <size_t I> struct tuple_element<I, $(legacy::Pair)> { using type = int; };\n\
             }\n";
    let m = "#include \"x.h\"\nint main() {\n\
               $(legacy::Range) r{{1, -1}};\n\
               int sum = 0;\n\
               for (int v : r) sum += v;\n\
               $(legacy::Pair) p{2, -2};\n\
               auto [a, b] = p;\n\
               return sum + a + b;\n\
             }\n";
    for (pn, pol) in
        [("none", ""), ("stay_Range", "stay legacy::Range\n"), ("stay_Pair", "stay legacy::Pair\n")]
    {
        let r = run_verified(
            &format!("adl_hold_ic_{pn}"),
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            &["m.cpp"],
            pol,
        );
        using_tied(pn, &r, "using detail::begin;", "legacy::Range");
        using_tied(pn, &r, "using detail::end;", "legacy::Range");
        using_tied(pn, &r, "using detail::get;", "legacy::Pair");
    }
}

/// WP-227 variant: an unused using-declaration (`using detail::operator|;` with no calls)
/// creates ZERO ties — unrelated classes and enums in `legacy` stay untied.
#[test]
fn adl_hold_variant_unused_using_zero_ties() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return int($(legacy::fx|~x.h:fx =:legacy::fx)) - 1 + $(legacy::K){}.v; }\n";
    let r = run_verified(
        "adl_hold_unused",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "stay legacy::F\n",
    );
    using_not_tied_in("stay_F", &r, "x.h", "using detail::operator|;", "legacy::F");
    using_not_tied_in("stay_F", &r, "x.h", "using detail::operator|;", "legacy::K");
    assert_eq!(r.out.stay_set.entries.len(), 1, "only F should stay:\n{}", r.summary());
}

/// WP-227 variant: a using-declaration in a READ-ONLY header (`dep/ro_using.h`) bringing
/// `::ext::operator|` into `legacy` must keep an owned bringer `legacy::F` in `legacy`
/// (via `PrimaryLink` / S7) even under no policy, while unrelated `legacy::K` still moves.
#[test]
fn adl_hold_variant_readonly_using_stays_bringer() {
    let ro = "#pragma once\nnamespace ext {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
              namespace legacy {\nusing ::ext::operator|;\n}\n";
    let x = "#include \"dep/ro_using.h\"\nnamespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.k; }\n";
    let r = run_verified(
        "adl_hold_ro_using",
        &[("dep/ro_using.h", ro), ("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        &["m.cpp"],
        "",
    );
    assert!(stays_either(&r, "legacy::F"), "F must stay with read-only using:\n{}", r.summary());
    assert!(!stays_either(&r, "legacy::K"), "K over-stays:\n{}", r.summary());
}

// ===================================================================================
// review-227 probes (zz, not landed). Each probe folds under a policy, renders, compiles,
// links and runs both images with clang 19, and runs slip verify on them. A probe fails
// when the planner accepts an image whose program behaves differently from the pre image
// (exit codes differ); the failure says whether verify accepted it (V) or rejected it.

fn zz_r227_probe(
    tag: &str,
    files: &[(&str, &str)],
    mains: &[&str],
    policy: &str,
    expect_stays: &[&str],
) -> Done {
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let done = converge(tag, files, &obs, policy);
    let root = done.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    let mut posts = Vec::new();
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(&done, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
    }
    let cc = compiler().expect("clang++-19");
    let mut exits = Vec::new();
    for img in ["zz_pre", "zz_post"] {
        let dir = root.join(img);
        let o = std::process::Command::new(&cc)
            .args(["-std=c++20", "-Wno-everything"])
            .arg(format!("-I{}", dir.display()))
            .arg(format!("-I{}/dep", dir.display()))
            .args(mains.iter().map(|m| dir.join(m)))
            .arg("-o")
            .arg(dir.join("a.out"))
            .output()
            .expect("run clang++");
        if !o.status.success() {
            exits.push(Err(String::from_utf8_lossy(&o.stderr).into_owned()));
            continue;
        }
        let st = std::process::Command::new(dir.join("a.out")).status().expect("run a.out");
        exits.push(Ok(st.code()));
    }
    let mut kept: Vec<Digest> = done.out.stay_set.kept.clone();
    kept.sort_unstable();
    let verify = verify_rendered_images(&pre_dir, &post_dir, &obs, &kept);
    let report = format!(
        "ZZR227 {tag}: pre={:?} post={:?} verify={}\n{}\n{}",
        exits[0].as_ref().map_err(|e| e.lines().next().unwrap_or("").to_owned()),
        exits[1].as_ref().map_err(|e| e.lines().next().unwrap_or("").to_owned()),
        match &verify {
            Ok(()) => "ACCEPTED".to_owned(),
            Err(e) => format!("rejected ({})", e.chars().take(160).collect::<String>()),
        },
        done.summary(),
        posts.join("\n")
    );
    eprintln!("{report}");
    assert_eq!(exits[0], Ok(Some(0)), "{tag}: pre image must exit 0\n{report}");
    if let Ok(code) = &exits[1] {
        let wrong = *code != Some(0);
        assert!(
            !wrong,
            "{tag}: WRONG IMAGE ACCEPTED BY THE PLANNER (post exits {code:?}); verify {}\n{report}",
            if verify.is_ok() { "ACCEPTS it: class V" } else { "rejects it" }
        );
    }
    for s in expect_stays {
        assert!(stays_either(&done, s), "{tag}: {s} must stay\n{report}");
    }
    done
}

/// Dumps Kiln's token-less selections (spec/ast.md §18.15, WP-3706) of `main`.
fn zz_r227_token_less(tag: &str, files: &[(&str, &[u8])], main: &str) -> Vec<String> {
    let tree = Tree::new(&common::work_root(), tag, files).expect("tree");
    let obs = tree.observer(main, "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.written = true;
    let (_, out) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let ast = unit.ast();
                let mut v = Vec::new();
                for r in ast.written_refs.token_less_selections() {
                    let name = |d: Option<slip_kiln::kiln::ast::ids::DeclId>| {
                        d.map(|d| {
                            format!(
                                "{} [{:?}]",
                                slip_digest::display_name(ast, d),
                                ast.decls.get(d).kind()
                            )
                        })
                    };
                    v.push(format!(
                        "{:?} entity={:?} found={:?} how={:?} adl={} udir={} spec={}",
                        r.role,
                        name(r.entity),
                        name(r.found),
                        r.how,
                        r.adl.is_some(),
                        r.udir.is_some(),
                        r.spec.is_some()
                    ));
                }
                v
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .expect("parse");
    let v = out.expect("unit");
    for l in &v {
        eprintln!("ZZR227 TL {tag}: {l}");
    }
    v
}

const ZZ_X_EXT: &str = "namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";

/// R-1: a defaulted comparison's member-wise `==` (a token-less selection, no written
/// row) reaches `ext::operator==` through `using ::ext::operator==;` in `legacy`.
#[test]
fn zz_r227_defaulted_comparison() {
    let x = format!(
        "{ZZ_X_EXT}namespace ext {{\nconstexpr bool operator==($(legacy::F), $(legacy::F)) {{ return true; }}\n}}\n\
         namespace legacy {{\nusing ::ext::operator==;\n}}\n"
    );
    let m = "#include \"x.h\"\nstruct S { $(legacy::F) f; bool operator==(const S &) const = default; };\n\
             int main() { return (S{$(legacy::fx|~x.h:fx =:legacy::fx)} == S{$(legacy::fy|~x.h:fy =:legacy::fy)} ? 0 : 1) + $(legacy::K){}.v; }\n";
    let files = [("x.h", x.as_str()), ("m.cpp", m)];
    let (pre_x, _) = strip_marks(&x);
    let (pre_m, _) = strip_marks(m);
    zz_r227_token_less("zz_r227_dcmp_tl", &[("x.h", pre_x.as_bytes()), ("m.cpp", pre_m.as_bytes())], "m.cpp");
    zz_r227_probe("zz_r227_dcmp", &files, &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-2: `co_await legacy::fx` selects `ext::operator co_await` through the
/// using-declaration (a token-less selection `OperatorCoAwait`).
#[test]
fn zz_r227_co_await() {
    let x = format!(
        "#include <coroutine>\n\
         template <int N> struct Aw {{ bool await_ready() noexcept {{ return true; }} void await_suspend(std::coroutine_handle<>) noexcept {{}} int await_resume() noexcept {{ return N; }} }};\n\
         template <class E> requires __is_enum(E) Aw<1> operator co_await(E) {{ return {{}}; }}\n\
         {ZZ_X_EXT}namespace ext {{\ninline Aw<0> operator co_await($(legacy::F)) {{ return {{}}; }}\n}}\n\
         namespace legacy {{\nusing ::ext::operator co_await;\n}}\n"
    );
    let m = "#include \"x.h\"\n\
             struct Task { struct promise_type { int r = 7; Task get_return_object() { return Task{std::coroutine_handle<promise_type>::from_promise(*this)}; } std::suspend_never initial_suspend() noexcept { return {}; } std::suspend_always final_suspend() noexcept { return {}; } void return_value(int v) { r = v; } void unhandled_exception() {} }; std::coroutine_handle<promise_type> h; };\n\
             Task go() { co_return co_await $(legacy::fx|~x.h:fx =:legacy::fx); }\n\
             int main() { return go().h.promise().r + $(legacy::K){}.v; }\n";
    let (pre_x, _) = strip_marks(&x);
    let (pre_m, _) = strip_marks(m);
    zz_r227_token_less("zz_r227_coaw_tl", &[("x.h", pre_x.as_bytes()), ("m.cpp", pre_m.as_bytes())], "m.cpp");
    zz_r227_probe("zz_r227_coaw", &[("x.h", x.as_str()), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-3: a range-for's implicit `__begin != __end` selects `ext::operator!=` through
/// `using ::ext::operator!=;` (token-less `RangeNe`; I-c covers only begin/end/get).
#[test]
fn zz_r227_range_for_ne() {
    let x = "namespace legacy {\nstruct It { int *p; int operator*() const { return *p; } It &operator++() { ++p; return *this; } operator int *() const { return p; } };\n\
             struct R { int a[2]; It begin() { return It{a}; } It end() { return It{a + 2}; } };\nstruct K { int v; };\n}\n\
             namespace ext {\ninline bool operator!=($(legacy::It) a, $(legacy::It) b) { return a.p + 1 != b.p; }\n}\n\
             namespace legacy {\nusing ::ext::operator!=;\n}\n";
    let m = "#include \"x.h\"\nint main() { $(legacy::R) r{{3, 4}}; int s = 0; for (int v : r) s += v; return (s == 3 ? 0 : 1) + $(legacy::K){}.v; }\n";
    let (pre_x, _) = strip_marks(x);
    let (pre_m, _) = strip_marks(m);
    zz_r227_token_less("zz_r227_rne_tl", &[("x.h", pre_x.as_bytes()), ("m.cpp", pre_m.as_bytes())], "m.cpp");
    zz_r227_probe("zz_r227_rne", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::It\nstay legacy::R\n", &["legacy::It"]);
}

const ZZ_F1_X: &str = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";

/// R-4: F1 with the `|` inside a generic lambda's body (WP-3920 class: deduced placeholders).
#[test]
fn zz_r227_generic_lambda() {
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { auto l = [](auto a, auto b) { return pick(a | b); }; return l($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_glam", &[("x.h", ZZ_F1_X), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-5: F1 with the `|` in a member function template of a class template (WP-3919 class).
#[test]
fn zz_r227_member_template() {
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             template <class T> struct W { template <class U> static int go(U a, U b) { return pick(a | b); } };\n\
             int main() { return W<int>::go($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_mtmpl", &[("x.h", ZZ_F1_X), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-6 (d): `fx != fy` rewritten to the using-declaration's `operator==`.
#[test]
fn zz_r227_rewritten_ne() {
    let x = format!(
        "{ZZ_X_EXT}namespace ext {{\nconstexpr bool operator==($(legacy::F), $(legacy::F)) {{ return true; }}\n}}\n\
         namespace legacy {{\nusing ::ext::operator==;\n}}\n"
    );
    let m = "#include \"x.h\"\nint main() { return ($(legacy::fx|~x.h:fx =:legacy::fx) != $(legacy::fy|~x.h:fy =:legacy::fy) ? 1 : 0) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_rwne", &[("x.h", x.as_str()), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-7 (d): `a < b` rewritten to a using-declared `operator<=>` on a class.
#[test]
fn zz_r227_spaceship() {
    let x = "#include <compare>\nnamespace legacy {\nstruct P { int v; operator int() const { return v; } };\nstruct K { int v; };\n}\n\
             namespace ext {\ninline std::strong_ordering operator<=>($(legacy::P) a, $(legacy::P) b) { return b.v <=> a.v; }\n}\n\
             namespace legacy {\nusing ::ext::operator<=>;\n}\n";
    let m = "#include \"x.h\"\nint main() { return ($(legacy::P){1} < $(legacy::P){2} ? 1 : 0) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_ss", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::P\n", &["legacy::P"]);
}

/// R-8: I-b's ordinary route through a using-directive (`H` in `legacy::b` finds `u` in
/// `legacy::a` through `using namespace a;`; the operands are outside the root, so ADL
/// does not reach `u`).
#[test]
fn zz_r227_directive_operator() {
    let x = "namespace ext {\nenum E : unsigned { ex = 1, ey = 2 };\nnamespace ops { constexpr E operator|(E, E) { return E(0); } }\n}\n\
             namespace legacy {\nnamespace a {\nstruct Z {};\nusing ::ext::ops::operator|;\n}\n\
             namespace b {\nusing namespace a;\n\
             struct H { int v = int(unsigned(ext::ex | ext::ey)); };\n}\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::b::H|legacy::b::H){}.v; }\n";
    zz_r227_probe("zz_r227_udir", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::b::H\nstay legacy::a::Z\n", &["legacy::b::H"]);
}

/// R-9: Pass 2 (dependent found set) through a using-directive.
#[test]
fn zz_r227_directive_dependent() {
    let x = "namespace ext {\nenum E : unsigned { ex = 1, ey = 2 };\nnamespace ops { constexpr E operator|(E, E) { return E(0); } }\n}\n\
             namespace legacy {\nnamespace a {\nstruct Z {};\nusing ::ext::ops::operator|;\n}\n\
             namespace b {\nusing namespace a;\n\
             template <class T> struct H { static int go(T x, T y) { return int(unsigned(x | y)); } };\n}\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::b::H|legacy::b::H)<ext::E>::go(ext::ex, ext::ey); }\n";
    zz_r227_probe("zz_r227_udir_dep", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::b::H\nstay legacy::a::Z\n", &["legacy::b::H"]);
}

/// R-10 (g): the using-declaration in inline `legacy::v1`, the bringer in `legacy`; and the
/// reverse.
#[test]
fn zz_r227_inline_cross() {
    let x1 = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
              inline namespace v1 {\nusing $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n}\n\
              enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_inl_a", &[("x.h", x1), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
    let x2 = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
              using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
              inline namespace v1 {\nenum F : unsigned { fx = 1, fy = 2 };\n}\nstruct K { int v; };\n}\n";
    let m2 = "#include \"x.h\"\nint pick($(legacy::F|legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
              int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_inl_b", &[("x.h", x2), ("m.cpp", m2)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-11: the using-declaration in a second opening of `legacy`.
#[test]
fn zz_r227_reopened() {
    let x = "namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n\
             namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_reopen", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-12 (a): the bringer is a template argument's class (`ext::Box<legacy::F>`).
#[test]
fn zz_r227_template_argument() {
    let x = "namespace ext {\ntemplate <class T> struct Box { T t; };\n}\n\
             namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n\
             namespace ext2 {\nconstexpr int operator|(ext::Box<$(legacy::F)>, ext::Box<$(legacy::F)>) { return 0; }\n}\n\
             namespace legacy {\nusing ::ext2::operator|;\n}\n";
    let m = "#include \"x.h\"\ntemplate <class T> constexpr int operator|(ext::Box<T>, ext::Box<T>) { return 1; }\n\
             int use() { return ext::Box<$(legacy::F)>{} | ext::Box<$(legacy::F)>{}; }\n\
             int main() { return use() + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_targ", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-13 (f): a dependent call in one template instantiated with a staying and a moving enum.
#[test]
fn zz_r227_dependent_two_types() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nenum G : unsigned { gx = 1, gy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F)) { return 0; }\nint pick($(legacy::G)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             template <class T> int g(T a, T b) { return pick(a | b); }\n\
             int main() { return g($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + g($(legacy::gx|~x.h:gx =:legacy::gx), $(legacy::gy|~x.h:gy =:legacy::gy)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_dep2", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-14 (c): `using` of an overload set; only `combine(F)` is reached by ADL.
#[test]
fn zz_r227_overload_one_reached() {
    let x = "namespace legacy {\nenum F : unsigned { fx = 1 };\nstruct K { int v; };\n}\n\
             namespace ext {\nconstexpr int combine($(legacy::F)) { return 0; }\nconstexpr int combine(double) { return 5; }\n}\n\
             namespace legacy {\nusing ::ext::combine;\n}\n";
    let m = "#include \"x.h\"\ntemplate <class T> constexpr int combine(T) { return 1; }\n\
             int main() { return combine($(legacy::fx|~x.h:fx =:legacy::fx)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_ovl", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}

/// R-15 (e): a literal operator found by ordinary lookup from an enclosed namespace.
#[test]
fn zz_r227_udl_nested() {
    let x = "constexpr int operator\"\"_k(unsigned long long) { return 1; }\n\
             namespace ext { constexpr int operator\"\"_k(unsigned long long) { return 0; } }\n\
             namespace legacy {\nusing ::ext::operator\"\"_k;\nnamespace sub {\nstruct H { int v = 42_k; };\n}\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::sub::H|legacy::sub::H){}.v + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_udl", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::sub::H\n", &["legacy::sub::H"]);
}

/// R-16: a named call in a class of `legacy` found by ordinary lookup through
/// `using ::ext::combine;` (the target is outside the root, so nothing requalifies it).
#[test]
fn zz_r227_named_ordinary_outside_target_class() {
    let x = "template <class T> constexpr int combine(T) { return 1; }\n\
             namespace ext { constexpr int combine(double) { return 0; } }\n\
             namespace legacy {\nusing ::ext::combine;\nstruct H { int v = combine(1.0); };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::H){}.v + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_named_cls", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::H\n", &["legacy::H"]);
}

/// R-17: the same with a function holder.
#[test]
fn zz_r227_named_ordinary_outside_target_fn() {
    let x = "template <class T> constexpr int combine(T) { return 1; }\n\
             namespace ext { constexpr int combine(double) { return 0; } }\n\
             namespace legacy {\nusing ::ext::combine;\ninline int h() { return combine(1.0); }\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::h|legacy::h)() + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_named_fn", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::h\n", &["legacy::h"]);
}

/// R-18 (j, A3): the root `outer::legacy` is inline; `F` in `outer` (outside the root) brings
/// `outer`'s inline set, so ADL finds `using detail::operator|;` inside the root. Moving the
/// using-declaration to non-inline `outer::acme` loses it: it must be pinned.
#[test]
fn zz_r227_a3_bringer_outside() {
    ZZ_RULE.with(|r| *r.borrow_mut() = Some(("outer::legacy".into(), "outer::acme".into())));
    let x = "namespace outer {\nenum F : unsigned { fx = 1, fy = 2 };\ninline namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using detail::operator|;\nstruct K { int v; };\n}\n}\n";
    let m = "#include \"x.h\"\nint pick(outer::F) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick(outer::fx | outer::fy) + outer::K{}.v; }\n";
    let r = converge("zz_r227_a3b", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    eprintln!("ZZR227 a3b\n{}", r.summary());
    assert!(stays_either(&r, "outer::operator|"), "A3: the using-declaration must stay\n{}", r.summary());
}

/// R-19 (A3, the other direction): the using-declaration is in `outer` (outside the root),
/// `F` is in the inline root `outer::legacy`. Once `F` moves to non-inline `outer::acme`,
/// ADL no longer reaches `outer`: `F` must stay (A3: an outside found is not "always").
#[test]
fn zz_r227_a3_found_outside() {
    ZZ_RULE.with(|r| *r.borrow_mut() = Some(("outer::legacy".into(), "outer::acme".into())));
    let x = "namespace outer {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using detail::operator|;\ninline namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n}\n";
    let m = "#include \"x.h\"\nint pick($(outer::F|outer::F)) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(outer::fx|~x.h:fx =:outer::fx) | $(outer::fy|~x.h:fy =:outer::fy)) + $(outer::K|outer::K){}.v; }\n";
    zz_r227_probe("zz_r227_a3f", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay outer::K\n", &["outer::K"]);
}

/// R-20 (kills R8 if green): a named call in a class of `legacy` to a function template
/// brought by `using ::ext::combine;` (a specialisation row); the global template takes
/// it once the using-declaration leaves `legacy`.
#[test]
fn zz_r227_spec_row_named() {
    let x = "template <class T> constexpr int combine(T) { return 1; }\n\
             namespace ext { template <class T> constexpr int combine(T) { return 0; } }\n\
             namespace legacy {\nusing ::ext::combine;\nstruct H { int v = combine(1.0); };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::H){}.v + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_specn", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::H\n", &["legacy::H"]);
}

/// R-21 (aims at R3): a literal operator in a decl-specifier shared by two declarators
/// (`REF_GROUP`); `b` stays, so the using-declaration must stay with it.
#[test]
fn zz_r227_group_holders() {
    let x = "constexpr int operator\"\"_k(unsigned long long) { return 1; }\n\
             namespace ext { constexpr long operator\"\"_k(unsigned long long) { return 0; } }\n\
             namespace legacy {\nusing ::ext::operator\"\"_k;\nnamespace sub {\ninline decltype(42_k) a = 0, b = 0;\n}\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return (sizeof($(legacy::sub::b|legacy::sub::b)) == sizeof(long) ? 0 : 1) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_group", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::sub::b\n", &["legacy::sub::b"]);
}

/// R-22 (aims at R6): ADL through a closure type owned by namespace text (a
/// `static_assert`'s lambda) must refuse `unit_unknown`.
#[test]
fn zz_r227_closure_text_fails_closed() {
    let x = "namespace ext { template <class T> constexpr int tag(T) { return 0; } }\n\
             namespace legacy {\nusing ::ext::tag;\nstatic_assert(tag([] {}) == 0);\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint main() { return legacy::K{}.v; }\n";
    match Fixture::try_build("zz_r227_closure", &[("x.h", x), ("m.cpp", m)], &one("m.cpp")) {
        Err(e) => {
            eprintln!("ZZR227 closure: {e}");
            assert!(e.starts_with("unit_unknown:"), "{e}");
        }
        Ok(_) => panic!("ADL through a namespace-owned closure must fail closed"),
    }
}

/// R-23 (aims at R2, `origin` without `Ast::first`): the brought function is declared
/// twice; the call resolves to the redeclaration, the using-declaration names the first.
#[test]
fn zz_r227_redeclared_target() {
    let x = "namespace legacy {\nenum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n\
             namespace ext {\nconstexpr int combine($(legacy::F), $(legacy::F));\n}\n\
             namespace legacy {\nusing ::ext::combine;\n}\n\
             namespace ext {\nconstexpr int combine($(legacy::F), $(legacy::F)) { return 0; }\n}\n";
    let m = "#include \"x.h\"\ntemplate <class T> constexpr int combine(T, T) { return 1; }\n\
             int main() { return combine($(legacy::fx|~x.h:fx =:legacy::fx), $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    zz_r227_probe("zz_r227_redecl", &[("x.h", x), ("m.cpp", m)], &["m.cpp"], "stay legacy::F\n", &["legacy::F"]);
}
