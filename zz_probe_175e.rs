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

#![allow(clippy::too_many_lines, dead_code, unused, reason = "probes")]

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
        make_links(tree.root());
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
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
    }
    make_links(&pre_dir);
    make_links(&post_dir);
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


thread_local! {
    static LINKS: std::cell::RefCell<Vec<(String, String)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// `(link, target)` pairs made in every tree root (symlinks; never hard links).
fn set_links(l: &[(&str, &str)]) {
    LINKS.with(|c| *c.borrow_mut() = l.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect());
}

fn make_links(root: &Path) {
    LINKS.with(|c| {
        for (link, target) in c.borrow().iter() {
            let p = root.join(link);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let _ = std::fs::remove_file(&p);
            std::os::unix::fs::symlink(target, &p).unwrap();
        }
    });
}

/// Folds once (no pins) and returns the raw output, for refusal inspection.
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

// ===================================================================================
// Q1: three inclusions of one header (file scope, in `legacy`, in `other`), six orders.

#[test]
fn zze_q1_three_contexts_six_orders() {
    let ctx = [
        "#include \"x.h\"\n",
        "namespace legacy {\n#include \"x.h\"\n}\n",
        "namespace other {\n#include \"x.h\"\n}\n",
    ];
    let mut fails = Vec::new();
    for (o, order) in
        [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]].iter().enumerate()
    {
        let mut m = String::new();
        for &i in order {
            m.push_str(ctx[i]);
        }
        m.push_str(
            "namespace legacy {\nstruct Mine {};\n}\n$(legacy::Y) g1;\n$(legacy::legacy::Y) g2;\n\
             other::legacy::Y g3;\n$(legacy::Mine) gm;\n",
        );
        let tag = format!("zze_three_{o}");
        let res = std::panic::catch_unwind(|| {
            let r = run(&tag, &[("x.h", "namespace legacy {\nstruct Y {};\n}\n"), ("m.cpp", &m)], &one("m.cpp"), "");
            let ok = r.refused_any(0, "x.h") && r.dispositions("x.h") == [STAY] && !r.stays("legacy::Mine");
            (ok, r.summary())
        });
        match res {
            Ok((true, _)) => eprintln!("PROBE {tag}: OK"),
            Ok((false, s)) => fails.push(format!("{tag}: unexpected\n{s}")),
            Err(_) => fails.push(format!("{tag}: panicked")),
        }
    }
    assert!(fails.is_empty(), "{fails:#?}");
}

// ===================================================================================
// Q1: one inclusion empty under a macro, one not.

#[test]
fn zze_q1_empty_inclusion_stayer_either_order() {
    for (tag, a, b) in [("zze_empty_first", "", "void sfn();"), ("zze_empty_second", "void sfn();", "")] {
        let m = format!(
            "#define DECL {a}\n#include \"x.h\"\n#undef DECL\n#define DECL {b}\n#include \"x.h\"\n\
             namespace legacy {{\nstruct Mine {{}};\n}}\nvoid u() {{ $(legacy::sfn)(); }}\n$(legacy::Mine) gm;\n"
        );
        let r = run(tag, &[("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", &m)], &one("m.cpp"), "");
        eprintln!("PROBE {tag}:\n{}", r.summary());
        assert!(r.stays("legacy::sfn") && !r.stays("legacy::Mine"), "{tag}: {}", r.summary());
    }
}

/// Empty at file scope, a mover inside `other` (and the reverse).
#[test]
fn zze_q1_empty_inclusion_other_view() {
    for (tag, a, b) in [
        ("zze_emptyfs_other_mover", "", "struct Y {};"),
        ("zze_moverfs_other_empty", "struct Y {};", ""),
    ] {
        let fs_use = if a.is_empty() { "" } else { "$(legacy::Y) g1;\n" };
        let ot_use = if b.is_empty() { "" } else { "other::legacy::Y g2;\n" };
        let m = format!(
            "#define DECL {a}\n#include \"x.h\"\n#undef DECL\n#define DECL {b}\nnamespace other {{\n#include \"x.h\"\n}}\n\
             namespace legacy {{\nstruct Mine {{}};\n}}\n{fs_use}{ot_use}$(legacy::Mine) gm;\n"
        );
        let files = [("x.h", "namespace legacy {\nDECL\n}\n"), ("m.cpp", m.as_str())];
        let fx = Fixture::build(&format!("{tag}_raw"), &files, &one("m.cpp"));
        let out = fold_once(&fx, "", &[]);
        let mut s = dump_views(&fx);
        if let Ok(out) = &out {
            for (f, p) in &out.file_parts {
                for b in &p.blocks {
                    let _ = writeln!(s, "{}@{} {:?} refusals={:?}", String::from_utf8_lossy(f).rsplit('/').next().unwrap(), b.open_offset, b.disposition, b.refusals.iter().map(|r| (r.kind, r.pins.len())).collect::<Vec<_>>());
                }
            }
        } else {
            let _ = writeln!(s, "fold error: {out:?}", out = out.as_ref().err());
        }
        eprintln!("PROBE {tag}:\n{s}");
        let r = run(tag, &files, &one("m.cpp"), "");
        eprintln!("PROBE {tag} rounds:\n{}", r.summary());
    }
}

