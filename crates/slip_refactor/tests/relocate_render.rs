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