// ===================================================================================
// Q1: `#pragma once` / include guards with a second inclusion under another namespace.

#[test]
fn zze_q1_once_guard_other_namespace() {
    let once = "#pragma once\nnamespace legacy {\nstruct Y {};\n}\n";
    let guard_out = "#ifndef X_H\n#define X_H\nnamespace legacy {\nstruct Y {};\n}\n#endif\n";
    let guard_in = "namespace legacy {\n#ifndef X_H\n#define X_H\nstruct Y {};\n#endif\n}\n";
    let mut fails = Vec::new();
    for (hname, x) in [("once", once), ("guard_out", guard_out), ("guard_in", guard_in)] {
        // One TU: file scope first, `other` second (second empty).
        let tag = format!("zze_{hname}_fs_then_other");
        let m = "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\n$(legacy::Y) g1;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";
        match std::panic::catch_unwind(|| run(&tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "").summary()) {
            Ok(s) => eprintln!("PROBE {tag}: OK\n{s}"),
            Err(_) => fails.push(tag.clone()),
        }
        // One TU: `other` first, file scope second (second empty).
        let tag = format!("zze_{hname}_other_then_fs");
        let m = "namespace other {\n#include \"x.h\"\n}\n#include \"x.h\"\nother::legacy::Y g2;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";
        match std::panic::catch_unwind(|| run(&tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "").summary()) {
            Ok(s) => eprintln!("PROBE {tag}: OK\n{s}"),
            Err(_) => fails.push(tag.clone()),
        }
        // Two TUs: a.cpp `other` first then file scope; b.cpp file scope.
        let tag = format!("zze_{hname}_two_tus");
        let a = "namespace other {\n#include \"x.h\"\n}\n#include \"x.h\"\nother::legacy::Y g2;\n";
        let b = "#include \"x.h\"\n$(legacy::Y) g1;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n";
        match std::panic::catch_unwind(|| {
            run(&tag, &[("x.h", x), ("a.cpp", a), ("b.cpp", b)], &[("a.cpp", &[][..]), ("b.cpp", &[][..])], "").summary()
        }) {
            Ok(s) => eprintln!("PROBE {tag}: OK\n{s}"),
            Err(_) => fails.push(tag.clone()),
        }
    }
    assert!(fails.is_empty(), "{fails:#?}");
}

// ===================================================================================
// Q1: one header through two paths (symlink, `..` alias, symlinked -I directory).

#[test]
fn zze_q1_symlink_view() {
    set_links(&[("y.h", "x.h")]);
    let r = run(
        "zze_symlink_view",
        &[
            ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
            ("m.cpp", "#include \"x.h\"\nnamespace other {\n#include \"y.h\"\n}\n$(legacy::Y) g1;\nother::legacy::Y g2;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n"),
        ],
        &one("m.cpp"),
        "",
    );
    eprintln!("PROBE zze_symlink_view:\n{}\n{}", dump_views(&r.fx), r.summary());
}

#[test]
fn zze_q1_dotdot_alias_view() {
    let r = run(
        "zze_dotdot_view",
        &[
            ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
            ("sub/k.h", "\n"),
            ("m.cpp", "#include \"x.h\"\nnamespace other {\n#include \"sub/../x.h\"\n}\n$(legacy::Y) g1;\nother::legacy::Y g2;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n"),
        ],
        &one("m.cpp"),
        "",
    );
    eprintln!("PROBE zze_dotdot_view:\n{}\n{}", dump_views(&r.fx), r.summary());
}

#[test]
fn zze_q1_symlinked_include_dir_two_tus() {
    set_links(&[("inc", ".")]);
    let r = run(
        "zze_incdir_view",
        &[
            ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
            ("a.cpp", "#include \"x.h\"\n$(legacy::Y) g1;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n"),
            ("b.cpp", "namespace other {\n#include <inc/x.h>\n}\nother::legacy::Y g2;\n"),
        ],
        &[("a.cpp", &[][..]), ("b.cpp", &[][..])],
        "",
    );
    eprintln!("PROBE zze_incdir_view:\n{}\n{}", dump_views(&r.fx), r.summary());
}

#[test]
fn zze_q1_symlink_pragma_once() {
    set_links(&[("y.h", "x.h")]);
    let r = run(
        "zze_symlink_once",
        &[
            ("x.h", "#pragma once\nnamespace legacy {\nstruct Y {};\n}\n"),
            ("m.cpp", "#include \"x.h\"\n#include \"y.h\"\n$(legacy::Y) g1;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n"),
        ],
        &one("m.cpp"),
        "",
    );
    eprintln!("PROBE zze_symlink_once:\n{}\n{}", dump_views(&r.fx), r.summary());
}

// ===================================================================================
// Q1: a view outside `--from` reached only through a macro naming the header.

#[test]
fn zze_q1_macro_include_other_view() {
    for (tag, files) in [
        (
            "zze_macro_inc_one_tu",
            vec![
                ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
                ("m.cpp", "#define XH \"x.h\"\n#include \"x.h\"\nnamespace other {\n#include XH\n}\n$(legacy::Y) g1;\nother::legacy::Y g2;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n"),
            ],
        ),
        (
            "zze_macro_inc_dep_macro",
            vec![
                ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
                ("dep/inc.h", "#define XH <x.h>\n"),
                ("m.cpp", "#include \"inc.h\"\n#include XH\nnamespace other {\n#include XH\n}\n$(legacy::Y) g1;\nother::legacy::Y g2;\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n"),
            ],
        ),
    ] {
        let r = run(tag, &files, &one("m.cpp"), "");
        eprintln!("PROBE {tag}:\n{}", r.summary());
        assert_eq!(r.dispositions("x.h"), [STAY], "{tag}: {}", r.summary());
    }
}

// ===================================================================================
// Q1: the one-text guard. Escapes: a nested / inline namespace that a macro opens in one
// inclusion only.

#[test]
fn zze_q1_one_text_nested_ns_macro_escape() {
    for (tag, open) in [("zze_nested_macro_ns", "namespace inner {"), ("zze_inline_macro_ns", "inline namespace inner {")] {
        let m = format!(
            "#include \"d.h\"\n#define NS_OPEN\n#define NS_CLOSE\n#include \"x.h\"\n#undef NS_OPEN\n#undef NS_CLOSE\n\
             #define NS_OPEN {open}\n#define NS_CLOSE }}\n#include \"x.h\"\n\
             int f($(legacy::Y) &y) {{ return y.v; }}\nint g($(legacy::inner::Y) &y) {{ return y.v; }}\n\
             namespace legacy {{\nstruct Mine {{}};\n}}\n$(legacy::Mine) gm;\n"
        );
        let files = [
            ("dep/d.h", "namespace legacy {\nstruct Y;\n}\n"),
            ("x.h", "namespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n"),
            ("m.cpp", m.as_str()),
        ];
        let fx = Fixture::build(&format!("{tag}_raw"), &files, &one("m.cpp"));
        eprintln!("PROBE {tag} views:\n{}", dump_views(&fx));
        let r = run(tag, &files, &one("m.cpp"), "");
        eprintln!("PROBE {tag}:\n{}", r.summary());
    }
}

/// Fires on a valid input? Two entities in one declaration.
#[test]
fn zze_q1_one_text_guard_valid_inputs() {
    for (tag, h, uses, policy) in [
        ("zze_two_declarators", "namespace legacy {\nint a, b;\nstruct Other {};\n}\n", "int ga = $(legacy::a);\nint gb = $(legacy::b);\n$(legacy::Other) go;\n", "stay legacy::a\n"),
        ("zze_struct_and_var", "namespace legacy {\nstruct S { int v; } s;\nstruct Other {};\n}\n", "$(legacy::S) gs;\nint gv = $(legacy::s).v;\n$(legacy::Other) go;\n", "stay legacy::S\n"),
        ("zze_typedef_struct", "namespace legacy {\ntypedef struct T0 { int v; } T1;\nstruct Other {};\n}\n", "$(legacy::T0) g0;\n$(legacy::T1) g1;\n$(legacy::Other) go;\n", "stay legacy::T1\n"),
    ] {
        let c = format!("#include \"h.h\"\n{uses}");
        let r = run(tag, &[("h.h", h), ("c.cpp", &c)], &one("c.cpp"), policy);
        eprintln!("PROBE {tag}:\n{}", r.summary());
    }
}

// ===================================================================================
// Q2: the WB4 tie.

#[test]
fn zze_q2_friend_class_chain() {
    let h = "namespace legacy {\nstruct A { friend class B; };\nstruct B { friend class C; };\nstruct C { friend class D; };\n\
             struct D { friend class E; };\nstruct E {};\nstruct Other {};\n}\n";
    let c = "#include \"h.h\"\n$(legacy::A) ga;\n$(legacy::B) gb;\n$(legacy::C) gc;\n$(legacy::D) gd;\n$(legacy::E) ge;\n$(legacy::Other) go;\n";
    for (tag, policy) in [("zze_chain_pin_a", "stay legacy::A\n"), ("zze_chain_pin_e", "stay legacy::E\n"), ("zze_chain_none", "")] {
        let r = run(tag, &[("h.h", h), ("c.cpp", c)], &one("c.cpp"), policy);
        let st: Vec<bool> = ["legacy::A", "legacy::B", "legacy::C", "legacy::D", "legacy::E", "legacy::Other"].iter().map(|n| r.stays(n)).collect();
        eprintln!("PROBE {tag}: stays A..E,Other = {st:?}\n{}", r.summary());
    }
}

/// Tie seen in one observer only (include order), shards in both orders.
#[test]
fn zze_q2_tie_order_independent() {
    let files = [
        ("h1.h", "namespace legacy {\nstruct Mine { friend class Bar; private: int p = 3; };\n}\n"),
        ("h2.h", "namespace legacy {\nclass Bar { public: int get(); };\nstruct Other {};\n}\n"),
        ("a.cpp", "#include \"h1.h\"\n#include \"h2.h\"\nint $(legacy::Bar)::get() { return $(legacy::Mine){}.p; }\n$(legacy::Other) go;\n"),
        ("b.cpp", "#include \"h2.h\"\n#include \"h1.h\"\nint gb = $(legacy::Bar){}.get();\n"),
    ];
    let mut outs = Vec::new();
    for (tag, obs) in [
        ("zze_tie_ab", vec![("a.cpp", &[][..]), ("b.cpp", &[][..])]),
        ("zze_tie_ba", vec![("b.cpp", &[][..]), ("a.cpp", &[][..])]),
    ] {
        for policy in ["stay legacy::Bar\n", "stay legacy::Mine\n", ""] {
            let r = run(tag, &files, &obs, policy);
            outs.push((policy, r.stays("legacy::Bar"), r.stays("legacy::Mine"), r.stays("legacy::Other"), r.reasons("legacy::Mine"), r.reasons("legacy::Bar")));
        }
    }
    eprintln!("PROBE zze_tie_order: {outs:#?}");
    assert_eq!(outs[0..3], outs[3..6]);
}

// ===================================================================================
// Q3: the `outside` list.

#[test]
fn zze_q3_outside_shapes() {
    let mut fails = Vec::new();
    let cases: Vec<(&str, Vec<(&str, &str)>, &str)> = vec![
        (
            "zze_out_local_class_stay",
            vec![
                ("h.h", "namespace legacy {\nstruct C { int f(); };\nstruct Other {};\n}\n"),
                ("c.cpp", "#include \"h.h\"\nint $(legacy::C)::f() { struct L { int v = 1; }; auto l = [] { return 2; }; return L{}.v + l(); }\n$(legacy::Other) go;\nint gc = $(legacy::C){}.f();\n"),
            ],
            "stay legacy::C\n",
        ),
        (
            "zze_out_local_class_move",
            vec![
                ("h.h", "namespace legacy {\nstruct C { int f(); };\nstruct Other {};\n}\n"),
                ("c.cpp", "#include \"h.h\"\nint $(legacy::C)::f() { struct L { int v = 1; }; auto l = [] { return 2; }; return L{}.v + l(); }\n$(legacy::Other) go;\nint gc = $(legacy::C){}.f();\n"),
            ],
            "",
        ),
        (
            "zze_out_lambda_var_stay",
            vec![
                ("h.h", "namespace legacy {\nextern int v;\nstruct Other {};\n}\n"),
                ("c.cpp", "#include \"h.h\"\nint $(legacy::v) = [] { struct Q { int q = 4; }; return Q{}.q; }();\n$(legacy::Other) go;\n"),
            ],
            "stay legacy::v\n",
        ),
        (
            "zze_out_lambda_var_move",
            vec![
                ("h.h", "namespace legacy {\nextern int v;\nstruct Other {};\n}\n"),
                ("c.cpp", "#include \"h.h\"\nint $(legacy::v) = [] { struct Q { int q = 4; }; return Q{}.q; }();\n$(legacy::Other) go;\n"),
            ],
            "",
        ),
        (
            "zze_in_block_local_entities_mixed",
            vec![
                ("h.h", "namespace legacy {\ninline int f() { struct L { int v = 1; }; auto l = [] { struct M { int m = 2; }; return M{}.m; }; return L{}.v + l(); }\nvoid sfn();\nstruct Mine {};\n}\n"),
                ("c.cpp", "#include \"h.h\"\nint gf = $(legacy::f)();\nvoid u() { $(legacy::sfn)(); }\n$(legacy::Mine) gm;\n"),
            ],
            "",
        ),
        (
            "zze_unnamed_in_legacy_mixed",
            vec![
                ("h.h", "namespace legacy {\nnamespace {\nstruct U { int v = 3; };\n}\nstruct Mine { U u; };\nvoid sfn();\n}\n"),
                ("c.cpp", "#include \"h.h\"\nvoid u() { $(legacy::sfn)(); }\n$(legacy::Mine) gm;\nint gu = gm.u.v;\n"),
            ],
            "",
        ),
        (
            "zze_out_extern_cpp",
            vec![
                ("h.h", "namespace legacy {\nstruct C { int f(); };\nstruct Other {};\n}\n"),
                ("c.cpp", "#include \"h.h\"\nextern \"C++\" {\nint $(legacy::C)::f() { return 1; }\n}\n$(legacy::Other) go;\n"),
            ],
            "stay legacy::C\n",
        ),
        (
            "zze_out_fn_template_local",
            vec![
                ("h.h", "namespace legacy {\ntemplate <class T> int tf(T);\nstruct Other {};\n}\n"),
                ("c.cpp", "#include \"h.h\"\ntemplate <class T> int $(legacy::tf)(T) { struct L { int v = 5; }; return L{}.v; }\nint gt = $(legacy::tf)(1);\n$(legacy::Other) go;\n"),
            ],
            "stay legacy::tf\n",
        ),
        (
            "zze_out_dep_class_member_def",
            vec![
                ("dep/r.h", "namespace legacy {\nstruct R { int f(); };\n}\n"),
                ("c.cpp", "#include \"r.h\"\nint legacy::R::f() { struct L { int v = 1; }; return L{}.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n"),
            ],
            "",
        ),
    ];
    for (tag, files, policy) in &cases {
        match std::panic::catch_unwind(|| run(tag, files, &one("c.cpp"), policy).summary()) {
            Ok(s) => eprintln!("PROBE {tag}: OK\n{s}"),
            Err(_) => fails.push(*tag),
        }
    }
    assert!(fails.is_empty(), "{fails:?}");
}

// ===================================================================================
// Sanity: the common BEGIN/END macro pattern for the root opening.

#[test]
fn zze_begin_end_macro_root() {
    for (tag, mac_file) in [("zze_begin_owned", "ns.h"), ("zze_begin_dep", "dep/ns.h")] {
        let r = run(
            tag,
            &[
                (mac_file, "#define LEGACY_BEGIN namespace legacy {\n#define LEGACY_END }\n"),
                ("x.h", "#include \"ns.h\"\nLEGACY_BEGIN\nvoid sfn();\nstruct Y {};\nLEGACY_END\n"),
                ("c.cpp", "#include \"x.h\"\nvoid u() { $(legacy::sfn)(); }\n$(legacy::Y) gy;\n"),
            ],
            &one("c.cpp"),
            "",
        );
        eprintln!("PROBE {tag}:\n{}", r.summary());
    }
}

/// A friend-first function of a class written only outside every opening (an explicit
/// specialisation at file scope): the tie's `outside` extension (G5).
#[test]
fn zze_q3_friend_in_outside_specialisation() {
    for (tag, policy) in [("zze_out_spec_friend_s2", ""), ("zze_out_spec_friend_stay", "stay legacy::P\n")] {
        let r = run(
            tag,
            &[
                ("h.h", "namespace legacy {\ntemplate <class T> struct P {};\nstruct Other {};\n}\n"),
                (
                    "c.cpp",
                    "#include \"h.h\"\ntemplate <> struct $(legacy::P|legacy::P<int>)<int> { friend void fp(P); };\n\
                     void u() { fp($(legacy::P|legacy::P<int>)<int>{}); }\n$(legacy::Other) go;\n",
                ),
            ],
            &one("c.cpp"),
            policy,
        );
        eprintln!("PROBE {tag}:\n{}", r.summary());
        assert!(r.stays("legacy::P") && r.stays("legacy::P<int>") && !r.stays("legacy::Other"), "{tag}: {}", r.summary());
    }
}

/// Raw one-round dump: views, blocks, refusals (pin counts), members per opening.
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
                    let _ = writeln!(s, "members {}@{} path={:?} inc={} skipped={} {ms:?} barriers={:?}", String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap(), op.open_offset, op.namespace_path.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>(), op.in_included_root, op.has_skipped_group, op.barriers.iter().map(|b| (b.lo, b.hi, b.kind)).collect::<Vec<_>>());
                }
                let outs: Vec<String> = f.outside.iter().map(|k| by_key.get(k).map_or("?".to_owned(), |n| (*n).clone())).collect();
                if !outs.is_empty() { let _ = writeln!(s, "outside {}: {outs:?}", String::from_utf8_lossy(&blob.file).rsplit('/').next().unwrap()); }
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

#[test]
fn zze_raw_dumps() {
    let guard_in = "namespace legacy {\n#ifndef X_H\n#define X_H\nstruct Y {};\n#endif\n}\n";
    let x = "namespace legacy {\nDECL\n}\n";
    let cases: Vec<(&str, Vec<(&str, &str)>, Vec<(&str, &[&str])>)> = vec![
        ("zzr_guard_in_fs_then_other", vec![("x.h", guard_in), ("m.cpp", "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\nlegacy::Y g1;\n")], vec![("m.cpp", &[][..])]),
        ("zzr_guard_in_other_then_fs", vec![("x.h", guard_in), ("m.cpp", "namespace other {\n#include \"x.h\"\n}\n#include \"x.h\"\nother::legacy::Y g2;\n")], vec![("m.cpp", &[][..])]),
        ("zzr_emptyfs_other_mover", vec![("x.h", x), ("m.cpp", "#define DECL\n#include \"x.h\"\n#undef DECL\n#define DECL struct Y {};\nnamespace other {\n#include \"x.h\"\n}\nother::legacy::Y g2;\n")], vec![("m.cpp", &[][..])]),
        ("zzr_moverfs_other_empty", vec![("x.h", x), ("m.cpp", "#define DECL struct Y {};\n#include \"x.h\"\n#undef DECL\n#define DECL\nnamespace other {\n#include \"x.h\"\n}\nlegacy::Y g1;\n")], vec![("m.cpp", &[][..])]),
        ("zzr_empty_ns_two_views", vec![("x.h", "namespace legacy {\n}\n"), ("m.cpp", "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\n")], vec![("m.cpp", &[][..])]),
        ("zzr_using_only_two_views", vec![("x.h", "namespace legacy {\nusing T = int;\n}\n"), ("m.cpp", "#include \"x.h\"\nnamespace other {\n#include \"x.h\"\n}\nlegacy::T a;\nother::legacy::T b;\n")], vec![("m.cpp", &[][..])]),
    ];
    for (tag, files, obs) in &cases {
        eprintln!("RAW {tag}:\n{}", raw(tag, files, obs, ""));
    }
}

/// The nested-namespace escape across two observers (`-D`), macro form and `#ifdef` form.
#[test]
fn zze_q1_one_text_nested_ns_two_tus() {
    let dep = ("dep/d.h", "namespace legacy {\nstruct Y;\n}\n");
    let xm = ("x.h", "#include \"cfg.h\"\nnamespace legacy {\nNS_OPEN\nstruct Y { int v; };\nNS_CLOSE\n}\n");
    let cfg = ("cfg.h", "#ifdef V2\n#define NS_OPEN inline namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    let xi = ("x.h", "namespace legacy {\n#ifdef V2\ninline namespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n");
    let a = ("a.cpp", "#include \"d.h\"\n#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\nnamespace legacy {\nstruct Mine {};\n}\n$(legacy::Mine) gm;\n");
    let cfg_n = ("cfg.h", "#ifdef V2\n#define NS_OPEN namespace v2 {\n#define NS_CLOSE }\n#else\n#define NS_OPEN\n#define NS_CLOSE\n#endif\n");
    let xi_n = ("x.h", "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\n}\n");
    for (tag, files) in [("zze_nested_two_tus_macro", vec![dep, xm, cfg, a, b]), ("zze_nested_two_tus_ifdef", vec![dep, xi, a, b]), ("zze_nested_two_tus_macro_noninline", vec![dep, xm, cfg_n, a, b]), ("zze_nested_two_tus_ifdef_noninline", vec![dep, xi_n, a, b])] {
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &["-DV2"][..])];
        eprintln!("RAW {tag}:\n{}", raw(&format!("{tag}_raw"), &files, &obs, ""));
        let res = std::panic::catch_unwind(|| run(tag, &files, &obs, "").summary());
        eprintln!("PROBE {tag}: {}", if res.is_ok() { "OK" } else { "FAILED" });
    }
}

/// The same escape with no dependency: only a `stay legacy::Y` policy entry.
#[test]
fn zze_q1_one_text_nested_ns_policy() {
    let xi_n = ("x.h", "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct Z {};\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n$(legacy::Z) gz;\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n");
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &["-DV2"][..])];
    let r = run("zze_nested_policy", &[xi_n, a, b], &obs, "stay legacy::Y\n");
    eprintln!("PROBE zze_nested_policy:\n{}", r.summary());
}

/// Both readings pinned: does the block still wrap inside the nested opening?
#[test]
fn zze_q1_one_text_nested_ns_both_pinned() {
    let xi_n = ("x.h", "namespace legacy {\n#ifdef V2\nnamespace v2 {\n#endif\nstruct Y { int v; };\n#ifdef V2\n}\n#endif\nstruct Z {};\n}\n");
    let a = ("a.cpp", "#include \"x.h\"\nint f($(legacy::Y) &y) { return y.v; }\n$(legacy::Z) gz;\n");
    let b = ("b.cpp", "#include \"x.h\"\nint g($(legacy::v2::Y) &y) { return y.v; }\n");
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &["-DV2"][..])];
    eprintln!("RAW zze_nested_both_pinned:\n{}", raw("zze_nested_both_pinned_raw", &[xi_n, a, b], &obs, "stay legacy::Y\nstay legacy::v2::Y\n"));
    let r = run("zze_nested_both_pinned", &[xi_n, a, b], &obs, "stay legacy::Y\nstay legacy::v2::Y\n");
    eprintln!("PROBE zze_nested_both_pinned:\n{}", r.summary());
}

/// Q4: a kind-3 fact written by the FR3 encoder (no `outside` list) read by FR4.
#[test]
fn zze_q4_fr3_members_bytes() {
    use slip_model::migrate::{MemberUnit, NamespaceOpening};
    let k = Digest([7u8; 32]);
    let f = MembersFact {
        openings: vec![NamespaceOpening {
            namespace_path: vec![b"legacy".to_vec()],
            is_inline: false,
            open_offset: 0,
            body_lo: 18,
            body_hi: 30,
            close_offset: 31,
            members: vec![MemberUnit { lo: 19, hi: 29, key: k }],
            barriers: Vec::new(),
            has_skipped_group: false,
            in_included_root: false,
        }],
        outside: Vec::new(),
    };
    let fr4 = f.to_bytes();
    assert_eq!(*fr4.last().unwrap(), 0, "empty outside list is one 0 byte");
    let fr3 = &fr4[..fr4.len() - 1];
    let r = MembersFact::from_bytes(fr3);
    eprintln!("PROBE zze_q4: FR3 bytes -> {r:?}");
    assert!(r.is_err());
}
