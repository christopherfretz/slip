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

pub(crate) mod common;

use common::{oracle, proc, verify_cli};

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use slip_kiln::ParseOptions;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileId;
use slip_kiln::tree::Tree;
use slip_model::migrate::{
    BarrierKind, BlockDecision, BlockDisposition, BlockRefusalKind, FACT_KIND_LOOKUP_HOLDS,
    FACT_KIND_MEMBERS, FACT_KIND_OWNERSHIP, HoldRow, LookupHoldsFact, MembersFact, MigrateRule,
    OwnershipFact, Policy, PolicyKind, RouteKind as HoldRouteKind, StayReason, UnitRef,
    UnnamedUnit,
};
use slip_model::transform::{FileClass, Ownership};
use slip_model::{Digest, Shard};
use slip_reduce::Shards;
use slip_reduce::fold::{Derived, FoldError, FoldOptions, FoldOutput, Wraps, fold};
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

pub(crate) struct Fixture {
    tree: Tree,
    store: Store,
    shards: BuiltShards,
    files_map: BTreeMap<Vec<u8>, Vec<u8>>,
    extracted: Vec<ObserverFacts>,
    /// `(relative path, pre image, marks)` per file.
    sources: Vec<(String, String, Vec<Mark>)>,
    /// The ownership the map ran with; the fold checks completeness against it.
    ownership: Ownership,
    /// The migration rule used for extract, fold, render, and verify.
    rule: MigrateRule,
    /// The observers (main file, extra words) and the standard: the engine oracle
    /// parses them again (WP-249 item 6).
    observers: Vec<(String, Vec<String>)>,
    std: String,
    /// WP-245 (DU-1): every owned-file reference found through a using-directive path,
    /// from Kiln's written references (`du1`).
    du: du1::Collected,
    _tree_parent: case_scratch::Scratch,
}

type ExtractFailure = (Tree, case_scratch::Scratch, String);

impl Fixture {
    fn build(name: &str, files: &[(&str, &str)], observers: &[(&str, &[&str])]) -> Fixture {
        Fixture::build_std(name, files, observers, "c++20")
    }

    fn build_std(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        std: &str,
    ) -> Fixture {
        Fixture::try_build_std(name, files, observers, std)
            .unwrap_or_else(|(_tree, _scratch, e)| panic!("{name}: {e}"))
    }

    fn build_rule(
        name: &str,
        r: &MigrateRule,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
    ) -> Fixture {
        Fixture::try_build_rule(name, r, files, observers, "c++20")
            .unwrap_or_else(|(_tree, _scratch, e)| panic!("{name}: {e}"))
    }

    /// [`Fixture::build`], with an extract that fails closed returned as `Err`.
    fn try_build(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
    ) -> Result<Fixture, ExtractFailure> {
        Fixture::try_build_std(name, files, observers, "c++20")
    }

    fn try_build_std(
        name: &str,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        std: &str,
    ) -> Result<Fixture, ExtractFailure> {
        Fixture::try_build_rule(name, &rule(), files, observers, std)
    }

    fn try_build_rule(
        name: &str,
        r_rule: &MigrateRule,
        files: &[(&str, &str)],
        observers: &[(&str, &[&str])],
        std: &str,
    ) -> Result<Fixture, ExtractFailure> {
        let sources: Vec<(String, String, Vec<Mark>)> = files
            .iter()
            .map(|&(rel, src)| {
                let (pre, marks) = strip_marks(src);
                (rel.to_owned(), pre, marks)
            })
            .collect();
        let owned_files: Vec<(&str, &[u8])> =
            sources.iter().map(|(p, s, _)| (p.as_str(), s.as_bytes())).collect();
        let tree_parent =
            case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
        let tree = Tree::new(&tree_parent, name, &owned_files).expect("create tree");
        let root_str = tree.root().to_string_lossy().into_owned();
        let rebuilt = if tree.root().join("gen").is_dir() {
            vec![format!("{root_str}/gen").into_bytes()]
        } else {
            Vec::new()
        };
        let ownership = Ownership {
            owned: vec![root_str.as_bytes().to_vec()],
            readonly: vec![format!("{root_str}/dep").into_bytes()],
            rebuilt,
        };
        let mut files_map = BTreeMap::new();
        for (rel, src, _) in &sources {
            files_map.insert(format!("{root_str}/{rel}").into_bytes(), src.as_bytes().to_vec());
        }
        let mut store = Store::default();
        let mut items = Vec::new();
        let mut extracted = Vec::new();
        let mut du = du1::Collected::default();
        for &(main, extra_args) in observers {
            let obs = tree.observer(main, std, extra_args);
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.odr_uses = true;
            opts.written = true;
            let r = r_rule.clone();
            let own = ownership.clone();
            let obs_c = obs.clone();
            let (mut shard, obs_res) = std::thread::Builder::new()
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
                            (
                                extract_facts(unit, &r, &own, &subject_path),
                                du1::collect(unit, &r, &own),
                            )
                        },
                    )
                })
                .expect("spawn thread")
                .join()
                .expect("join thread")
                .expect("parse observer");
            let (facts, du_obs) = obs_res.expect("unit produced");
            let facts = match facts {
                Ok(facts) => facts,
                Err(e) => return Err((tree, tree_parent, e)),
            };
            du.merge(du_obs);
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
            rule: r_rule.clone(),
            observers: observers
                .iter()
                .map(|&(m, a)| (m.to_owned(), a.iter().map(|&w| w.to_owned()).collect()))
                .collect(),
            std: std.to_owned(),
            du,
            _tree_parent: tree_parent,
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
    /// The engine's image of the converged basis (WP-249 item 6), when it applied.
    engine: Option<EngineRun>,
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

fn clang(cc: &oracle::Oracle, dir: &Path, main: &str, args: &[&str]) -> (bool, String) {
    let o = cc
        .compile()
        .args(["-std=c++20", "-fsyntax-only", "-Wno-everything"])
        .args(args)
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .arg(dir.join(main))
        .output()
        .expect("run clang++");
    (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[allow(dead_code, reason = "used by the CLI verifier fixture")]
pub(crate) fn clang_main_syntax(dir: &Path, main: &str) -> (bool, String) {
    clang(oracle::oracle(), dir, main, &[])
}

/// One object's external symbols (WP-249 FR3, SF-1): each demangled name and its
/// `llvm-nm` type letter, upper case for a defined symbol (`T`, `D`, `B`, `R`, `W`,
/// `V`, …), `U`, `w` or `v` for an undefined one ([`is_undefined`]), `u` for a
/// unique global (a static local of an inline function). Local symbols (`t`, `d`,
/// `b`, `r`, … of internal linkage) are left out: two of one name in two
/// translation units are two entities by the language's own rule.
type Symbols = BTreeMap<String, char>;

/// Whether an `llvm-nm` type letter is an undefined symbol's.
fn is_undefined(t: char) -> bool {
    matches!(t, 'U' | 'w' | 'v')
}

/// The flags of every object the oracle compiles (WP-249 FR2, FR3): `-c -fPIC`, so
/// that one object is the compile check, a part of the shared object the link
/// check links and a part of the program whose exit is compared; and
/// `-fclang-abi-compat=17`, under which `llvm-nm-19 -C` demangles every name these
/// cases mangle (clang 18 and later mangle a requires-clause and a lambda in it as
/// `Q…` and `$_0`, which it does not demangle), so that every symbol is compared by
/// its name (re-check 2 SF-1: FR2 compared those by their number only).
const OBJECT_FLAGS: [&str; 5] =
    ["-std=c++20", "-Wno-everything", "-c", "-fPIC", "-fclang-abi-compat=17"];

/// [`clang`] compiling `main` to the object `obj` ([`OBJECT_FLAGS`]).
fn compile_object(
    cc: &oracle::Oracle,
    dir: &Path,
    main: &str,
    args: &[&str],
    obj: &Path,
) -> (bool, String) {
    std::fs::create_dir_all(obj.parent().unwrap()).unwrap();
    let o = cc
        .compile()
        .args(OBJECT_FLAGS)
        .args(args)
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .arg(dir.join(main))
        .arg("-o")
        .arg(obj)
        .output()
        .expect("run clang++");
    (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned())
}

/// The objects `objs/o{i}.o` of the observers `which` of the image in `dir`, each
/// compiled ([`compile_object`], with its own words) unless it is there already:
/// one `objs` holds one image's objects. The first failing compile's diagnostics.
fn ensure_objects(
    cc: &oracle::Oracle,
    dir: &Path,
    objs: &Path,
    observers: &[(String, Vec<String>)],
    which: &[usize],
) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::with_capacity(which.len());
    for &i in which {
        let (main, args) = &observers[i];
        let obj = objs.join(format!("o{i}.o"));
        if !obj.is_file() {
            let words: Vec<&str> = args.iter().map(String::as_str).collect();
            let (ok, diag) = compile_object(cc, dir, main, &words, &obj);
            if !ok {
                return Err(diag);
            }
        }
        files.push(obj);
    }
    Ok(files)
}

/// Links `objs` as the shared object `out` (WP-249 FR1, SF-3: a shared object needs
/// no `main`, so every case links); clang's diagnostics when it does not. Undefined
/// references are allowed (a case's declarations it never defines); a duplicate
/// definition is still an error. No strict (`--no-undefined`) link (WP-249 fix round
/// 4, re-check 3 N-1): a reference no object defines after the edit that one did
/// before is a symbol [`mapped_check`] finds with another pattern, so a strict link
/// rejected nothing the mapped check accepts.
fn link_objects(cc: &oracle::Oracle, objs: &[PathBuf], out: &Path) -> Result<(), String> {
    let o = cc.link().arg("-shared").args(objs).arg("-o").arg(out).output().expect("run clang++");
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).into_owned()) }
}

/// The exit status of the program `exe` linked from `objs` (WP-249 FR3, SF-2: the
/// oracle's objects, not a compile of the sources again); `None` when it does not
/// link or is killed.
fn program_exit(cc: &oracle::Oracle, objs: &[PathBuf], exe: &Path) -> Option<i32> {
    let o = cc.link().args(objs).arg("-o").arg(exe).output().expect("run clang++");
    if !o.status.success() {
        return None;
    }
    proc::built(exe).status().ok().and_then(|s| s.code())
}

/// Every object's [`Symbols`], from one `llvm-nm-19 -C -A` run over all of them
/// (each line names its object).
fn nm_objects(objs: &[PathBuf]) -> Vec<Symbols> {
    let mut out = vec![Symbols::new(); objs.len()];
    if objs.is_empty() {
        return out;
    }
    let nm = oracle::oracle()
        .tool(oracle::LlvmTool::Nm)
        .args(["-C", "-A", "--no-sort"])
        .args(objs)
        .output()
        .expect("run llvm-nm-19");
    assert!(nm.status.success(), "llvm-nm-19: {}", String::from_utf8_lossy(&nm.stderr));
    let prefixes: Vec<String> = objs.iter().map(|o| format!("{}: ", o.display())).collect();
    for line in String::from_utf8_lossy(&nm.stdout).lines() {
        let (i, rest) = prefixes
            .iter()
            .enumerate()
            .find_map(|(i, p)| line.strip_prefix(p.as_str()).map(|r| (i, r)))
            .unwrap_or_else(|| panic!("llvm-nm-19: a line of no object: {line}"));
        let Some((name, t)) = nm_line(rest) else { continue };
        // A name both defined and undefined (never in one object) counts as defined.
        let e = out[i].entry(name.to_owned()).or_insert(t);
        if is_undefined(*e) {
            *e = t;
        }
    }
    out
}

/// One `llvm-nm` line (`<address> <type> <name>`, the address blank for an
/// undefined symbol): the name and type of an external symbol, `None` for a local.
fn nm_line(line: &str) -> Option<(&str, char)> {
    let rest = if line.starts_with(' ') { line.trim_start() } else { line.split_once(' ')?.1 };
    let (ty, name) = rest.split_once(' ')?;
    let mut ty = ty.chars();
    let (Some(t), None) = (ty.next(), ty.next()) else { return None };
    (t.is_ascii_uppercase() || matches!(t, 'w' | 'v' | 'u')).then_some((name, t))
}

/// What the link oracle reads of a case's policy (WP-249 FR3, SF-1): the targets
/// of its `stay` lines, whose names are never mapped, and of its `moves` lines,
/// which may map a name the pre image declares only (it overrides S2). Only the
/// targets that bound a unit: a `stay` that binds none keeps nothing. A target given
/// by unit id (`@<hex>`) is read as the names of the units it bound (fix round 4,
/// re-check 3 N-2).
#[derive(Clone, Debug, Default)]
struct OraclePolicy {
    stays: Vec<String>,
    moves: Vec<String>,
}

impl OraclePolicy {
    /// The `stay` targets of a hand-made image's policy text, all taken as bound.
    fn stays(policy: &str) -> OraclePolicy {
        let stays = policy_stays(policy).into_iter().map(str::to_owned).collect();
        OraclePolicy { stays, moves: Vec::new() }
    }

    /// The targets the fold bound ([`FoldOutput::bindings`]). A unit-id target is
    /// each bound unit's name (its ownership entity's, without a parameter list:
    /// the name and every overload of it, never fewer). A unit no entity names is
    /// a TU-local stayer (`local_kept`), whose symbols are local and never read;
    /// any other panics: the oracle never drops a target it cannot name.
    fn of(out: &FoldOutput, fx: &Fixture) -> OraclePolicy {
        let mut p = OraclePolicy::default();
        let mut by_key: Option<BTreeMap<Digest, String>> = None;
        for b in out.bindings.iter().filter(|b| !b.units.is_empty()) {
            let t = b.entry.target.trim_start_matches("::");
            let targets: Vec<String> = if t.starts_with('@') {
                let names = by_key
                    .get_or_insert_with(|| fx.names().into_iter().map(|(n, k)| (k, n)).collect());
                let local: BTreeSet<Digest> = out
                    .stay_set
                    .local_kept
                    .iter()
                    .map(|l| slip_model::migrate::local_unit_key(&l.key, &l.file))
                    .collect();
                b.units
                    .iter()
                    .filter_map(|u| match names.get(u) {
                        Some(n) => Some(n.split('(').next().unwrap_or(n).to_owned()),
                        None if local.contains(u) => None,
                        None => panic!("the link oracle cannot name unit {u} of `{t}`"),
                    })
                    .collect()
            } else {
                vec![t.to_owned()]
            };
            match b.entry.kind {
                PolicyKind::Stay => p.stays.extend(targets),
                PolicyKind::Moves => p.moves.extend(targets),
                PolicyKind::AdlHook => {}
                // The oracle would have to keep every unit the allow-list leaves out.
                PolicyKind::Only => panic!("the link oracle does not read `only` entries"),
            }
        }
        p
    }
}

/// Whether `name` writes the qualified name `target` (a policy target, `ns::*` for
/// a namespace's members) at byte `i`: the next byte is not an identifier's.
fn writes_at(name: &[u8], i: usize, target: &str) -> bool {
    let t = target.strip_suffix("::*").unwrap_or(target).as_bytes();
    name[i..].starts_with(t)
        && name.get(i + t.len()).is_none_or(|&c| !(c.is_ascii_alphanumeric() || c == b'_'))
}

/// Whether a qualified name starts at byte `i` of `name`: at a name boundary, or
/// after a leading `::` (`decltype(::legacy::g(…))`), never inside `outer::legacy`.
fn starts_name(name: &[u8], i: usize) -> bool {
    let free = |k: usize| {
        k == 0 || !(name[k - 1].is_ascii_alphanumeric() || matches!(name[k - 1], b'_' | b':'))
    };
    free(i) || (i >= 2 && &name[i - 2..i] == b"::" && free(i - 2))
}

/// Whether `post` is `pre` with the rule applied to some of its qualified names
/// (WP-249 FR3, SF-1): the same bytes but where `pre` starts a qualified name with
/// `from::` ([`starts_name`]) and `post` writes `to::` there. Which ones is the
/// image's to say (a staying parameter type of a moving function keeps `from::`),
/// so each is tried; a name of a `stay` target (and every name inside it) keeps
/// `from::`, and a name already under `to` (when `to` is below `from`) is not
/// respelled.
fn is_variant(pre: &str, post: &str, from_q: &str, to_q: &str, stays: &[String]) -> bool {
    let (p, q) = (pre.as_bytes(), post.as_bytes());
    let mut seen = BTreeSet::new();
    let mut stack = vec![(0usize, 0usize)];
    while let Some((i, j)) = stack.pop() {
        if !seen.insert((i, j)) {
            continue;
        }
        if i == p.len() {
            if j == q.len() {
                return true;
            }
            continue;
        }
        if p[i..].starts_with(from_q.as_bytes())
            && q[j..].starts_with(to_q.as_bytes())
            && starts_name(p, i)
            && !p[i..].starts_with(to_q.as_bytes())
            && !stays.iter().any(|s| writes_at(p, i, s))
        {
            stack.push((i + from_q.len(), j + to_q.len()));
        }
        if q.get(j) == Some(&p[i]) {
            stack.push((i + 1, j + 1));
        }
    }
    false
}

/// A maximum matching of the left side to the right (each left index to one of its
/// candidates, no right name twice), by augmenting paths.
fn matching<'a>(cands: &[Vec<&'a str>]) -> Vec<Option<&'a str>> {
    fn assign<'a>(
        u: usize,
        cands: &[Vec<&'a str>],
        seen: &mut BTreeSet<&'a str>,
        owner: &mut BTreeMap<&'a str, usize>,
    ) -> bool {
        for &q in &cands[u] {
            if !seen.insert(q) {
                continue;
            }
            let prev = owner.get(q).copied();
            if prev.is_none_or(|v| assign(v, cands, seen, owner)) {
                owner.insert(q, u);
                return true;
            }
        }
        false
    }
    let mut owner = BTreeMap::new();
    for u in 0..cands.len() {
        assign(u, cands, &mut BTreeSet::new(), &mut owner);
    }
    let mut got = vec![None; cands.len()];
    for (q, u) in owner {
        got[u] = Some(q);
    }
    got
}

/// The mapped check (WP-249 FR2, FR3; its claim narrowed in fix round 4), per
/// object: the post image's objects hold the pre image's external symbols one for
/// one, each as it was or with the rule applied ([`is_variant`]), in the same
/// objects with the same `nm` types. Never mapped: a name no pre object defines (a
/// dependency's or one declared only, S1 and S2, unless a `moves` target names it),
/// a name `llvm-nm-19` left mangled, and a name of a `stay` target. The offending
/// names, or `None`.
///
/// What it sees is a symbol table per object: which names an object defines and
/// which it references, never which reference binds to which definition. So it
/// finds a definition renamed apart from a reference (a split), a reference to a
/// name no object referenced before (a rebinding into an object that had no such
/// reference: re-check 2's `l1`), and two names become one (a fold). It is blind
/// (named limits, `spec/migrate.md` §11.4; verify is the judge,
/// `rq_link_oracle_blind_to_rebinding_verify_rejects`) to:
/// - a reference rebound to a symbol the object already references elsewhere
///   (`p1`, `p6`): the table is the same before and after;
/// - whose definition an inline (COMDAT) symbol is: a dependency's inline function
///   emitted in an owned object counts as defined there, so its name is mapped
///   (`p2`);
/// - a type rebound inside a defined name: a parameter type that moved from a
///   dependency's `legacy::` type to its `acme::` type reads as the rule applied
///   (`p4`).
fn mapped_check(
    pre: &[Symbols],
    post: &[Symbols],
    (from, to): (&str, &str),
    policy: &OraclePolicy,
) -> Option<String> {
    fn patterns(objs: &[Symbols]) -> BTreeMap<&str, Vec<Option<char>>> {
        let mut m: BTreeMap<&str, Vec<Option<char>>> = BTreeMap::new();
        for (i, syms) in objs.iter().enumerate() {
            for (name, &t) in syms {
                m.entry(name.as_str()).or_insert_with(|| vec![None; objs.len()])[i] = Some(t);
            }
        }
        m
    }
    assert_eq!(pre.len(), post.len(), "one symbol table per object on both sides");
    let (pre_p, post_p) = (patterns(pre), patterns(post));
    let (from_q, to_q) = (format!("{from}::"), format!("{to}::"));
    let moves_named = |name: &str| {
        let b = name.as_bytes();
        (0..b.len()).any(|i| starts_name(b, i) && policy.moves.iter().any(|m| writes_at(b, i, m)))
    };
    let mut why = Vec::new();
    let mut unclaimed: BTreeSet<&str> = post_p.keys().copied().collect();
    let mut movable = Vec::new();
    for (&name, pat) in &pre_p {
        let defined = pat.iter().flatten().any(|&t| !is_undefined(t));
        if !name.starts_with("_Z") && name.contains(&from_q) && (defined || moves_named(name)) {
            movable.push(name);
        } else if post_p.get(name) == Some(pat) {
            unclaimed.remove(name);
        } else {
            why.push(format!("{name} (not mapped): pre {pat:?}, post {:?}", post_p.get(name)));
        }
    }
    let cands: Vec<Vec<&str>> = movable
        .iter()
        .map(|&p| {
            unclaimed
                .iter()
                .copied()
                .filter(|&q| {
                    post_p[q] == pre_p[p] && is_variant(p, q, &from_q, &to_q, &policy.stays)
                })
                .collect()
        })
        .collect();
    for (&p, q) in movable.iter().zip(matching(&cands)) {
        match q {
            Some(q) => {
                unclaimed.remove(q);
            }
            None => why.push(format!("{p} {:?}: no post symbol it maps to", pre_p[p])),
        }
    }
    for q in unclaimed {
        why.push(format!("{q} {:?}: only in the post image", post_p[q]));
    }
    (!why.is_empty())
        .then(|| format!("a symbol that does not correspond after mapping: {}", why.join("; ")))
}

/// The link verdict of an image (SF-3): what [`engine_oracle`] counts.
#[derive(Debug, PartialEq, Eq)]
enum Link {
    /// The pre image links, and the image's symbols are the pre image's with the
    /// rule applied ([`mapped_check`], whose named limits say what that does not
    /// show), so the image links too.
    Linked,
    /// The image does not compile, or its symbols are not the pre image's mapped
    /// (so it may not link where its pre image does): clang rejects the image.
    Rejected(String),
    /// The pre image does not link even allowing undefined symbols, as one object
    /// nor each observer alone: linking says nothing of the edit, and the compile
    /// verdict stands.
    NotJudged,
}

/// A pre image the link oracle reads (WP-249 FR3, SF-2): its directory, and the
/// key of its content ([`pre_key`]) under which it is built once per process.
struct PreImage<'a> {
    dir: &'a Path,
    key: Digest,
}

impl<'a> PreImage<'a> {
    /// The pre image in `dir`, whose files are `files` (path, bytes), read by
    /// `observers`.
    fn new<'f>(
        dir: &'a Path,
        files: impl IntoIterator<Item = (&'f str, &'f [u8])>,
        observers: &[(String, Vec<String>)],
    ) -> PreImage<'a> {
        PreImage { dir, key: pre_key(files, observers) }
    }

    /// A case's pre image in `dir` (its sources as written, its observers).
    fn of_case(dir: &'a Path, fx: &Fixture) -> PreImage<'a> {
        let files = fx.sources.iter().map(|(rel, pre, _)| (rel.as_str(), pre.as_bytes()));
        PreImage::new(dir, files, &fx.observers)
    }

    /// Runs `f` on this image's build ([`PreBuild`]), made if it is not there.
    fn with<R>(&self, f: impl FnOnce(&mut PreBuild, &Path) -> R) -> R {
        static CACHE_ROOT: std::sync::OnceLock<case_scratch::Scratch> = std::sync::OnceLock::new();
        static CACHE: std::sync::OnceLock<
            std::sync::Mutex<BTreeMap<Digest, std::sync::Arc<std::sync::Mutex<PreBuild>>>>,
        > = std::sync::OnceLock::new();
        let entry = {
            let mut c = CACHE
                .get_or_init(Default::default)
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            c.entry(self.key)
                .or_insert_with(|| {
                    let root = CACHE_ROOT.get_or_init(|| {
                        case_scratch::Scratch::from_root(common::work_root, "zz_link_cache")
                            .expect("allocate object cache")
                    });
                    let dir = root.join(self.key.to_string());
                    std::sync::Arc::new(std::sync::Mutex::new(PreBuild {
                        objs: dir,
                        ..PreBuild::default()
                    }))
                })
                .clone()
        };
        let mut b = entry.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        f(&mut b, self.dir)
    }
}

/// The key of a pre image: the oracle's flags, every file's path and bytes, and the
/// observers and their words, each length-prefixed. Two cases, or two runs of one
/// case, with one key build one pre image.
fn pre_key<'f>(
    files: impl IntoIterator<Item = (&'f str, &'f [u8])>,
    observers: &[(String, Vec<String>)],
) -> Digest {
    let mut b = Vec::new();
    let mut put = |bytes: &[u8]| {
        b.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        b.extend_from_slice(bytes);
    };
    for f in OBJECT_FLAGS {
        put(f.as_bytes());
    }
    for (rel, bytes) in files {
        put(rel.as_bytes());
        put(bytes);
    }
    for (main, words) in observers {
        put(main.as_bytes());
        put(&(words.len() as u64).to_le_bytes());
        for w in words {
            put(w.as_bytes());
        }
    }
    slip_model::hash::content_digest(&b)
}

/// What the oracle made of one pre image (WP-249 FR3, SF-2), once per process
/// whichever case or test asks ([`PreImage::with`]): the objects (in `objs`), their
/// symbols, its links and its program's exit status.
#[derive(Default)]
struct PreBuild {
    objs: PathBuf,
    /// Each observer's compile: clang's verdict and diagnostics.
    compiles: Option<Vec<(bool, String)>>,
    /// Each observer's object's symbols (empty for one that does not compile).
    syms: Option<Vec<Symbols>>,
    links: BTreeMap<Vec<usize>, Result<(), String>>,
    /// `None` until run; then the program's exit status, if it built and exited.
    #[allow(clippy::option_option, reason = "not run yet, and the run's own `Option`")]
    exit: Option<Option<i32>>,
}

impl PreBuild {
    /// Each observer's compile of the image in `dir` ([`compile_object`]).
    fn compiles(
        &mut self,
        cc: &oracle::Oracle,
        dir: &Path,
        observers: &[(String, Vec<String>)],
    ) -> &[(bool, String)] {
        let objs = &self.objs;
        self.compiles.get_or_insert_with(|| {
            observers
                .iter()
                .enumerate()
                .map(|(i, (main, args))| {
                    let words: Vec<&str> = args.iter().map(String::as_str).collect();
                    compile_object(cc, dir, main, &words, &objs.join(format!("o{i}.o")))
                })
                .collect()
        })
    }

    /// The objects of `which`, or `None` when one of them does not compile.
    fn objects(
        &mut self,
        cc: &oracle::Oracle,
        dir: &Path,
        observers: &[(String, Vec<String>)],
        which: &[usize],
    ) -> Option<Vec<PathBuf>> {
        let ok = which.iter().all(|&i| self.compiles(cc, dir, observers)[i].0);
        ok.then(|| which.iter().map(|i| self.objs.join(format!("o{i}.o"))).collect())
    }

    /// The symbols of the objects of `which` (each compiles).
    fn symbols(
        &mut self,
        cc: &oracle::Oracle,
        dir: &Path,
        observers: &[(String, Vec<String>)],
        which: &[usize],
    ) -> Vec<Symbols> {
        if self.syms.is_none() {
            let compiled: Vec<usize> =
                (0..observers.len()).filter(|&i| self.compiles(cc, dir, observers)[i].0).collect();
            let files: Vec<PathBuf> =
                compiled.iter().map(|i| self.objs.join(format!("o{i}.o"))).collect();
            let mut syms = vec![Symbols::new(); observers.len()];
            for (i, s) in compiled.into_iter().zip(nm_objects(&files)) {
                syms[i] = s;
            }
            self.syms = Some(syms);
        }
        let syms = self.syms.as_ref().unwrap();
        which.iter().map(|&i| syms[i].clone()).collect()
    }

    /// Whether the objects of `which` link ([`link_objects`]).
    fn link(
        &mut self,
        cc: &oracle::Oracle,
        dir: &Path,
        observers: &[(String, Vec<String>)],
        which: &[usize],
    ) -> Result<(), String> {
        if let Some(r) = self.links.get(which) {
            return r.clone();
        }
        let r = match self.objects(cc, dir, observers, which) {
            None => Err("the pre image does not compile".to_owned()),
            Some(files) => {
                let n = self.links.len();
                link_objects(cc, &files, &self.objs.join(format!("zz_link{n}.so")))
            }
        };
        self.links.insert(which.to_vec(), r.clone());
        r
    }

    /// The exit status of the program linked from every observer's object.
    fn exit(
        &mut self,
        cc: &oracle::Oracle,
        dir: &Path,
        observers: &[(String, Vec<String>)],
    ) -> Option<i32> {
        if self.exit.is_none() {
            let all: Vec<usize> = (0..observers.len()).collect();
            let e = self
                .objects(cc, dir, observers, &all)
                .and_then(|files| program_exit(cc, &files, &self.objs.join("zz_pre.out")));
            self.exit = Some(e);
        }
        self.exit.unwrap()
    }
}

/// Judges the image in `dir` (its objects in `objs`, compiled there if missing)
/// against its pre image (built once, [`PreImage`]) (WP-249 FR2, FR3, fix round 4):
/// where the pre image links (undefined symbols allowed, [`link_objects`]), the
/// image is rejected when [`mapped_check`] finds a symbol that does not correspond.
/// The image itself is not linked: its symbols are the pre image's relabelled one
/// for one, so it links where the pre image does. What that cannot see is
/// [`mapped_check`]'s.
/// Observers that are separate programs (each with its own definitions of one
/// name, so the pre image does not link as one object) are linked one at a time,
/// each judged alike (SF-2).
fn link_verdict(
    cc: &oracle::Oracle,
    dir: &Path,
    pre: &PreImage<'_>,
    objs: &Path,
    observers: &[(String, Vec<String>)],
    rule: (&str, &str),
    policy: &OraclePolicy,
) -> Link {
    let all: Vec<usize> = (0..observers.len()).collect();
    let set = |which: &[usize]| link_set(cc, dir, pre, objs, observers, which, rule, policy);
    match set(&all) {
        Some(v) => v,
        None if observers.len() > 1 => {
            for i in 0..observers.len() {
                // The same objects, linked one observer at a time.
                match set(&[i]) {
                    Some(Link::Linked) => {}
                    Some(v) => return v,
                    None => return Link::NotJudged,
                }
            }
            Link::Linked
        }
        None => Link::NotJudged,
    }
}

/// [`link_verdict`] for the observers `which`, linked as one object; `None` when
/// the pre image does not link even allowing undefined symbols.
#[allow(clippy::too_many_arguments, reason = "the oracle's inputs, each its own")]
fn link_set(
    cc: &oracle::Oracle,
    dir: &Path,
    pre: &PreImage<'_>,
    objs: &Path,
    observers: &[(String, Vec<String>)],
    which: &[usize],
    rule: (&str, &str),
    policy: &OraclePolicy,
) -> Option<Link> {
    let pre_syms = pre.with(|b, pdir| {
        b.link(cc, pdir, observers, which).ok()?;
        Some(b.symbols(cc, pdir, observers, which))
    })?;
    let files = match ensure_objects(cc, dir, objs, observers, which) {
        Ok(files) => files,
        Err(diag) => return Some(Link::Rejected(diag)),
    };
    // The post image is not linked (fix round 4, CI cost): a link only fails on its
    // symbols (a duplicate definition; undefined ones are allowed), and an image
    // `mapped_check` accepts has the pre image's symbols relabelled one for one, in
    // the same objects with the same types, so it links where the pre image does.
    let post_syms = nm_objects(&files);
    Some(mapped_check(&pre_syms, &post_syms, rule, policy).map_or(Link::Linked, Link::Rejected))
}

/// Joins a namespace path (`&[Vec<u8>]`) with `"::"`.
fn ns_str(path: &[Vec<u8>]) -> String {
    path.iter().map(|c| String::from_utf8_lossy(c)).collect::<Vec<_>>().join("::")
}

/// The first occurrence of `word` in `hay` as a whole word (optionally with `::` inside
/// `word`, e.g. `outer::legacy`, not preceded by an identifier char or `::`).
fn find_word(hay: &[u8], w: &[u8]) -> Option<usize> {
    (0..hay.len().saturating_sub(w.len() - 1)).find(|&i| {
        &hay[i..i + w.len()] == w
            && (i == 0
                || !(hay[i - 1].is_ascii_alphanumeric() || matches!(hay[i - 1], b'_' | b':')))
            && hay.get(i + w.len()).is_none_or(|c| !(c.is_ascii_alphanumeric() || *c == b'_'))
    })
}

/// The name `full` respelled from the rule's `from` to its `to`.
fn respell_name(fx: &Fixture, full: &str) -> String {
    let from_full = ns_str(&fx.rule.from);
    let to_full = ns_str(&fx.rule.to);
    let same_parent = fx.rule.from.len() == fx.rule.to.len()
        && fx.rule.from[..fx.rule.from.len() - 1] == fx.rule.to[..fx.rule.to.len() - 1];
    if let Some(rest) = full.strip_prefix(&from_full)
        && (rest.is_empty() || rest.starts_with("::"))
    {
        return format!("{to_full}{rest}");
    }
    // Inline root omitted from display name (e.g. `outer::F` when `outer::legacy` is inline).
    if same_parent && fx.rule.from.len() > 1 {
        let parent = ns_str(&fx.rule.from[..fx.rule.from.len() - 1]);
        if let Some(rest) = full.strip_prefix(&parent)
            && rest.starts_with("::")
        {
            return format!("{to_full}{rest}");
        }
    }
    full.replacen(&from_full, &to_full, 1)
}

/// The text the post image writes over a mark (R7: requalified by its referent's side).
fn mark_text(done: &Done, m: &Mark) -> String {
    let fx = &done.fx;
    let from_full = ns_str(&fx.rule.from);
    let from_leaf = String::from_utf8_lossy(fx.rule.from.last().unwrap()).into_owned();
    // `$(spelling|=text)`: the post image writes `text` whatever the plan (a
    // spelling a rule would write, checked to compile or not).
    if let Some(lit) = m.name.strip_prefix('=') {
        return lit.to_owned();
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
        let name = if stays { full.to_owned() } else { respell_name(fx, full) };
        let qualified = m.spelling.starts_with(&from_full)
            || m.spelling.starts_with(&from_leaf)
            || m.spelling.starts_with("::");
        return if qualified { name } else { format!("::{name}") };
    }
    let target_key = fx.key(&m.name);
    let moved = !done.out.stay_set.contains(&target_key);
    // Design 232r §2.2: every mark is requalified from the root by its referent, a
    // friend declarator too. Nothing is kept: which rule a friend binds by and what it
    // binds on the post-image are Kiln's records (`friend_binding`, the friend row on
    // P'), which do not exist yet; the rule engine keeps a friend from them (FD-2).
    let full = m.name.split('(').next().unwrap_or(&m.name);
    // The declarator / use spelling: the name without any template arguments the
    // spelling leaves out.
    let base = if m.spelling.contains('<') { full } else { full.split('<').next().unwrap_or(full) };
    let name = if moved { respell_name(fx, base) } else { base.to_owned() };
    let qualified = m.spelling.starts_with(&from_full)
        || m.spelling.starts_with(&from_leaf)
        || m.spelling.starts_with("::");
    if qualified { name } else { format!("::{name}") }
}

/// The reference rewriter: M1 renames a moving root opening, M3 wraps each stayer run of a
/// `Mixed` block by closing and reopening its chain of openings, and the marks are
/// requalified (R7; every mark, a friend declarator too: design 232r §2.2), editing owned
/// files only (WP-232). Panics on a block its observers read two ways that does not stay.
fn render(done: &Done, rel: &str, pre: &str, marks: &[Mark]) -> String {
    let fx = &done.fx;
    let p = fx.path(rel);
    // WP-232 (WP-220 R1): never edit read-only or non-owned files.
    if fx.ownership.class(&p) != FileClass::Owned {
        return pre.to_owned();
    }
    let from_full = ns_str(&fx.rule.from);
    let to_full = ns_str(&fx.rule.to);
    let from_leaf = String::from_utf8_lossy(fx.rule.from.last().unwrap()).into_owned();
    let to_leaf = String::from_utf8_lossy(fx.rule.to.last().unwrap()).into_owned();
    let same_parent = fx.rule.from.len() == fx.rule.to.len()
        && fx.rule.from[..fx.rule.from.len() - 1] == fx.rule.to[..fx.rule.to.len() - 1];
    let (hdr_from, hdr_to): (&str, &str) =
        if same_parent { (&from_leaf, &to_leaf) } else { (&from_full, &to_full) };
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
            if let Some(i) = find_word(&h, hdr_from.as_bytes()) {
                // If moving an inline root (`inline namespace legacy`) to a non-inline destination
                // when `from` is inline, strip `inline ` if present for A3 tests.
                edits.push((
                    b.open_offset as usize + i,
                    hdr_from.len(),
                    hdr_to.as_bytes().to_vec(),
                    0,
                ));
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
                        && let Some(i) = find_word(&h, hdr_from.as_bytes())
                    {
                        h.splice(i..i + hdr_from.len(), root.iter().copied());
                    }
                    s.extend_from_slice(&h);
                    s.push(b' ');
                }
                s.push(b'\n');
                s
            };
            for r in &b.runs {
                edits.push((r.lo as usize, 0, wrap(hdr_from.as_bytes()), 1));
                edits.push((r.hi as usize, 0, wrap(hdr_to.as_bytes()), 2));
            }
        }
    }
    for m in marks {
        edits.push((m.lo, m.hi - m.lo, mark_text(done, m).into_bytes(), 3));
    }
    // WP-245 (DU-1, design 232r §3.4): an unmarked name found through a using-directive
    // path that splits from its use is requalified (R4/R3) by `directive_keep`.
    for (off, del, ins) in du1::edits(done, &p, marks) {
        edits.push((off, del, ins, 3));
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
    check_images(tag, &done, obs, policy);
    done
}

/// The planner's stayer keys for `files` under `policy` (`StaySetPart.kept`, then the
/// unit ids of `local_kept`, as [`check_images`] hands them to the verify hook), with
/// no image rendered: for the hook tests that verify a hand-made image under the
/// planner's own keys (WP-220 fix round 4, re-check d V1 c1).
#[allow(dead_code, reason = "used by slip_cli's relocate_render_verify, not by this target")]
pub(crate) fn planner_kept(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
) -> (Fixture, Vec<Digest>) {
    let done = converge(tag, files, obs, policy);
    let kept = stayer_unit_ids(&done.out.stay_set, done.fx.tree.root(), done.fx.tree.root());
    (done.fx, kept)
}

/// [`planner_kept`] for hand-made image trees: the planner's stayers as a function of an
/// image's pre-image root, each TU-local unit id taken to the same relative path under
/// it ([`stayer_unit_ids`]: a TU-local unit id is of its file's path, so the fixture's
/// own ids bind nothing in another tree).
#[allow(dead_code, reason = "used by slip_cli's relocate_render_verify, not by this target")]
pub(crate) fn planner_kept_for(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
) -> impl Fn(&Path) -> Vec<Digest> {
    let done = converge(tag, files, obs, policy);
    let (fixture, stay) = (done.fx, done.out.stay_set);
    move |image| {
        let fixture = &fixture;
        stayer_unit_ids(&stay, fixture.tree.root(), image)
    }
}

/// What the fold binds each policy entry to (`FoldOutput::bindings`: the target as
/// written and its unit ids), handed to `f` with the root of the fixture's own tree,
/// which exists while `f` runs: for `slip units --name`, which must list the same unit
/// ids over the same files (P-b, design 224r §5, "one source").
#[allow(dead_code, reason = "used by slip_cli's relocate_render_verify, not by this target")]
pub(crate) fn with_planner_bindings<R>(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
    f: impl FnOnce(&Path, &[(String, Vec<Digest>)]) -> R,
) -> (Fixture, R) {
    let done = converge(tag, files, obs, policy);
    let bound: Vec<(String, Vec<Digest>)> =
        done.out.bindings.iter().map(|b| (b.entry.target.clone(), b.units.clone())).collect();
    let result = f(done.fx.tree.root(), &bound);
    (done.fx, result)
}

/// The planner's stayers as unit ids (`spec/model.md` §3.1, design 224r §2, §5): the
/// program-wide `kept` keys, then `local_unit_key(key, file)` of each `local_kept`
/// entry, which `slip declare` binds (a TU-local unit's raw `KeyId` names nothing). A
/// TU-local unit id is of its file's path, so a `local_kept` file under the fixture's
/// `root` is taken to the same relative path under `image` (the tree verify reads, its
/// real path); any other file is kept as it is (its line then binds nothing, and the
/// signature says `unbound no_unit`: never a unit of another file).
fn stayer_unit_ids(
    st: &slip_model::migrate::StaySetPart,
    root: &Path,
    image: &Path,
) -> Vec<Digest> {
    let image = std::fs::canonicalize(image).unwrap_or_else(|_| image.to_path_buf());
    let (from, to) =
        (format!("{}/", root.to_string_lossy()), format!("{}/", image.to_string_lossy()));
    let local = st.local_kept.iter().map(|l| {
        let file = match l.file.strip_prefix(from.as_bytes()) {
            Some(rel) => [to.as_bytes(), rel].concat(),
            None => l.file.clone(),
        };
        slip_model::migrate::local_unit_key(&l.key, &file)
    });
    st.kept.iter().copied().chain(local).collect()
}

/// [`run`] without the image check.
fn converge(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> Done {
    converge_std(tag, files, obs, policy, "c++20")
}

/// [`converge`] with an explicit `-std=` flag (e.g. `"c++26"` for C++26 `consteval` blocks).
fn converge_std(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
    std: &str,
) -> Done {
    converge_fx(tag, Fixture::build_std(tag, files, obs, std), policy)
}

/// [`converge`] over a fixture already built: for a policy that names the fixture's own
/// unit ids (`@<hex>` of a TU-local unit hashes the file's path in that tree).
fn converge_fx(tag: &str, fx: Fixture, policy: &str) -> Done {
    let mut pins: Vec<Digest> = Vec::new();
    let mut rounds = Vec::new();
    let mut last = None;
    for _ in 0..4 {
        let mut opts =
            FoldOptions::new(fx.rule.clone(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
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
    let done = Done { fx, out, rounds, engine: None };
    let engine = engine_oracle(tag, &done, policy);
    Done { engine, ..done }
}

fn check_images(tag: &str, done: &Done, obs: &[(&str, &[&str])], policy: &str) {
    let (posts, reuse) = check_compiles(tag, done, obs);
    if !verify_target() {
        return;
    }
    check_verifies(tag, done, obs, policy, &posts, reuse);
}

/// The clang half of [`check_images`]: renders the pre and post images under the
/// fixture's `zz_pre` / `zz_post` and has clang accept both, with no `slip verify`.
/// Returns each post image as `--- <rel>` and its text, for a failure's message,
/// and the engine's verdicts when its image is this one ([`reusable`]): then the
/// post image's compile and exit are the engine's, not run again.
fn check_compiles<'a>(
    tag: &str,
    done: &'a Done,
    obs: &[(&str, &[&str])],
) -> (Vec<String>, Option<&'a Shared>) {
    let root = done.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    let mut posts = Vec::new();
    let mut image = Vec::new();
    for (rel, pre, marks) in &done.fx.sources {
        let post = render(done, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
        posts.push(format!("--- {rel}\n{post}"));
        image.push((rel.clone(), post.into_bytes()));
    }
    let reuse = reusable(done, &image, obs, "c++20");
    if reuse.is_some() {
        oracle_record(tag, "the marks' image is the engine's: its verdicts reused");
    }
    let cc = oracle::oracle();
    let observers = owned_observers(obs);
    let files = done.fx.sources.iter().map(|(rel, pre, _)| (rel.as_str(), pre.as_bytes()));
    let pre = PreImage::new(&pre_dir, files, &observers);
    // The pre image's objects when the engine's image is linked or run (WP-249 FR3,
    // SF-2: one compile for the check, the link and the program, made once), else a
    // `-fsyntax-only` pass.
    let objects = done.engine.as_ref().is_some_and(|e| e.accepted);
    for (i, &(main, args)) in obs.iter().enumerate() {
        let (ok, diag) = if objects {
            pre.with(|b, d| b.compiles(cc, d, &observers)[i].clone())
        } else {
            clang(cc, &pre_dir, main, args)
        };
        assert!(ok, "{tag}: the pre image of {main} does not compile:\n{diag}");
        let (ok, diag) = match reuse {
            Some(sh) => sh.compiles[i].clone(),
            None => clang(cc, &post_dir, main, args),
        };
        assert!(
            ok,
            "{tag}: the post image of {main} does not compile:\n{diag}\n{}\n{}",
            posts.join("\n"),
            done.summary()
        );
    }
    engine_exits(tag, done, obs, reuse.is_some());
    (posts, reuse)
}

/// What the marks' check of a case reuses from the engine's run (WP-249 FR2, CI
/// cost): the engine's image of 937 of the 1081 cases is the marks' image, byte
/// for byte, and its compile and `slip verify` verdicts are then the marks'. The
/// key is the whole image: every file's bytes, the observers and their words, the
/// standard and, for verify, the policy ([`reusable`]).
struct Shared {
    /// Every source's post image, by its path in the fixture.
    image: Vec<(String, Vec<u8>)>,
    observers: Vec<(String, Vec<String>)>,
    std: String,
    policy: String,
    /// clang's verdict on each observer's post image (its object compile,
    /// [`compile_object`]).
    compiles: Vec<(bool, String)>,
    /// `slip verify`'s outcome over `zz_pre` / `zz_post` (verify target), and its
    /// work directory.
    outcome: Option<(verify_cli::Outcome, PathBuf)>,
}

/// The engine's verdicts for `image` read by `obs` under `std`, when they are of
/// exactly that image ([`Shared`]); `None` when one byte, one observer or one word
/// differs.
fn reusable<'a>(
    done: &'a Done,
    image: &[(String, Vec<u8>)],
    obs: &[(&str, &[&str])],
    std: &str,
) -> Option<&'a Shared> {
    let sh = done.engine.as_ref()?.shared.as_ref()?;
    let same_obs = sh.observers.len() == obs.len()
        && sh.observers.iter().zip(obs).all(|((m, a), (n, b))| m == n && a == b);
    (sh.image == image && sh.std == std && same_obs).then_some(sh)
}

/// The engine's run of a case (WP-249 item 6): where its image is, and what clang and
/// verify said of it.
struct EngineRun {
    _reduction: case_scratch::Scratch,
    /// `zz_engine` under the fixture's root (its pre image is `zz_epre`).
    dir: PathBuf,
    /// The edit set was accepted (else `dir` holds the pre image).
    accepted: bool,
    /// The set's refusals, `<reason> <rel>+<lo>..<hi>`.
    refusals: Vec<String>,
    /// Each refusal's subject by display name (empty: none), as `refusals`.
    refusal_subjects: Vec<String>,
    /// Each refusal's `spell_rejected` codes (WP-404) or `directive_visibility_unknown`
    /// rule (WP-266), empty for another reason, as `refusals`.
    refusal_codes: Vec<String>,
    /// Every pin of the set's site refusals, by display name (sorted, no two equal).
    pins: Vec<String>,
    /// The planner's `m4.*` counters, summed over observers.
    counters: BTreeMap<String, u64>,
    /// Requalifier refusals that had no mover to pin.
    pin_none: u64,
    /// Every observer's main compiles.
    clang_ok: bool,
    /// `Some(true)` when `slip verify` accepts the image (verify target only).
    verified: Option<bool>,
    /// The verdicts the marks' check reuses when its image is this one.
    shared: Option<Shared>,
    /// The image differs from its pre image (else `dir` holds the pre image's bytes).
    edited: bool,
    /// The image's exit status, run as the program of the case's observers
    /// ([`engine_exit`]), once.
    exit: std::sync::OnceLock<Option<i32>>,
}

/// One line of the oracle table: to `$SLIP_ORACLE_OUT` when set (appended), and to
/// stderr.
fn oracle_record(tag: &str, line: &str) {
    eprintln!("oracle {tag}: {line}");
    if let Some(path) = std::env::var_os("SLIP_ORACLE_OUT") {
        use std::io::Write as _;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            // One write per record: concurrent tests append to one file.
            let _ = f.write_all(format!("{tag}\t{line}\n").as_bytes());
        }
    }
}

/// The declared text of a case's verify run (`relocate <from> => <to parent> :: <leaf>`).
fn declared_text(rule: &MigrateRule) -> String {
    if rule.to.len() == 1 {
        format!("relocate {} => :: {}\n", ns_str(&rule.from), ns_str(&rule.to))
    } else {
        let to_parent = ns_str(&rule.to[..rule.to.len() - 1]);
        let to_leaf = String::from_utf8_lossy(rule.to.last().unwrap());
        format!("relocate {} => {to_parent} :: {to_leaf}\n", ns_str(&rule.from))
    }
}

/// The harness oracle (WP-249 item 6, design 195-K §6 K2): the converged basis planned by
/// the engine (`plan_unit`, the requalifier included), reduced and applied; its image
/// compiled by clang and, in the verify target, judged by `slip verify`. Required: no
/// image verify accepts that clang rejects. A basis with a `Mixed` block needs wraps
/// (K6a): its image is listed, never a failure of the engine. Each case writes one line
/// ([`oracle_record`]).
fn engine_oracle(tag: &str, done: &Done, policy: &str) -> Option<EngineRun> {
    let fx = &done.fx;
    let root = fx.tree.root();
    let root_s = root.to_string_lossy().into_owned();
    let observers: Vec<slip_model::Observer> = fx
        .observers
        .iter()
        .map(|(m, a)| {
            let words: Vec<&str> = a.iter().map(String::as_str).collect();
            fx.tree.observer(m, &fx.std, &words)
        })
        .collect();
    let mixed = done
        .out
        .file_parts
        .values()
        .any(|p| p.blocks.iter().any(|b| b.disposition == BlockDisposition::Mixed));
    let label = if mixed { "mixed (K6a) " } else { "" };
    let reduction = match case_scratch::Scratch::from_root(common::work_root, "engine-reduce") {
        Ok(dir) => dir,
        Err(e) => {
            oracle_record(tag, &format!("{label}error mkdir scratch: {e}"));
            return None;
        }
    };
    let img = match common::migrate_driver::engine_image(
        tag,
        &observers,
        &fx.rule,
        &fx.ownership,
        &done.out.basis,
        &done.out.parts_bytes,
        &fx.files_map,
        &root_s,
        &reduction,
    ) {
        Ok(img) => img,
        Err(e) => {
            oracle_record(tag, &format!("{label}error {}", e.replace('\n', " ")));
            return None;
        }
    };
    let (pre_dir, dir) = (root.join("zz_epre"), root.join("zz_engine"));
    let mut edited = false;
    for (rel, pre, _) in &fx.sources {
        let post = img.post.get(&fx.path(rel)).cloned().unwrap_or_else(|| pre.as_bytes().to_vec());
        edited |= post != pre.as_bytes();
        for (d, text) in [(&pre_dir, pre.as_bytes()), (&dir, post.as_slice())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
    }
    let rq = |n: &str| img.counters.get(n).copied().unwrap_or(0);
    let pin_none = rq("m4.rq.pin_none");
    let counts = format!(
        "rung1={} rung3={} keep={} pin_none={pin_none}",
        rq("m4.rq.edits.rung1"),
        rq("m4.rq.edits.rung3"),
        rq("m4.rq.keep"),
    );
    let mut refusals = img.refusals.clone();
    for w in &mut refusals {
        *w = w.replace(&format!("{root_s}/"), "");
    }
    if img.state != slip_model::editset::SetState::Accepted {
        oracle_record(tag, &format!("{label}refused [{}] {counts}", refusals.join("; ")));
        return Some(EngineRun {
            _reduction: reduction,
            dir,
            accepted: false,
            refusals,
            refusal_subjects: img.refusal_subjects.clone(),
            refusal_codes: img.refusal_codes.clone(),
            pins: img.pins.clone(),
            counters: img.counters.clone(),
            pin_none,
            clang_ok: false,
            verified: None,
            shared: None,
            edited: false,
            exit: std::sync::OnceLock::new(),
        });
    }
    let cc = oracle::oracle();
    let mut clang_ok = true;
    let mut pre_ok = true;
    let mut diags = String::new();
    let mut compiles = Vec::with_capacity(fx.observers.len());
    let pre = PreImage::of_case(&pre_dir, fx);
    let obj_dir = root.join("zz_elink");
    let _ = std::fs::remove_dir_all(&obj_dir);
    for (i, (main, args)) in fx.observers.iter().enumerate() {
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        // The object [`link_verdict`] links (WP-249 FR2, CI cost): one compile,
        // not a `-fsyntax-only` pass and then the object.
        let (ok, diag) = compile_object(cc, &dir, main, &words, &obj_dir.join(format!("o{i}.o")));
        compiles.push((ok, diag.clone()));
        if !ok {
            clang_ok = false;
            diags.push_str(&diag);
            // A pre image clang 19 rejects too (a C++26 form Kiln reads, such as a
            // `consteval` block) says nothing of the engine: listed, not judged.
            pre_ok &= pre.with(|b, d| b.compiles(cc, d, &fx.observers)[i].0);
        }
    }
    if !pre_ok {
        oracle_record(tag, &format!("{label}pre image rejected by clang 19: not judged"));
        return Some(EngineRun {
            _reduction: reduction,
            dir,
            accepted: true,
            refusals,
            refusal_subjects: img.refusal_subjects.clone(),
            refusal_codes: img.refusal_codes.clone(),
            pins: img.pins.clone(),
            counters: img.counters.clone(),
            pin_none,
            clang_ok,
            verified: None,
            shared: None,
            edited,
            exit: std::sync::OnceLock::new(),
        });
    }
    // SF-3 (WP-249 FR1): the image is judged by the link oracle too ([`link_verdict`]);
    // its rejection is clang rejecting the image, unless the pre image does not link
    // (then linking says nothing of the engine: listed, the compile verdict stands).
    let mut link = "";
    // An unchanged image is its pre image, byte for byte: its symbols are.
    if clang_ok && edited {
        let rule = (ns_str(&fx.rule.from), ns_str(&fx.rule.to));
        let policy = OraclePolicy::of(&done.out, &done.fx);
        match link_verdict(cc, &dir, &pre, &obj_dir, &fx.observers, (&rule.0, &rule.1), &policy) {
            Link::Linked => {}
            Link::Rejected(diag) => {
                clang_ok = false;
                diags.push_str(&diag);
                link = " (link)";
            }
            Link::NotJudged => link = " (link not judged: the pre image does not link)",
        }
    }
    // The image as the marks' check would key it ([`Shared`]).
    let image: Vec<(String, Vec<u8>)> = fx
        .sources
        .iter()
        .map(|(rel, pre, _)| {
            let post = img.post.get(&fx.path(rel)).cloned();
            (rel.clone(), post.unwrap_or_else(|| pre.as_bytes().to_vec()))
        })
        .collect();
    // Verified over `zz_pre` / `zz_post`, where the marks' check writes its image,
    // so that its outcome is theirs when the images are one ([`Shared`]).
    let outcome = verify_target().then(|| {
        let (pre_dir, dir) = (root.join("zz_pre"), root.join("zz_post"));
        for ((rel, pre, _), (_, post)) in fx.sources.iter().zip(&image) {
            for (d, text) in [(&pre_dir, pre.as_bytes()), (&dir, post.as_slice())] {
                std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
                std::fs::write(d.join(rel), text).unwrap();
            }
        }
        let kept = stayer_unit_ids(&done.out.stay_set, root, &pre_dir);
        let stays = policy_stays(policy);
        let declared = declared_text(&fx.rule);
        let obs: Vec<(&str, Vec<&str>)> = fx
            .observers
            .iter()
            .map(|(m, a)| (m.as_str(), a.iter().map(String::as_str).collect()))
            .collect();
        let obs_ref: Vec<(&str, &[&str])> = obs.iter().map(|(m, a)| (*m, a.as_slice())).collect();
        let image = verify_cli::Image {
            pre: &pre_dir,
            post: &dir,
            observers: &obs_ref,
            declared: &declared,
            kept_keys: &kept,
            stays: &stays,
            std: &fx.std,
        };
        let work = root.join("zz_everify");
        let o = match verify_cli::try_verify(&verify_cli::slip_bin(), &work, &image) {
            Ok(o) => o,
            Err(e) => verify_cli::Outcome::Failed(format!("the run failed: {e}")),
        };
        (o, work)
    });
    let verified = outcome.as_ref().map(|(o, _)| *o == verify_cli::Outcome::Verified);
    let verdict = match verified {
        Some(true) => "verify accepts",
        Some(false) => "verify rejects",
        None => "verify not run",
    };
    let shape = if edited { "edited" } else { "unchanged" };
    let cl = if clang_ok { "clang accepts" } else { "clang rejects" };
    let cl = format!("{cl}{link}");
    // A rejected image names clang's first error, and the engine's image of every
    // edited file, so the K3 cases read from the record alone.
    let why = if clang_ok {
        String::new()
    } else {
        let first = diags
            .lines()
            .find(|l| l.contains("error:") || l.contains("undefined reference"))
            .unwrap_or("")
            .replace(&format!("{}/", dir.display()), "");
        let mut edited_text = String::new();
        for (rel, pre, _) in &fx.sources {
            let post = std::fs::read(dir.join(rel)).unwrap_or_default();
            if post != pre.as_bytes() {
                let _ = write!(
                    edited_text,
                    " | {rel}: {}",
                    String::from_utf8_lossy(&post).replace('\n', "⏎")
                );
            }
        }
        format!(" [{first}]{edited_text}")
    };
    oracle_record(tag, &format!("{label}{shape}, {cl}, {verdict}, {counts}{why}"));
    assert!(
        verified != Some(true) || clang_ok,
        "{tag}: verify accepts an engine image clang rejects (WP-249 item 6):\n{diags}"
    );
    let shared = Shared {
        image,
        observers: fx.observers.clone(),
        std: fx.std.clone(),
        policy: policy.to_owned(),
        compiles,
        outcome,
    };
    Some(EngineRun {
        _reduction: reduction,
        dir,
        accepted: true,
        refusals,
        refusal_subjects: img.refusal_subjects.clone(),
        refusal_codes: img.refusal_codes.clone(),
        pins: img.pins.clone(),
        counters: img.counters.clone(),
        pin_none,
        clang_ok,
        verified,
        shared: Some(shared),
        edited,
        exit: std::sync::OnceLock::new(),
    })
}

/// `obs` as the fixture holds its observers: each main and its words.
fn owned_observers(obs: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
    obs.iter().map(|&(m, a)| (m.to_owned(), a.iter().map(|&w| w.to_owned()).collect())).collect()
}

/// The exit status of the program of `observers` over the image in `dir`, linked
/// from their objects compiled into `objs` (made afresh).
fn image_exit(
    cc: &oracle::Oracle,
    dir: &Path,
    objs: &Path,
    observers: &[(String, Vec<String>)],
) -> Option<i32> {
    let _ = std::fs::remove_dir_all(objs);
    let all: Vec<usize> = (0..observers.len()).collect();
    let files = ensure_objects(cc, dir, objs, observers, &all).ok()?;
    program_exit(cc, &files, &objs.join("zz_prog.out"))
}

/// The exit status of the engine's image of a case, run as the program of the
/// case's observers (WP-249 FR3, SF-2): linked from the objects the engine's
/// compile check made (`zz_elink`), once; the pre image's (built once,
/// [`PreImage`]) when the engine's image is its pre image.
fn engine_exit(cc: &oracle::Oracle, done: &Done) -> Option<i32> {
    let e = engine(done);
    let root = done.fx.tree.root();
    let observers = &done.fx.observers;
    if !(e.accepted && e.edited) {
        let pre_dir = root.join("zz_epre");
        return PreImage::of_case(&pre_dir, &done.fx).with(|b, d| b.exit(cc, d, observers));
    }
    *e.exit.get_or_init(|| {
        let objs = root.join("zz_elink");
        let all: Vec<usize> = (0..observers.len()).collect();
        let files = ensure_objects(cc, &e.dir, &objs, observers, &all).ok()?;
        program_exit(cc, &files, &objs.join("zz_prog.out"))
    })
}

/// Build and run one image with the same Clang lane as the render checks.
#[allow(dead_code, reason = "used by the CLI verifier fixture")]
pub(crate) fn clang_image_exit(
    dir: &Path,
    object_dir: &Path,
    observers: &[(&str, &[&str])],
) -> Option<i32> {
    image_exit(oracle::oracle(), dir, object_dir, &owned_observers(observers))
}

/// The exit statuses of a case's pre image and of its engine's image, run as the
/// program of `mains` (WP-249 FR3, SF-2): from the oracle's objects when `mains`
/// are the case's observers (no words), else compiled here ([`exit_of`]).
fn case_exits(done: &Done, mains: &[&str]) -> (Option<i32>, Option<i32>) {
    let e = engine(done);
    let root = done.fx.tree.root();
    let obs = &done.fx.observers;
    let same =
        obs.len() == mains.len() && obs.iter().zip(mains).all(|((m, w), n)| m == n && w.is_empty());
    if !same {
        return (exit_of(&root.join("zz_epre"), mains), exit_of(&e.dir, mains));
    }
    let cc = oracle::oracle();
    let pre_dir = root.join("zz_epre");
    let pre = PreImage::of_case(&pre_dir, &done.fx).with(|b, d| b.exit(cc, d, obs));
    (pre, engine_exit(cc, done))
}

/// The exit statuses of the pre, the marks' and the engine's images of a case with a
/// `main`, linked from every observer (WP-249 item 6): an engine image verify accepts
/// must exit as the marks' image does. Listed either way. Each program is linked from
/// the oracle's objects (WP-249 FR3, SF-2): the pre image's built once, the engine's
/// from its compile check; the marks' image is the engine's when `reuse`.
fn engine_exits(tag: &str, done: &Done, obs: &[(&str, &[&str])], reuse: bool) {
    let Some(engine) = &done.engine else { return };
    if !engine.clang_ok || !done.fx.sources.iter().any(|(_, pre, _)| pre.contains("int main(")) {
        return;
    }
    let cc = oracle::oracle();
    let root = done.fx.tree.root();
    let observers = owned_observers(obs);
    let files = done.fx.sources.iter().map(|(rel, pre, _)| (rel.as_str(), pre.as_bytes()));
    let pre_dir = root.join("zz_pre");
    let pre = PreImage::new(&pre_dir, files, &observers).with(|b, d| b.exit(cc, d, &observers));
    let eng = if observers == done.fx.observers {
        engine_exit(cc, done)
    } else {
        image_exit(cc, &engine.dir, &root.join("zz_elink_obs"), &observers)
    };
    // The engine's image is the marks' (`reuse`): its exit is theirs.
    let marks = if reuse {
        eng
    } else {
        image_exit(cc, &root.join("zz_post"), &root.join("zz_mlink"), &observers)
    };
    let exits = [pre, marks, eng];
    oracle_record(
        tag,
        &format!("exit pre={:?} marks={:?} engine={:?}", exits[0], exits[1], exits[2]),
    );
    if engine.verified == Some(true) && exits[1].is_some() {
        assert_eq!(
            exits[2], exits[1],
            "{tag}: an engine image verify accepts exits other than the marks' image \
             (WP-249 item 6)"
        );
    }
}

/// The `slip verify` half of [`check_images`] (verify target only), over the images
/// [`check_compiles`] wrote.
fn check_verifies(
    tag: &str,
    done: &Done,
    obs: &[(&str, &[&str])],
    policy: &str,
    posts: &[String],
    reuse: Option<&Shared>,
) {
    let root = done.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    // WP-220 part 2: the converged image must verify (else a pinned class).
    // The rule, and a `kept` line per key of the plan's `kept` lists (`09` §4: the stay
    // set less the entities that are a dependency's in every observer), and per `stay`
    // line of the case's policy as the user wrote it (WP-220 SF4: not from the planner
    // alone, so a stayer the planner moved is stale in verify).
    let kept = stayer_unit_ids(&done.out.stay_set, root, &pre_dir);
    let stays = policy_stays(policy);
    let declared = if done.fx.rule.to.len() == 1 {
        format!("relocate {} => :: {}\n", ns_str(&done.fx.rule.from), ns_str(&done.fx.rule.to))
    } else {
        let to_parent = ns_str(&done.fx.rule.to[..done.fx.rule.to.len() - 1]);
        let to_leaf = String::from_utf8_lossy(done.fx.rule.to.last().unwrap());
        format!("relocate {} => {to_parent} :: {to_leaf}\n", ns_str(&done.fx.rule.from))
    };
    let img = verify_cli::Image {
        pre: &pre_dir,
        post: &post_dir,
        observers: obs,
        declared: &declared,
        kept_keys: &kept,
        stays: &stays,
        std: "c++20",
    };
    let context = || format!("{}\n{}", posts.join("\n"), done.summary());
    // The engine's image is this one, under this policy: its outcome is this
    // image's, over the same `zz_pre` / `zz_post` and the same lines.
    if let Some((outcome, work)) = reused_outcome(reuse, policy) {
        verify_cli::assert_outcome(tag, work, outcome.clone(), known_p1(), &context);
        return;
    }
    let work = root.join("zz_verify");
    verify_cli::assert_verifies(tag, &work, &img, known_p1(), &context);
}

/// The engine's `slip verify` outcome, when `reuse` (the engine's very image,
/// [`reusable`]) was verified under `policy` too: the policy's `stay` lines are
/// verify's input, so they are half of the reuse key.
fn reused_outcome<'a>(
    reuse: Option<&'a Shared>,
    policy: &str,
) -> Option<&'a (verify_cli::Outcome, PathBuf)> {
    reuse.filter(|sh| sh.policy == policy).and_then(|sh| sh.outcome.as_ref())
}

/// Converge and verify a C++26 case (e.g. `consteval { ... }` blocks, which Kiln +
/// `slip verify` parse under `-std=c++26` while `clang++-19` does not yet support).
fn run_c26_verify(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
) -> Done {
    let done = converge_std(tag, files, obs, policy, "c++26");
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
    if verify_target() {
        let st = &done.out.stay_set;
        let kept: Vec<Digest> =
            st.kept.iter().copied().chain(st.local_kept.iter().map(|l| l.key)).collect();
        let stays = policy_stays(policy);
        let img = verify_cli::Image {
            pre: &pre_dir,
            post: &post_dir,
            observers: obs,
            declared: "relocate legacy => :: acme\n",
            kept_keys: &kept,
            stays: &stays,
            std: "c++26",
        };
        let work = root.join("zz_verify");
        verify_cli::assert_verifies(tag, &work, &img, known_p1(), &|| {
            format!("{}\n{}", posts.join("\n"), done.summary())
        });
    }
    done
}

/// The targets of the `stay` lines of `policy` (`spec/migrate.md` §7), as written.
fn policy_stays(policy: &str) -> Vec<&str> {
    policy
        .lines()
        .map(|l| l.split('#').next().unwrap_or_default().trim())
        .filter_map(|l| l.strip_prefix("stay"))
        .filter(|t| t.starts_with(char::is_whitespace))
        .map(str::trim)
        .collect()
}

/// Whether this build runs `slip verify` on the images: `slip_cli`'s
/// `relocate_render_verify.rs` mounts this file as its module `cases`, and that target
/// alone does (WP-220 part 2; this target keeps its cost without verify, and has no
/// `slip` executable: WP-220 fix round 2, design 220r §6).
fn verify_target() -> bool {
    module_path!() != "relocate_render"
}

/// The converged images `slip verify` does not accept (`docs/wp/WP-220.md` part 2):
/// `relocate_render.p1`, one `<case tag> <class>[ | <expect>]…` per line, `#` comments.
/// Each stays rejected with the shape its expects state (`verify_cli::Pin::matches`), or
/// its case fails; a case not listed fails on a rejection.
fn known_p1() -> &'static [verify_cli::Pin] {
    static KNOWN: std::sync::OnceLock<Vec<verify_cli::Pin>> = std::sync::OnceLock::new();
    KNOWN.get_or_init(|| {
        let mut seen = BTreeSet::new();
        let mut known = Vec::new();
        for l in include_str!("relocate_render.p1").lines() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') {
                continue;
            }
            let (head, expect) = l.split_once(" | ").unwrap_or((l, ""));
            let (tag, class) =
                head.split_once(' ').expect("relocate_render.p1: `<tag> <class>[ | …]`");
            assert!(seen.insert(tag), "relocate_render.p1: {tag} twice");
            let (class, why) = p1_class(class.trim());
            // `SLIP_P1_LIST=1` surveys the cases to write this file again: a line of
            // the old grammar is a pin of no lines there, not a panic of every case.
            let list = std::env::var_os("SLIP_P1_LIST").is_some_and(|v| v == "1");
            let lines = match verify_cli::Pin::parse_expect(expect) {
                Ok(lines) => lines,
                Err(_) if list => Vec::new(),
                Err(e) => panic!("relocate_render.p1: {tag}: {e}"),
            };
            let pin = verify_cli::Pin { tag: tag.to_owned(), class, why, lines };
            if !list {
                pin.check_class().unwrap_or_else(|e| panic!("relocate_render.p1: {tag}: {e}"));
            }
            known.push(pin);
        }
        known
    })
}

/// The class and cause of each class name of `relocate_render.p1`. `I`: verify cannot
/// decide (every finding is `indeterminate`); `P1`: verify rejects what the planner
/// predicted; `H`: the harness or tooling, not a prediction (WP-220 SF3).
fn p1_class(class: &str) -> (verify_cli::Class, &'static str) {
    use verify_cli::Class::{H, I, K, P1};
    match class {
        // `I`: the keyless cases (FR10 to FR12, NL3, MFI1, SFL1, C1) hold a template whose
        // requires-clause has a lambda (`requires ([] { return true; }())`), which has no
        // unit key; the units that reach it are "unaccounted key/cycle". Verify neither
        // confirms nor refutes the plan: its coverage debt (WP-214). By the indeterminate
        // units the report names. Most also leave the keyless unit itself in `legacy`, in no
        // `kept` list (no `kept` line can name a fallback key): `stale` by `direct`, which
        // the pin allows only for the keyless units it names (WP-220 SF2).
        "I_requires" => (I, "I: indeterminate: a template with a lambda in its requires-clause"),
        "I_lambda" => (I, "I: indeterminate: a specialisation on a lambda's closure type"),
        "I_operands" => (I, "I: indeterminate: `<operands>` reaching a keyless unit"),
        "I_friend" => (I, "I: indeterminate: a friend of a keyless class template"),
        "I_class" => (I, "I: indeterminate: a keyless class template and its members"),
        // WP-234's coroutine and rewritten-operator cases hold their ADL bindings.
        // WP-4651 gives the library defaults individual keys. Their incomplete
        // accounts and the existing Strong_order findings still refuse both
        // images. Coroutine comparison also exposes incomplete Alias,
        // PartialMatch and Satisfaction accounts.
        "I_std_substitution" => {
            (I, "I: indeterminate: libstdc++ default argument coverage and constraint bindings")
        }
        // Kiln's Satisfaction key for Cb's nested requirement leaves one call
        // in the lambda default argument unaccounted (WP-4483).
        "I_satisfaction_unit" => {
            (I, "I: indeterminate: a Satisfaction key with an unaccounted lambda call")
        }
        // Kiln WP-5125 (WP-408): a concept definition holds its constraint's
        // non-dependent reads, and every satisfaction key of the concept reads its
        // bit. Its operand walk cannot list a function declared at block scope in a
        // lambda in a requires-expression (`nl3_block_scope_direct`'s `int bx();`),
        // so `Cb<int>`'s satisfaction key is unaccounted on both sides. It fails
        // closed; a Kiln defect, filed with Kiln.
        "I_concept_walk" => {
            (I, "I: indeterminate: a block-scope declaration Kiln WP-5125's concept walk misses")
        }
        "I_reached_deduction_lookup" => {
            (I, "I: indeterminate: reached lookup during discarded deduction (Kiln WP-4530)")
        }
        // `namespace L = ::legacy;` (`changed legacy::L`) and `using namespace legacy;`
        // (`<using_directive legacy>` removed, `… (the part the rule moves)` added) are
        // what `09` U3 and U1 ask for (an alias whose referents are mixed keeps the
        // stayers' view; a directive is paired or retargeted); verify compares a reference
        // to a namespace by the namespace, not by its rule image, and does not sanction
        // the paired directive.
        "namespace_reference_under_rule" => {
            (P1, "P1: verify gap: namespace references under the rule (09 U1/U3)")
        }
        "friend_declaration_in_staying_specialisation" => {
            (P1, "P1: a declaration-only friend stays in the text of an outside specialisation")
        }
        // (`anonymous_union_object` (2 pins) and `using_directive_unkept` (62 pins) were
        // retired by WP-232: `fold.rs` now exports every keyed unnamed unit of a staying
        // block or `Mixed` stayer run into `StaySetPart.kept`. 52 of the 64 pins verify;
        // the 6 `fr11_wj2_udir_*` pins narrow to `I_requires`, 3 inline-child pins narrow
        // to `stay_target_no_unit`, and 3 wildcard pins narrow to `stay_target_wildcard`.)
        // Review 220e N1 (closing commit): a `using enum` whose text stays (a macro
        // writes it with a kept unit: WP-228's `using_enum` cases) is content-keyed
        // (`#content:… legacy::<using_enum …>`): no `kept` line can name it, and verify
        // counts it `direct` (stale by a keyed unit), with its using-shadows, which the
        // planner does not keep either (N1, blocked on the policy binder:
        // `stay_set_holds_a_kept_using_enum_and_its_shadows`). A case to open, as for
        // a using-directive.
        "using_enum_unkept" => (P1, "P1: stale: a `using enum` that stays is in no kept list"),
        // WP-228 N-2 (main's `render_wp228_global_using_overload_split`, joining this
        // target in the closing commit's merge): `using ::legacy::inner::f;` whose
        // overloads split across the rule (`stay f(int)` or `stay f(long)`): the image
        // keeps one using-declaration, spelled for one side, and loses the other side's
        // using-shadow (`removed legacy::<shadow legacy::inner::f(int)>`). Noted for
        // WP-227's U2 in `docs/wp/WP-228.md`; verify sees it, the planner does not.
        // WP-4544 also preserves the call spelling through the initializer of `A::v`:
        // the image keeps the selected overload but now looks up just that candidate.
        "using_overload_split" => {
            (P1, "P1: a using-declaration whose overloads split loses a shadow (WP-227 U2)")
        }
        // WP-4544 preserves the overload spelling of a resolved call when there is
        // no function owner for its ABI encoding. In a3 the moved friend enters an
        // existing overload set, so the static assertion's content key changes.
        "call_spelling_without_function_owner" => {
            (P1, "P1: the static assertion's call has no function owner (Kiln WP-4544)")
        }
        // (`using_declaration_unkept`, fix round 3's class of a using-declaration that the
        // WP-221 F1 tie keeps and whose using-shadow was in no `kept` list, is retired by
        // fix round 4's Part B: the extract keeps each shadow with its using-declaration,
        // design 220r2 §4. Of its 13 pins, 11 verify; `wp221_f1_inline_stay_S` is
        // `stay_target_no_unit`. The two BitmaskEnum pins now name unkeyed DefaultArg.)
        // (`requalified_dependent_friend` (4 pins) and `requalified_friend_spelling` (2 pins)
        // were retired by WP-238 / FD-1, design 232r §2.3 & §6.4: friend-form rows now write
        // by referent rather than qualifier spelling. The 3 same-namespace images
        // (`c2v_friend_spec_owned_none`, `wp232_friend_both_move`, `wp232b_friend_tmpl_cap`)
        // verify, each checked with clang 19 + `nm`. The 3 cross-namespace split images
        // (`c2v_friend_spec_owned_stay_class`, `wp232b_friend_split`,
        // `wp232r_var_friend_fn_stays`) narrowed to `kiln_wp4018_friend_parmvar_ctx`, which
        // WP-241 retired: since Kiln WP-4018 (#1079, pin `647e2d61f`) the friend owns the
        // prototype `ParmVar`s of a qualified friend with a non-enclosing namespace qualifier,
        // so no `<qualifier>::<operands>` is `derived_changed` and all 3 right images verify.
        // Kiln's record is pinned by `slip_digest --test ledger_facts`
        // `wp241_kiln_wp4018_friend_prototype_parmvar_holder_is_the_friend`.)
        // (`friend_requalified` (2 pins) and `render_edits_readonly` (2 pins) were retired
        // by WP-232: the reference render edits owned files only. `c2v_friend_spec_readonly`
        // and `wp220_r1` verify; the friend images are `requalified_dependent_friend`.)
        // (`kept_key_follows_owner` and `c_linkage_kept`, the fix round 2 classes of a
        // kept key whose parent is a class or template and of a C-linkage stayer, were
        // retired by fix round 3's owner ruling; fix round 4 retires that ruling's
        // `stay_target_partial` and `unfit_stay_owner_moves` too: the harness writes every
        // stayer key as a `stayer` line, verbatim, and `slip declare` covers it,
        // `spec/verify.md` §2.3. A C-linkage stayer is `c_linkage_stayer` below.)
        // A policy `stay` target that binds no unit (design 224r §5, ledger row 83): no
        // designator renders as it (`slip units --name`) and no display name equals it
        // whole. P-b took off the pins of targets a designator names (function templates,
        // inline namespaces' members, block-scope and friend declarations); left: a
        // block-scope declaration in a default argument (`mfh1_writer_defarg_stay_aa`).
        // The harness writes no `stayer` line for it and reports `unbound no_unit
        // <target>`, so that stayer is not checked; the rest of the image is. Until Kiln's
        // designated-members query (KQ2, Kiln WP-3872) binds the target.
        "stay_target_unnamed" => (H, "H: a policy stay target no unit is named by"),
        // WP-220 re-check b N1: a policy `stay` target that no unit of the pre-image
        // stands for at all (a block-scope declaration inside a lambda, a stayer the fold
        // removed): not a gap of naming, uncheckable until Kiln's designated-members
        // query (KQ, Kiln WP-3872) says what the target designates.
        "stay_target_no_unit" => (H, "H: a policy stay target no pre-image unit stands for"),
        // WP-228's `stay legacy::inner::*` (a policy wildcard): the harness's binder
        // (ledger row 83) binds names, not wildcards, so it is `unbound no_unit`.
        "stay_target_wildcard" => (H, "H: the harness binds no policy wildcard target"),
        // WP-220 fix round 4 (design 220r2 §1): the plan keeps a key of C language
        // linkage. `slip declare` covers it with itself and verify finds it `unfit` (`kept
        // unfit <key16> <name>`): a C-linkage entity is a member of every namespace one of
        // its declarations is in, and one key cannot say which (`spec/verify.md` §2.3,
        // §8). Fails closed, a right image over-rejected until the walk counts a C-linkage
        // entity's declarations one by one (the C-linkage package, open item O1).
        "c_linkage_stayer" => (P1, "P1: the plan keeps a C-linkage key, unfit until O1's package"),
        // WP-220 re-check b Q4: a right image rejected because Kiln declares the
        // elaborated `struct MB` of `friend int ::acme::fs<>(struct MB *);` (inside
        // `legacy::A`) in `acme`; clang and gcc find `legacy::MB`. Kiln WP-3868; the
        // right outcome is `c1v_friend_spec_right_image_verifies`, ignored until it lands.
        "kiln_friend_elaborated_scope" => {
            (K, "K: Kiln WP-3868: a friend's elaborated type declared in the wrong scope")
        }
        // (`directive_user_split`, the DU class of design 232r, was retired by WP-245:
        // Kiln WP-4004 records every row's directive path, and the reference render
        // requalifies a name whose path splits from its use (DU-1, `directive_keep`).)
        // Design 232r §3.1 (TU-local identity): two copies of one TU-local unit, one per
        // file (the same directive in the unnamed namespaces of two files of one TU), are
        // two units to the fold, so one stays and one moves. Verify counts the moved copy
        // stale (`stale … moved <key16> acme::(anonymous namespace)::(unnamed)`): its
        // stated limit for a TU-local unit split across files of one TU (`spec/verify.md`
        // §2.3, `known_limit_tu_local_at_split_across_files_rejected`), one raw key for
        // both. Fails closed, a right image rejected.
        "tu_local_one_key" => {
            (P1, "P1: verify's stated limit: two TU-local units of one key, one moves")
        }
        // (`kiln_km2_asm_extent` (3 pins) and `kiln_wp4009_friend_class_through_directive`
        // (1 pin) were retired by WP-241: Kiln WP-4000 records a direct file-scope `asm`'s
        // declaration extent, and Kiln WP-4009 binds `friend class Y;` through a
        // using-directive in the innermost namespace, as clang 19 does. All 4 verify.)
        // Review 232c N 1, design 09's S5 arrival: a dependency's more constrained
        // `acme::g` arrives at a call of the moved `g` (a template-id), and the fold pins
        // nothing for an arrival. Verify reports `changed`. Fails closed, a wrong image
        // rejected.
        "s5_arrival" => (P1, "P1: a dependency's overload arrives at a moved call (S5)"),
        _ => panic!("relocate_render.p1: unknown class `{class}`"),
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
/// The use `Y` in `Mine` is `legacy::Y` (clang: `'Y':'legacy::Y'`), not
/// `legacy::legacy::Y`: marked so before WP-220, a wrong post-image only `slip verify` saw.
#[test]
fn render_mf1_wb1_file_scope_and_nested_views() {
    let r = run(
        "wb1",
        &[
            ("x.h", "namespace legacy {\nstruct Y {};\n}\n"),
            (
                "m.cpp",
                "#include \"x.h\"\nnamespace legacy {\n#include \"x.h\"\n\
                 struct Mine { $(Y|legacy::Y) a; };\n}\n\
                 $(legacy::Y) g1;\n$(legacy::legacy::Y) g2;\n$(legacy::Mine) g3;\n",
            ),
        ],
        &one("m.cpp"),
        "",
    );
    assert!(r.refused(0, "x.h", IS), "{}", r.summary());
    assert!(r.stays("legacy::Y") && r.stays("legacy::legacy::Y"), "{}", r.summary());
    // A certified wrap holds the inclusion's text, so the includer's other unit moves.
    assert!(!r.refused(1, "m.cpp", BlockRefusalKind::StayNotHonoured), "{}", r.summary());
    assert!(!r.stays("legacy::Mine"), "{}", r.summary());
    assert_t1_verified("wb1", &r, &["m.cpp"]);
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
        // Two member texts, one per branch. WP-300 (194r §2.3): the stayer `sfn` lies in
        // the other inclusion's skipped group (a `SkippedGroup` barrier), in no run, so
        // the root refuses `stay_not_honoured` and `Y` is pinned (it moved when the
        // block split by its bytes).
        assert!(r.refused(0, "x.h", BlockRefusalKind::StayNotHonoured), "{tag}: {}", r.summary());
        assert!(r.stays("legacy::sfn") && r.stays("legacy::Y"), "{tag}: {}", r.summary());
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
    // WP-252 H-F (`hf_kept_whole`, carried): `helper` stays inside the refused span, so
    // the root refuses `stay_not_honoured` too and `Mine` stays with it (was: moved).
    assert!(hf_kept_whole(&r, "h.h"), "{}", r.summary());
    assert!(r.stays("legacy::Mine"), "{}", r.summary());
    assert_eq!(r.dispositions("h.h"), [BlockDisposition::AllStayers], "{}", r.summary());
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
    assert_eq!(
        r.reasons("legacy::Mine"),
        [StayReason::S4Adl, StayReason::S7Primary],
        "{}",
        r.summary()
    );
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
    // The deferred pattern is a declaration without a physical definition.
    // Only the instantiated friend binds the separate namespace declaration.
    // The two dispositions meet in the member span and the renderer refuses
    // that opening in round one, then keeps its units together via pins.
    assert!(r.refused(0, "h.h", BlockRefusalKind::StayNotHonoured), "{}", r.summary());
    assert!(r.refused(0, "h.h", IS), "{}", r.summary());
    assert_eq!(r.reasons("legacy::Other"), [StayReason::S6Pin], "{}", r.summary());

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
    assert!(r.refused(0, "h.h", BlockRefusalKind::StayNotHonoured), "{}", r.summary());
    assert!(r.refused(0, "h.h", IS), "{}", r.summary());
    assert_eq!(r.reasons("legacy::Other"), [StayReason::S6Pin], "{}", r.summary());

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
    assert!(r.refused(0, "h.h", BlockRefusalKind::StayNotHonoured), "{}", r.summary());
    assert!(r.refused(0, "h.h", IS), "{}", r.summary());
    assert_eq!(r.reasons("legacy::Mine"), [StayReason::S6Pin], "{}", r.summary());
    assert_eq!(r.reasons("legacy::Other"), [StayReason::S6Pin], "{}", r.summary());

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
    assert!(r.refused(0, "h.h", BlockRefusalKind::StayNotHonoured), "{}", r.summary());
    assert!(r.refused(0, "h.h", IS), "{}", r.summary());
    assert_eq!(r.reasons("legacy::Other"), [StayReason::S6Pin], "{}", r.summary());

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
    assert!(r.refused(0, "h.h", BlockRefusalKind::StayNotHonoured), "{}", r.summary());
    assert!(r.refused(0, "h.h", IS), "{}", r.summary());
    assert_eq!(r.reasons("legacy::Mine"), [StayReason::S6Pin], "{}", r.summary());
    assert_eq!(r.reasons("legacy::Other"), [StayReason::S6Pin], "{}", r.summary());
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

fn wp304_bound_function_case(tag: &str, before_class: &str) {
    let source = format!(
        "{before_class}\n\
         namespace legacy {{ struct C {{ friend int f(); private: static constexpr int n = 3; }}; }}\n\
         namespace legacy {{ int f() {{ return C::n; }} }}\n\
         namespace legacy {{ struct Other {{}}; }}\n\
         int main() {{ return $(legacy::f)() != 3; }}\n"
    );
    let r = run(tag, &[("a.cpp", &source)], &one("a.cpp"), "stay legacy::f\n");
    assert_eq!(r.reasons("legacy::C"), [StayReason::S7Primary], "{}", r.summary());
    assert!(!r.stays("legacy::Other"), "{}", r.summary());
}

#[test]
fn wp304_visible_unqualified_friend_ties_to_its_existing_function() {
    wp304_bound_function_case("wp304_visible_friend", "namespace legacy { int f(); }");
}

#[test]
fn wp304_hidden_friend_ties_to_its_later_namespace_definition() {
    wp304_bound_function_case("wp304_later_friend", "");
}

#[test]
fn wp304_non_dependent_pattern_ties_without_an_instance() {
    let source = "namespace legacy { struct Peer {}; }\n\
                  namespace legacy { template<class T> struct C { friend struct Peer; }; }\n\
                  namespace legacy { struct Other {}; }\n";
    let r = run("wp304_final_pattern", &[("a.cpp", source)], &one("a.cpp"), "stay legacy::Peer\n");
    assert_eq!(r.reasons("legacy::C"), [StayReason::S7Primary], "{}", r.summary());
    assert!(!r.stays("legacy::Other"), "{}", r.summary());
}

#[test]
fn wp434_pattern_friends_move_with_their_namespace_entities() {
    let source = "namespace legacy {\n\
                  template<class T> struct Expected {\n\
                    template<class U> friend struct Expected;\n\
                  };\n\
                  template<class T> struct Owner {\n\
                    template<class U> friend struct Later; private: int n = 3;\n\
                  };\n\
                  template<class U> struct Later { int get() { return Owner<U>{}.n; } };\n\
                  }\n\
                  int main() { $(legacy::Expected)<int> e; (void)e; \
                    return $(legacy::Later)<int>{}.get() != 3; }\n";
    let r = run("wp434_pattern_friends", &[("a.cpp", source)], &one("a.cpp"), "");
    for name in ["legacy::Expected", "legacy::Owner", "legacy::Later"] {
        assert!(!r.stays(name), "{name}: {}", r.summary());
    }
}

#[test]
fn wp304_deferred_friend_ties_union_the_instance_bindings() {
    let h = "#pragma once\n\
             namespace legacy { inline void f(int) {} }\n\
             namespace legacy { inline void f(long) {} }\n\
             namespace legacy { inline void f(double) {} }\n\
             namespace legacy { template<class T> struct C { friend void f(T); }; }\n";
    let a = "#include \"h.h\"\nusing AI = $(legacy::C)<int>;\nstatic_assert(sizeof(AI) > 0);\n";
    let b = "#include \"h.h\"\nusing BL = $(legacy::C)<long>;\nstatic_assert(sizeof(BL) > 0);\n";
    let uninstantiated = run(
        "wp304_no_instance",
        &[("h.h", h), ("a.cpp", "#include \"h.h\"\n")],
        &one("a.cpp"),
        "stay legacy::f(int)\n",
    );
    assert!(!uninstantiated.stays("legacy::C"), "{}", uninstantiated.summary());
    assert!(!uninstantiated.stays("legacy::f(long)"), "{}", uninstantiated.summary());

    let instantiated = run(
        "wp304_two_observers",
        &[("h.h", h), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        "stay legacy::f(int)\n",
    );
    for name in ["legacy::C", "legacy::f(long)"] {
        assert_eq!(
            instantiated.reasons(name),
            [StayReason::S7Primary],
            "{}",
            instantiated.summary()
        );
    }
    assert!(!instantiated.stays("legacy::f(double)"), "{}", instantiated.summary());
}

#[test]
fn wp304_qualified_friend_is_an_ordinary_reference() {
    let source = "namespace legacy { int f() { return 3; } }\n\
                  namespace legacy { struct C { friend int $(legacy::f)(); }; }\n\
                  int main() { return $(legacy::f)() != 3; }\n";
    let r = run("wp304_qualified_friend", &[("a.cpp", source)], &one("a.cpp"), "stay legacy::f\n");
    assert!(!r.stays("legacy::C"), "{}", r.summary());
}

#[test]
fn wp304_non_dependent_friend_with_no_entity_refuses() {
    let source = "namespace legacy { struct C { friend int; }; }\n";
    let Err((tree, _scratch, error)) =
        Fixture::try_build("wp304_unbound_friend", &[("a.cpp", source)], &one("a.cpp"))
    else {
        panic!("the unbound friend produced a plan input");
    };
    let (ok, diag) = clang_main_syntax(tree.root(), "a.cpp");
    assert!(ok, "{diag}");
    assert_eq!(error, "unit_unknown: friend of legacy::C under --from has no recorded binding");
}

/// C2: a hidden friend of a read-only class template (the review's reduction). The
/// friend in the pattern is an entity of its own (WJ3), defined in `R`. Both are
/// read-only and stay (S1). The friend needs no member span: its ownership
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

/// WP-220 finding R1 (closed by WP-232): the reference render edits owned files only and
/// leaves read-only headers (`dep/e.h`) byte-identical.
#[test]
fn render_wp220_r1_readonly_header_unedited() {
    let dep = "namespace legacy {\ntemplate <class U> constexpr int fsp(U u) { return u.p; }\n\
               template <class T> struct FS { friend constexpr int $(fsp|legacy::fsp)<>(FS); \
               private: int p = 10; };\n}\n";
    let a = "#include \"dep/e.h\"\nstatic_assert($(legacy::fsp)($(legacy::FS)<int>{}) == 10);\n\
             namespace legacy { int fa() { return 0; } }\n";
    let r = run("wp220_r1", &[("dep/e.h", dep), ("a.cpp", a)], &one("a.cpp"), "");
    let root = r.fx.tree.root();
    let pre = std::fs::read_to_string(root.join("zz_pre/dep/e.h")).unwrap();
    let post = std::fs::read_to_string(root.join("zz_post/dep/e.h")).unwrap();
    assert_eq!(pre, post, "the render edited the read-only dep/e.h");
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
/// The wrap holds the outer include, letting `Z` move.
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
    assert!(!r.refused(0, "m.cpp", BlockRefusalKind::StayNotHonoured), "{}", r.summary());
    assert!(!r.stays("legacy::Z"), "{}", r.summary());
    assert_eq!(r.dispositions("m.cpp"), [BlockDisposition::Mixed], "{}", r.summary());
    assert_t1_verified("sf1_d8", &r, &["m.cpp"]);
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
fn fold_error(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
) -> ExtractFailure {
    let fx = match Fixture::try_build(tag, files, obs) {
        Ok(fx) => fx,
        Err((tree, scratch, e)) => return (tree, scratch, format!("extract: {e}")),
    };
    let mut opts = FoldOptions::new(rule(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
    opts.policy = Policy::parse(policy).unwrap();
    match fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts) {
        Ok(out) => panic!(
            "{tag}: expected the fold to fail closed; it gave {:?}",
            out.file_parts.values().map(|p| &p.blocks).collect::<Vec<_>>()
        ),
        Err(e) => {
            let Fixture { tree, _tree_parent: scratch, .. } = fx;
            (tree, scratch, e.to_string())
        }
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
    let (_tree, _scratch, e) =
        fold_error("mff1_root_by_headers_no_stayer", &[begin, end, x, a], &one("a.cpp"), "");
    assert!(e.contains("unit_unknown: owned unit legacy::Y"), "{e}");
    let x2 = ("x.h", "#include \"begin.h\"\nstruct Y { int v; };\nint w();\n#include \"end.h\"\n");
    let a2 = (
        "a.cpp",
        "#include \"x.h\"\nint f(legacy::Y &y) { return y.v + legacy::w(); }\n\
         namespace legacy {\nstruct Mine {};\n}\nlegacy::Mine gm;\n",
    );
    let (_tree, _scratch, e) =
        fold_error("mff1_root_by_headers_s2", &[begin, end, x2, a2], &one("a.cpp"), "");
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
    let (_tree, _scratch, e) =
        fold_error("mff1_root_by_headers_spec", &[begin, end, x4, a4], &one("a.cpp"), "");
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
            // WP-252 H-F (`hf_kept_whole`, carried): the root is kept whole (was: B and Z moved).
            ("stay_inside", "stay legacy::Q\n", true, true, true),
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
            "#include \"x.h\"\nint f($(legacy::Y) &y, $(legacy::Z) &z) {{ return y.v + z.v + legacy::w(); }}\n{MINE7}"
        );
        let tag = format!("sfg1_braced_{lk}_s2_inside");
        let r = run(&tag, &[("x.h", &x), ("a.cpp", &a)], &one("a.cpp"), "");
        // WP-252 H-F (`hf_kept_whole`, carried): the root is kept whole (was: Z moved).
        assert!(r.stays("legacy::Y") && r.stays("legacy::Z"), "{tag}: {}", r.summary());
        assert!(hf_kept_whole(&r, "x.h"), "{tag}: {}", r.summary());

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
            // An include's file-text cuts enclose the whole linkage block.
            assert!(!hf_kept_whole(&r, "x.h"), "{tag}: {}", r.summary());
            assert!(!r.stays("legacy::B"), "{tag}: {}", r.summary());
            assert_eq!(r.stays("legacy::Y"), pn == "stay_inside", "{tag}: {}", r.summary());
            assert_t1_verified(&tag, &r, &["a.cpp"]);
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
    let (_tree, _scratch, e) = fold_error(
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
        let (_tree, _scratch, e) = fold_error(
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
    let (_tree, _scratch, e) = fold_error(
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
/// program with `clang++-19` (gate prerequisite checked by `cargo xtask ci` preflight):
/// the pre image must link, and so must the post image.
fn link(tag: &str, done: &Done, mains: &[&str]) {
    link_exits(tag, done, mains);
}

/// [`link`], and each program's exit status (`None` when it is killed). Each image is
/// linked from its objects, built once per process for its content ([`PreImage`]:
/// WP-249 fix round 4, CI cost; one image of several cases or policies is built
/// once), and run. Only when that gives no status is the image compiled and linked
/// from its sources, for clang's diagnostics, and only a failure to link fails.
fn link_exits(tag: &str, done: &Done, mains: &[&str]) -> [Option<i32>; 2] {
    let cc = oracle::oracle();
    let root = done.fx.tree.root();
    let observers: Vec<(String, Vec<String>)> =
        mains.iter().map(|m| ((*m).to_owned(), Vec::new())).collect();
    ["zz_pre", "zz_post"].map(|img| {
        let dir = root.join(img);
        let files: Vec<(&str, Vec<u8>)> = done
            .fx
            .sources
            .iter()
            .map(|(rel, _, _)| (rel.as_str(), std::fs::read(dir.join(rel)).unwrap_or_default()))
            .collect();
        let image = PreImage::new(&dir, files.iter().map(|(r, b)| (*r, b.as_slice())), &observers);
        let exit = image.with(|b, d| b.exit(cc, d, &observers));
        if exit.is_none() {
            let o = cc
                .link()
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
        exit
    })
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

/// WP-252 (design 195-Ka §2.2, rule H-F), **carried over-stay**: this harness renders
/// runs, so it folds `Wired`. A stayer that lies in a refused member span (`macro_body`,
/// `include_split`) has no run in that round, so its root refuses `stay_not_honoured`
/// beside that refusal and pins every mover of its subtree: the cured image keeps the
/// whole root in `legacy`. Before WP-252 the root was renamed around a wrapped stayer and
/// its other members moved; that image compiled, so these are over-stays carried for K6a
/// (WP-194), not fixes. True when round `0` of `rel` holds that refusal.
fn hf_kept_whole(r: &Done, rel: &str) -> bool {
    r.refused(0, rel, BlockRefusalKind::StayNotHonoured)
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
    let (_tree, _scratch, e) =
        fold_error("mfh1_a4_stay_x_bare", &a4_files(false), &A4_OBS, "stay x\n");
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
    let (_tree, _scratch, e) = fold_error(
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
    let (_tree, _scratch, e) = fold_error(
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
/// `moves legacy::inner::x` name the inner one. Both declarations are used only in
/// `sizeof`, so only the explicit stay policy holds one. A bare `stay x` or `moves x`
/// names nothing, though nothing else is called `x`.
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
    assert!(!r.out.stay_set.contains(&lx) && !r.stays("legacy::g"), "sfi4_inner_moves: {s}");
    link("sfi4_inner_moves", &r, &["g.cpp", "m.cpp"]);
    for pol in ["stay x\n", "moves x\n"] {
        let (_tree, _scratch, e) = fold_error("sfi3_bare", &files, &obs, pol);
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

/// A function template and an extern variable template are defined only in
/// a dependency. The ODR use in either observed translation unit holds them
/// so their calls and reads still link to the dependency's definitions.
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
    for (n, call) in
        [("used", "$(legacy::tf)(&i) + $(legacy::vt)<int> + "), ("other_observer", "u() + ")]
    {
        let m = format!(
            "#include \"x.h\"\nint u();\nint main() {{ int i = 0; return {call}$(legacy::tf|legacy::tf(int))(0) + \
             $(legacy::td)(0) + $(legacy::K){{}}.v == 4 ? 0 : 1; }}\n"
        );
        let other_use = if n == "other_observer" {
            "int observed(int *p) { return $(legacy::tf)(p) + $(legacy::vt)<int>; }"
        } else {
            ""
        };
        let d = format!("{dcpp}{other_use}");
        let files = [
            ("x.h", xh),
            ("dep/impl.cpp", dep),
            ("dep/use.cpp", use_),
            ("d.cpp", &d),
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
/// owner) is reached by a class partial specialisation with a requires-clause
/// lambda. The variable partial specialisation with the same lambda reaches
/// `key/cycle`. The plan names each unit and its cause. (`collision` is not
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
    for (t, x, m, unit, cause) in [
        ("class", xc, mc, "legacy::C2<", "local/closure-owner"),
        ("var", xv, mv, "legacy::vt<", "key/cycle"),
    ] {
        fr11_case(
            &format!("fr10_kl_unsupported_{t}"),
            &[("x.h", x), ("m.cpp", m)],
            &["m.cpp"],
            &KL_POLS,
            |pn, r| {
                let uk = unkeyed_causes(r, "x.h");
                assert!(
                    uk.iter().any(|(n, c)| n.starts_with(unit) && c.contains(cause)),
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
                        .any(|n| n.contains("refuse(unkeyed_unit)") && n.contains(cause)),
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
    for (img, exit) in ["zz_pre", "zz_post"].into_iter().zip(link_exits(tag, done, mains)) {
        assert_eq!(exit, Some(0), "{tag}: the {img} program's exit:\n{}", done.summary());
    }
}

/// WP-249 fix round 4 (own mutant `exits_pre_twice`, class "a claim of a check wider
/// than what it can see"): [`link_exits`] links and runs each image from its own files.
/// No other case's post image exits differently from its pre image, so the post
/// image's check was never seen to be its own. A post `main` returning 3 exits 3, and
/// a post image that does not link fails the check.
#[test]
fn link_exits_reads_each_image() {
    let x = "#pragma once\nnamespace legacy { inline int f() { return 0; } }\n";
    let m = "#include \"x.h\"\nint main() { return $(legacy::f)(); }\n";
    let r = run("lx_each", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    assert_eq!(link_exits("lx_each", &r, &["m.cpp"]), [Some(0), Some(0)], "{}", r.summary());
    let post = r.fx.tree.root().join("zz_post/m.cpp");
    let text = std::fs::read_to_string(&post).unwrap();
    assert!(text.contains("int main() { return acme::f(); }"), "{text}");
    let three = text.replace("int main() { return ", "int main() { return 3 + ");
    std::fs::write(&post, three).unwrap();
    assert_eq!(link_exits("lx_each_3", &r, &["m.cpp"]), [Some(0), Some(3)]);
    let unlinked =
        format!("{text}int undefined_here();\nint use_it() {{ return undefined_here(); }}\n");
    std::fs::write(&post, unlinked).unwrap();
    let r = std::panic::AssertUnwindSafe(&r);
    let broken = std::panic::catch_unwind(|| link_exits("lx_each_undef", *r, &["m.cpp"]));
    assert!(broken.is_err(), "a post image that does not link passes: {broken:?}");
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
/// opening, whose opening is pinned with it. And an explicit instantiation whose argument
/// is a keyless class template: until Kiln WP-5011 a use held by the namespace, recorded
/// at its position, so the opening holding it (and `Q` in it) was pinned; since WP-5011
/// the directive's written declaration, a declaration of `sp`, holds it, so `sp` stays
/// with the directive and `Q`, beside it, moves.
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
        |pn, r| {
            assert!(
                stays_either(r, "legacy::sp") && !stays_either(r, "legacy::Q"),
                "{pn}:\n{}",
                r.summary()
            );
        },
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

/// WJ3: a friend function or function template of a keyed or keyless class template.
/// The instantiated friend has one disposition with its class.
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
    let cc = oracle::oracle();
    let dir = r.fx.tree.root().join("zz_post");
    for (rel, pre, marks) in &r.fx.sources {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), render(&r, rel, pre, marks)).unwrap();
    }
    let (ok, _) = clang(cc, &dir, "m.cpp", &[]);
    assert!(!ok, "the kept spelling `legacy::b` compiles:\n{}", r.summary());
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
        |pn, d| {
            assert!(
                d.reasons("legacy::A").contains(&StayReason::S4Adl),
                "{pn}: kind 7 lost the non-member ADL hold:\n{}",
                d.summary()
            );
        },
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

/// Review N-3 (over-refusal retired by Design 227r §6.2 / WP-234): with
/// `using namespace legacy;` at file scope, ordinary lookup finds `legacy::rf` through
/// the directive and ADL finds it through `other`'s using-declaration (`Both`). Kiln's
/// lookup routes translate cleanly into kind-7 `lookup_holds` instead of refusing
/// `unit_unknown`; the fold converges and the post-image compiles, links and runs.
#[test]
#[allow(clippy::many_single_char_names, reason = "the files are named x, a, c and m")]
fn render_wp217_n3_using_directive_and_declaration_refuses() {
    let x = rf_x(true, false);
    let a = "#pragma once\nnamespace other { struct Z { int v; }; using ::legacy::rf; }\nusing namespace legacy;\n";
    let c = "#include \"x.h\"\n#include \"a.h\"\nint caller() { return rf(other::Z{}); }\n";
    let m = "#include \"x.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let r = run(
        "wp217_n3",
        &[("x.h", &x), ("a.h", a), ("c.cpp", c), ("m.cpp", m)],
        &[("c.cpp", &[]), ("m.cpp", &[])],
        "",
    );
    link_run("wp217_n3", &r, &["c.cpp", "m.cpp"]);
    assert!(stays_either(&r, "legacy::K"), "{}", r.summary());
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
    // (`Both`). Under Design 227r (WP-234), kind 7 records the disjunction
    // `adl_ns(Pinned[rf], [A]) ∨ ord_ns(Pinned[rf], dcall)`: `S4Adl` keeps `legacy::A` (so
    // ADL stays alive), allowing `legacy::dcall` to move cleanly to `acme::dcall`!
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
        stays(&["legacy::A"]),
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
    // KM4: `call` is written before `rf`, so only the instantiation's ADL finds `rf` through `K`.
    // Under Design 227r (WP-234), kind 7 records `adl_ns(Pinned[rf], [K])` (ADL-only, no holder),
    // so `S4Adl` keeps `K` while `call` moves cleanly unless pinned by policy.
    let x4 = "#pragma once\nnamespace legacy {\nstruct K { int v; };\ntemplate <class T> int call(T t) { return rf(t); }\n}\n";
    let r4 = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let m4 = "#include \"r.h\"\nint main() { return $(legacy::call)($(legacy::K){}) == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr12_km4_two_phase",
        &[("x.h", x4), ("r.h", &r4), ("m.cpp", m4)],
        &["m.cpp"],
        &[("none", ""), ("stay_call", "stay legacy::call\n")],
        stays(&["legacy::K"]),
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
    // SF-L2 (re-check l, mutant LM7) + Design 227r (WP-234): ordinary lookup (through
    // `using namespace legacy;` at file scope) and ADL (through `mk`'s closure type) both
    // find `rf`: `RefLookup::Both`. Because `ord_udir(Pinned[rf], Fixed, Fixed)` is always
    // alive, `rf(acme::mk)` still finds `legacy::rf` via the file-scope directive when
    // `dep/acme.h` is absent, so `mk` moves cleanly in `sfl2_both_closure`. In `_dep`,
    // `dep/acme.h` declares `acme::rf(F &)`, an S5 / P4 arrival (Design 227r §0 point 4):
    // `rf(acme::mk)` becomes ambiguous (clang++ rejects it, verify rejects it: `s5_arrival`).
    let xb = "#pragma once\nnamespace legacy {\ninline auto mk = [] { return 0; };\nstruct K { int v; };\n}\n";
    let rb = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let cb =
        "#include \"r.h\"\nusing namespace legacy;\nint caller() { return rf($(legacy::mk)); }\n";
    let mb = "#include \"r.h\"\nint caller();\nint main() { return caller() == 3 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    let dep = "#pragma once\nnamespace acme {\ntemplate <class F> int rf(F &) { return 7; }\n}\n";
    let cbd = format!("#include \"dep/acme.h\"\n{cb}");
    fr11_case(
        "sfl2_both_closure",
        &[("x.h", xb), ("r.h", &rb), ("c.cpp", cb), ("m.cpp", mb)],
        &["c.cpp", "m.cpp"],
        &[("none", ""), P_K],
        |_pn, _d| {},
    );
    for (pn, pol) in [("none", ""), P_K] {
        for (ord, obs) in [
            ("f", [("c.cpp", &[][..]), ("m.cpp", &[][..])]),
            ("r", [("m.cpp", &[][..]), ("c.cpp", &[][..])]),
        ] {
            let tag = format!("sfl2_both_closure_dep_{pn}_{ord}");
            let done = converge(
                &tag,
                &[("x.h", xb), ("r.h", &rb), ("dep/acme.h", dep), ("c.cpp", &cbd), ("m.cpp", mb)],
                &obs,
                pol,
            );
            let root = done.fx.tree.root();
            let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
            for (rel, pre, marks) in &done.fx.sources {
                let post = render(&done, rel, pre, marks);
                for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
                    std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
                    std::fs::write(d.join(rel), text).unwrap();
                }
            }
            let cc = oracle::oracle();
            for &(main, args) in &obs {
                let (ok, diag) = clang(cc, &pre_dir, main, args);
                assert!(ok, "{tag}: pre image of {main} failed:\n{diag}");
            }
            let (ok, diag) = clang(cc, &post_dir, "c.cpp", &[]);
            assert!(
                !ok && diag.contains("call to 'rf' is ambiguous"),
                "{tag}: expected S5 arrival ambiguity in c.cpp, got ok={ok}:\n{diag}"
            );
            if verify_target() {
                let kept = stayer_unit_ids(&done.out.stay_set, root, &pre_dir);
                let stays = policy_stays(pol);
                let img = verify_cli::Image {
                    pre: &pre_dir,
                    post: &post_dir,
                    observers: &obs,
                    declared: "relocate legacy => :: acme\n",
                    kept_keys: &kept,
                    stays: &stays,
                    std: "c++20",
                };
                let outcome =
                    verify_cli::try_verify(&verify_cli::slip_bin(), &root.join("zz_verify"), &img)
                        .unwrap_or_else(|e| panic!("{tag}: try_verify failed: {e}"));
                match outcome {
                    verify_cli::Outcome::Rejected(r) => {
                        assert!(
                            r.lines.iter().any(|l| {
                                l.starts_with("observers ") && l.contains("not_parsed=1")
                            }) && r.lines.iter().any(|l| l == "verdict not_verified"),
                            "{tag}: expected S5 arrival not_parsed=1 rejection: {:?}",
                            r.lines
                        );
                    }
                    verify_cli::Outcome::Verified => {
                        panic!("{tag}: S5 arrival (ambiguous rf) must not verify!");
                    }
                    verify_cli::Outcome::Failed(msg) => {
                        panic!("{tag}: verify failed unexpectedly: {msg}");
                    }
                }
            }
        }
    }
}

/// WK1 since Kiln WP-5011: ADL through a closure written in an explicit instantiation's
/// declarator. Before WP-5011 the closure's parameter was a parameter of no function, so
/// the bringer was held by no declaration and the fold failed closed (WK2 below still
/// does). WP-5011 adopts the directive's parameters onto its written declaration (Kiln
/// `spec/ast.md` §18.3.2): the bringer is held, so the fold ties the directive (a
/// declaration of `sp`) to `rf` and it stays with it, while `Q`, beside it in the opening,
/// moves. The images compile, link and run; verify leaves them indeterminate (the closure's
/// specialisations, class `I_requires` in `relocate_render.p1`), so this fails closed one
/// step later than before, never wrong.
#[test]
fn render_fr12_keyless_directive_closure_holds_the_bringer() {
    let x = "#pragma once\nnamespace legacy {\nstruct K { int v; };\ntemplate <class T> int sp(T t) { return rf(t); }\n}\n";
    let r = format!("#pragma once\n#include \"x.h\"\nnamespace legacy {{\n{RF}}}\n");
    let y = "#include \"r.h\"\nnamespace legacy {\ntemplate int sp(decltype([] { return 0; }));\nstruct Q { int v = 2; };\n}\n\
             int yv() { return $(legacy::Q){}.v; }\n";
    let m = "#include \"r.h\"\nint yv();\nint main() { return yv() == 2 && $(legacy::K){}.v == 0 ? 0 : 1; }\n";
    fr11_case(
        "fr12_wk1_directive",
        &[("x.h", x), ("r.h", &r), ("y.cpp", y), ("m.cpp", m)],
        &["y.cpp", "m.cpp"],
        &KL_POLS,
        |pn, d| {
            assert!(
                stays_either(d, "legacy::sp") && !stays_either(d, "legacy::Q"),
                "{pn}: the directive stays with `rf`, `Q` moves:\n{}",
                d.summary()
            );
        },
    );
}

/// WK2 fails closed when the declaration the tie needs is held by no unit: a namespace
/// alias declared in a `static_assert`'s lambda (owned by the namespace's own text). The
/// pre image compiles, links and runs. (WK1, ADL through a closure written in an explicit
/// instantiation's declarator, failed closed here too until Kiln WP-5011 held its bringer:
/// `render_fr12_keyless_directive_closure_holds_the_bringer`.)
#[test]
fn render_fr12_keyless_unheld_fails_closed() {
    let rfc =
        "template <class T> requires ([] { return true; }()) constexpr int rf(T) { return 3; }\n";
    let x2 = format!("#pragma once\nnamespace legacy {{\n{rfc}struct K {{ int v; }};\n}}\n");
    let y2 = "#pragma once\n#include \"x.h\"\nnamespace legacy {\nstatic_assert([] { namespace L = ::legacy; return \
              L::rf(0) == 3; }());\nstruct Q { int v = 2; };\n}\n";
    let m2 = "#include \"y.h\"\nint main() { return legacy::Q{}.v == 2 && legacy::K{}.v == 0 ? 0 : 1; }\n";
    let (_tree, _scratch, e) = fold_error(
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
    let cc = oracle::oracle();
    let t_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let t = Tree::new(
        &t_parent,
        "fr12_unheld_pre",
        &[("x.h", x2.as_bytes()), ("y.h", y2.as_bytes()), ("m.cpp", m2.as_bytes())],
    )
    .expect("create tree");
    let dir = t.root();
    let o = cc
        .link()
        .args(["-std=c++20", "-Wno-everything"])
        .arg(format!("-I{}", dir.display()))
        .arg(dir.join("m.cpp"))
        .arg("-o")
        .arg(dir.join("b.out"))
        .output()
        .expect("run clang++");
    assert!(o.status.success(), "b.out: {}", String::from_utf8_lossy(&o.stderr));
    let st = proc::built(&dir.join("b.out")).status().expect("run");
    assert!(st.success(), "b.out exits {st}");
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
            assert!(stays_either(r, &owner), "{pn}: {owner} moves:\n{s}");
            assert!(
                r.reasons(&owner).contains(&StayReason::S4Adl),
                "{pn}: {owner} not held by S4Adl:\n{s}"
            );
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
                // The direct case ODR-uses bx. The other cases exercise the
                // declaration tie with a policy stay and with no ODR use.
                assert_eq!(cb, t == "direct" || pn == "stay_cb", "{t} {pn}:\n{s}");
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
            assert!(stays_either(r, owner), "{t} {pn}: {owner} moves:\n{s}");
            assert!(
                r.reasons(owner).contains(&StayReason::S4Adl)
                    || tied_at(r, "x.h", "legacy::rf", owner),
                "{t} {pn}: {owner} not held by S4Adl or WJ2:\n{s}"
            );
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
///
/// The verifier reads keyed Alias and `DefaultArg` units in the real pre-image.
/// Kiln WP-4651 supplies the keys. WP-4696 and WP-4712 complete the
/// dependent value lookups in the `BitWidth` and libstdc++ defaults.
#[test]
fn render_wp221_llvm_bitmask_model_verifies_complete_default_arguments() {
    wp221_llvm_bitmask("none", "");
}

/// The `FPClassTest` stay policy exercises the macro buddy and ADL holds.
/// The converged plan stays in place and verifies with the same complete
/// default argument accounts as
/// [`render_wp221_llvm_bitmask_model_verifies_complete_default_arguments`].
#[test]
fn render_wp221_llvm_bitmask_stay_enum_verifies_complete_default_arguments() {
    wp221_llvm_bitmask("stay_fpclasstest", "stay legacy::FPClassTest\n");
}

/// Check the complete accounts on the real `BitmaskEnum` observer.
fn assert_bitmask_complete_default_arguments(fx: &Fixture) {
    const BIT_WIDTH: &str =
        "bindings in default argument 2 of legacy::BitWidth for <legacy::Flags>";
    let observer = fx.tree.observer("m.cpp", &fx.std, &[]);
    let ownership = fx.ownership.clone();
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    opts.odr_uses = true;
    opts.written = true;
    let (_, out) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(&observer, slip_model::Phase::Map, 1, opts, |unit| {
                let subject_path =
                    |file: FileId| unit.real_path(file).map_or_else(Vec::new, <[u8]>::to_vec);
                let rules = slip_model::keys::RuleTable::empty();
                let ro =
                    slip_digest::ReadOnlyFiles::new(Some(&ownership), unit.sm(), &subject_path);
                let input = slip_digest::Input {
                    ast: unit.ast(),
                    sm: unit.sm(),
                    subject_path: &subject_path,
                    inclusions: unit.inclusions(),
                };
                let options = slip_digest::Options {
                    names: true,
                    detail: slip_digest::Detail::All,
                    rule_use: false,
                    ..slip_refactor::relocate::digest_options(&rules, &ro)
                };
                slip_digest::digest(&input, &options)
            })
        })
        .expect("spawn the bitmask observer")
        .join()
        .expect("join the bitmask observer")
        .expect("parse the bitmask observer");
    let out = out.expect("the real bitmask pre image parses");
    let counter = |suffix: &str| {
        let name = format!("digest.substitution.{suffix}");
        out.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
    };
    for kind in ["alias", "default_arg"] {
        let keys = counter(&format!("keys.{kind}"));
        assert!(keys > 0, "no {kind} keys: {:?}", out.counters);
        assert_eq!(counter(&format!("units.{kind}")), keys, "{kind}");
    }
    assert_eq!(counter("unkeyed.default_arg"), 0);
    assert_eq!(counter("sentinels"), 0);
    assert_eq!(counter("unaccounted"), 0);
    assert!(out.causes.is_empty(), "{:?}", out.causes);
    assert!(out.names.iter().any(|(_, name)| name == BIT_WIDTH));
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
             \x20 (void)&$(legacy::inverse_fabs);\n\
             \x20 return any(t) && any(f) && $(legacy::fneg)(t) == t ? 0 : 1;\n}\n";
    {
        let tag = format!("wp221_llvm_bitmask_{pn}");
        let r = run(&tag, &[("bm.h", &bm), ("fp.h", fp), ("m.cpp", m)], &one("m.cpp"), pol);
        assert_bitmask_complete_default_arguments(&r.fx);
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
        // `fneg` and `inverse_fabs` are odr-used with no visible definition (S2).
        // Their reach is forward-only and is reported lost when `FPClassTest`
        // moves (WP-407).
        assert!(stays_either(&r, "legacy::fneg"), "{tag}:\n{s}");
        let mut lost: Vec<(&str, &str)> = r
            .out
            .adl_reach_lost
            .iter()
            .map(|l| {
                let f = l.function_name.split('(').next().unwrap_or_default();
                (f, l.from_name.as_str())
            })
            .collect();
        lost.sort_unstable();
        if pol.is_empty() {
            assert!(!stays_either(&r, "legacy::FPClassTest"), "{tag}:\n{s}");
            assert_eq!(
                lost,
                [
                    ("legacy::fneg", "legacy::FPClassTest"),
                    ("legacy::inverse_fabs", "legacy::FPClassTest")
                ],
                "{tag}:\n{s}"
            );
        } else {
            assert!(stays_either(&r, "legacy::FPClassTest"), "{tag}:\n{s}");
            assert!(lost.is_empty(), "{tag}: {lost:?}\n{s}");
        }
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
    let files = [("x.h", xh.as_str()), ("m.cpp", m.as_str())];
    let r = run("wp221_libcxx_has_xxx_macro_ns_none", &files, &one("m.cpp"), "");
    check("none", &r);

    // The reference renderer models a renamed header. Rule M keeps the
    // macro header and emits a leading cut, which the engine image exercises.
    let tag = "wp221_libcxx_has_xxx_macro_ns_stay_k";
    let r = converge(tag, &files, &one("m.cpp"), "stay legacy::K\n");
    check("stay_k", &r);
    assert_t1_verified(tag, &r, &["m.cpp"]);
    let image = engine_text(&r, "x.h");
    assert!(image.contains("#define BEGIN_NS namespace legacy {"), "{image}");
    assert!(image.contains("} namespace acme { struct false_type"), "{image}");
    assert!(image.contains("} namespace legacy { struct K"), "{image}");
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
                // WP-252 H-F (`hf_kept_whole`, carried): K stays with the root (was: moved).
                assert!(hf_kept_whole(r, "x.h"), "{pn}:\n{}", r.summary());
                assert!(stays_either(r, "legacy::K"), "{pn}:\n{}", r.summary());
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
                    // WP-252 H-F (`hf_kept_whole`, carried): J and K stay (was: moved).
                    assert!(hf_kept_whole(r, "x.h"), "{pn}:\n{s}");
                    assert!(stays_either(r, "legacy::J"), "{pn}:\n{s}");
                    assert!(stays_either(r, "legacy::K"), "{pn}:\n{s}");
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
        // No macro tie refuses. WP-300 (194r §2.3): a staying `A` is macro-written, in a
        // `MacroExpansion` barrier and so in no run: the root refuses `stay_not_honoured`
        // and `J` and `K` are pinned (they moved before W1).
        let a = pn == "stay_A";
        assert!(!r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{pn}:\n{s}");
        assert_eq!(hf_kept_whole(&r, "x.h"), a, "{pn}:\n{s}");
        assert_eq!(stays_either(&r, "legacy::A"), a, "{pn}:\n{s}");
        assert_eq!(stays_either(&r, "legacy::J"), pn == "stay_J" || a, "{pn}:\n{s}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K" || a, "{pn}:\n{s}");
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
        // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps the root whole, so
        // J and K stay too (was: moved).
        assert_eq!(hf_kept_whole(&r, "x.h"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::J"), pn == "stay_J" || coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K" || coupled, "{pn}:\n{sum}");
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
    // WP-252 H-F (`hf_kept_whole`, carried): `A` sits in a refused macro span, so the
    // root is kept whole and J and K stay too (was: moved), but only by the refusal's
    // pin: the external using ties neither.
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert_eq!(r.reasons("legacy::J"), [StayReason::S6Pin], "{}", r.summary());
    assert_eq!(r.reasons("legacy::K"), [StayReason::S6Pin], "{}", r.summary());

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
    // WP-252 H-F (`hf_kept_whole`, carried): the root is kept whole, so `inner::I` stays
    // too (was: moved), but only by the refusal's pin, never tied to `A`.
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert_eq!(
        r.reasons("legacy::inner::I"),
        [StayReason::S6Pin],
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
        // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps the root whole, so
        // J and K stay too (was: moved).
        assert_eq!(hf_kept_whole(&r, "x.h"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::J"), pn == "stay_J" || coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K" || coupled, "{pn}:\n{sum}");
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
    // WP-252 H-F (`hf_kept_whole`, carried): `A` sits in a refused macro span, so the
    // root is kept whole and J and K stay too (was: moved), but only by the refusal's
    // pin: the external using ties neither.
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert_eq!(r.reasons("legacy::J"), [StayReason::S6Pin], "{}", r.summary());
    assert_eq!(r.reasons("legacy::K"), [StayReason::S6Pin], "{}", r.summary());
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
            // WP-252 H-F (`hf_kept_whole`, carried): J and K stay when coupled (was: moved).
            assert_eq!(hf_kept_whole(r, "x.h"), coupled, "{pn}:\n{s}");
            let j = pn == "stay_legacy_J" || coupled;
            assert_eq!(stays_either(r, "legacy::J"), j, "{pn}:\n{s}");
            assert_eq!(
                stays_either(r, "legacy::K"),
                pn == "stay_legacy_K" || coupled,
                "{pn}:\n{s}"
            );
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
        // `inner::S` is outside `inner::deep`: staying `S` does not pin `A`. Staying `A`
        // pins no `S` through the tie, but under WP-252 H-F (`hf_kept_whole`, carried) a
        // coupled stay keeps the root whole and `S` stays with it (was: moved).
        assert_eq!(hf_kept_whole(&r, "x.h"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::inner::S"), pn == "stay_S" || coupled, "{pn}:\n{sum}");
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
    // WP-252 H-F (`hf_kept_whole`, carried): J and K stay with the root (was: moved).
    assert!(hf_kept_whole(&r, "x.h"), "{s}");
    assert!(stays_either(&r, "legacy::J"), "{s}");
    assert!(stays_either(&r, "legacy::K"), "{s}");
}

/// WP-228 extra variants:
/// 1. Macro-written `using enum inner::E;` sharing its span with a class.
/// 2. Macro-written `using namespace al;` through a namespace alias `namespace al = inner;`.
/// 3. Unshared macro-written `using namespace inner;` (no co-written class): follows `inner`
///    in both directions with zero refusals and zero over-pinning of `A`.
/// 4. Two invocations `M(A); M(B);`: staying `A` refuses `macro_body` twice and keeps both
///    (WP-243; before it, a `content_key_split` read in the refused round 2).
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
            // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps K (was: moved).
            let coupled = matches!(pn, "stay_legacy_A" | "stay_legacy_inner_I");
            assert_eq!(hf_kept_whole(r, "x.h"), coupled, "{pn}:\n{s}");
            assert_eq!(
                stays_either(r, "legacy::K"),
                pn == "stay_legacy_K" || coupled,
                "{pn}:\n{s}"
            );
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
            // WP-300 (194r §2.3): `USE_INNER;` follows `inner`; staying with `I`, it is
            // macro-written, in no run, and the root refuses `stay_not_honoured`,
            // pinning `A`, `J` and `K` (no refusal and `A` moving before W1).
            let i = pn == "stay_legacy_inner_I";
            assert!(!r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{pn}:\n{s}");
            assert_eq!(r.refused_any(0, "x.h"), i, "{pn}:\n{s}");
            assert_eq!(hf_kept_whole(r, "x.h"), i, "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::A"), pn == "stay_legacy_A" || i, "{pn}:\n{s}");
            assert_eq!(stays_either(r, "legacy::inner::I"), i, "{pn}:\n{s}");
        },
    );

    // 4. Two invocations `M(A); M(B);` (each span ties the directive's `inner::I` to its
    //    class, WP-228). `none` and `stay legacy::K` move both copies. Under `stay
    //    legacy::A`, round 1 refuses `macro_body` at `M(A);` (pinning `I`), and round 2 at
    //    `M(B);` (pinning `B`): both refused rounds apply nothing. Before WP-243, Pass 5b
    //    read round 2's provisional sides (`M(A);`'s copy staying, `M(B);`'s in a refused
    //    span) and failed `content_key_split`, check d N-1's class; fix round 1 of WP-232
    //    pinned `B` by the collision instead, which design 232r §5.5 retired. Read in the
    //    refusal-free round 3, both copies stay and nothing collides.
    let x_two = "namespace inner { struct I { int i; }; }\n\
                 #define M(n) using namespace inner; struct n { int v; }\n\
                 M(A);\nM(B);\nstruct K { int k; };\n";
    let use_two = "$(legacy::A){}.v == 0 && $(legacy::B){}.v == 0 && $(legacy::K){}.k == 0 \
                   && $(legacy::inner::I){}.i == 0";
    wp221_case("wp228_two_invocations", x_two, use_two, &["legacy::K"], |pn, r| {
        let s = r.summary();
        assert!(!stays_either(r, "legacy::A") && !stays_either(r, "legacy::B"), "{pn}:\n{s}");
        assert!(!stays_either(r, "legacy::inner::I"), "{pn}:\n{s}");
        assert_eq!(stays_either(r, "legacy::K"), pn == "stay_legacy_K", "{pn}:\n{s}");
    });
    {
        let xh = format!("namespace legacy {{\n{x_two}}}\n");
        let m = format!("#include \"x.h\"\nint main() {{ return {use_two} ? 0 : 1; }}\n");
        let r = run(
            "wp221_wp228_two_invocations_stay_legacy_A",
            &[("x.h", &xh), ("m.cpp", &m)],
            &one("m.cpp"),
            "stay legacy::A\n",
        );
        let s = r.summary();
        // WP-252 H-F (`hf_kept_whole`, carried): round 1 also refuses
        // `stay_not_honoured`, pinning every mover (`B`, `I`, `K`), so round 2 is clean
        // and K stays (was: three rounds, K moved).
        assert_eq!(r.rounds.len(), 2, "{s}");
        assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{s}");
        assert!(hf_kept_whole(&r, "x.h"), "{s}");
        for n in ["legacy::A", "legacy::B", "legacy::inner::I", "legacy::K"] {
            assert!(stays_either(&r, n), "{n}:\n{s}");
        }
    }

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
        let Err((_tree, _scratch, e)) = Fixture::try_build(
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
            // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps K (was: moved).
            assert_eq!(hf_kept_whole(r, "x.h"), coupled, "{pn}:\n{s}");
            assert_eq!(
                stays_either(r, "legacy::K"),
                pn == "stay_legacy_K" || coupled,
                "{pn}:\n{s}"
            );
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
            // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps K (was: moved).
            let coupled = pn != "none" && pn != "stay_legacy_K";
            assert_eq!(hf_kept_whole(r, "x.h"), coupled, "{pn}:\n{s}");
            assert_eq!(
                stays_either(r, "legacy::K"),
                pn == "stay_legacy_K" || coupled,
                "{pn}:\n{s}"
            );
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
            // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps K (was: moved).
            let coupled = pn != "none" && pn != "stay_legacy_K";
            assert_eq!(hf_kept_whole(r, "x.h"), coupled, "{pn}:\n{s}");
            assert_eq!(
                stays_either(r, "legacy::K"),
                pn == "stay_legacy_K" || coupled,
                "{pn}:\n{s}"
            );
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
            // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps K (was: moved).
            let coupled = pn != "none" && pn != "stay_legacy_K";
            assert_eq!(hf_kept_whole(r, "x.h"), coupled, "{pn}:\n{s}");
            assert_eq!(
                stays_either(r, "legacy::K"),
                pn == "stay_legacy_K" || coupled,
                "{pn}:\n{s}"
            );
        },
    );

    // 4. `inner::deep` populated only AFTER `M(A);` -> fails closed with `unit_unknown`.
    let x_after = "namespace legacy {\nnamespace inner::deep {}\n\
                   #define M(n) using namespace inner; struct n { int v; }\nM(A);\n\
                   namespace inner::deep { struct D { int d; }; }\n}\n";
    let m_after = "#include \"x.h\"\nint main() { return 0; }\n";
    let Err((_tree, _scratch, e)) = Fixture::try_build(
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
        // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps K (was: moved).
        assert_eq!(hf_kept_whole(&r, "x.h"), coupled, "{pn}:\n{sum}");
        assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K" || coupled, "{pn}:\n{sum}");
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
    // Untied: no `macro_body` refusal pins `inner::E`. WP-300 (194r §2.3): the staying
    // `A` is macro-written, in no run, so the root refuses `stay_not_honoured` and
    // every mover of its subtree is pinned, `inner::E` with them (it moved before W1).
    assert!(!r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert!(stays_either(&r, "legacy::inner::E"), "{}", r.summary());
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
            // WP-252 H-F (`hf_kept_whole`, carried): a coupled stay keeps K (was: moved).
            assert_eq!(hf_kept_whole(&r, "x.h"), coupled, "{tag}:\n{sum}");
            assert_eq!(stays_either(&r, "legacy::K"), pn == "stay_K" || coupled, "{tag}:\n{sum}");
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
    let Err((_tree, _scratch, e)) = Fixture::try_build(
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
    let Err((_tree, _scratch, e2)) = Fixture::try_build(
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

/// WP-221 fix round 1, F1 (superseded by Design 227r / WP-234): ADL on a staying
/// enumeration `F` finds `detail::operator|` through the using-declaration beside it in
/// `legacy`. With kind-7 `lookup_holds` (`S4Adl`), `using detail::operator|;` stays with
/// `F` under `stay legacy::F` while unrelated `K` moves — and under `stay legacy::K`,
/// `F` and the using-declaration move together without over-staying.
#[test]
fn render_wp221_f1_adl_using_silent() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let pols = [("none", ""), ("stay_F", "stay legacy::F\n"), ("stay_K", "stay legacy::K\n")];
    f1_case("silent", x, m, &pols, |pn, r| {
        assert_eq!(stays_either(r, "legacy::F"), pn == "stay_F", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::operator|"), pn == "stay_F", "{pn}:\n{}", r.summary());
    });
}

/// WP-220 fix round 4, Part B (design 220r2 §4; re-check d Q6 / N2, the
/// `using_declaration_unkept` pins): in the N60 shape under `stay legacy::F`, the planner's
/// `StaySetPart.kept` holds the keys of `F`, of the using-declaration that `S4Adl` keeps
/// beside it, and of that using-declaration's using-shadow (a unit of
/// its own whose text is the using-declaration's): contract E1, "every keyed unit whose
/// text stays". Under WP-234, `K` moves and is NOT in `kept`.
#[test]
fn stay_set_holds_a_kept_using_declaration_and_its_shadows() {
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> constexpr E operator|(E a, E b) { return E(unsigned(a) | unsigned(b)); }\n}\n\
             using $(detail|~x.h:constexpr E operator|:legacy::detail)::operator|;\n\
             enum F : unsigned { fx = 1, fy = 2 };\nstruct K { int v; };\n}\n";
    let m = "#include \"x.h\"\nint pick($(legacy::F) f) { return 0; }\nint pick(unsigned) { return 1; }\n\
             int main() { return pick($(legacy::fx|~x.h:fx =:legacy::fx) | $(legacy::fy|~x.h:fy =:legacy::fy)) + $(legacy::K){}.v; }\n";
    let r = converge(
        "fr4_partb_stay_F",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::F\n",
    );
    let kept = &r.out.stay_set.kept;
    let names = r.fx.names();
    let (lo, _) = range_of(&r, "x.h", "using detail::operator|;");
    let at: BTreeSet<Digest> = spans_of(&r, "x.h")
        .into_iter()
        .filter(|&((a, b), _)| a <= lo && lo < b)
        .flat_map(|(_, keys)| keys)
        .collect();
    // At the using-declaration's span: the using-declaration (`legacy::operator|`) and,
    // from Part B, its using-shadow (a member row with no ownership entity of its own).
    // WP-234 deleted WP-221's coarse span ties to `F` and `K`; `S4Adl` keeps `legacy::operator|`
    // (and `S7Primary` keeps its shadow) while `K` moves.
    let using_k = r.fx.key("legacy::operator|");
    let shadows: Vec<&Digest> = at.iter().filter(|&&k| k != using_k).collect();
    assert!(at.contains(&using_k), "{at:?} {names:?}");
    assert_eq!(shadows.len(), 1, "the using-shadow's row: {at:?} {names:?}");
    assert!(!names.values().any(|k| k == shadows[0]), "{names:?}");
    assert!(kept.contains(&r.fx.key("legacy::F")), "F missing from kept: {kept:?}");
    assert!(!kept.contains(&r.fx.key("legacy::K")), "K must move (not in kept): {kept:?}");
    for k in &at {
        assert!(
            kept.contains(k),
            "{k:?} (at the using-declaration) is not in `kept`: {kept:?}\n{}",
            r.summary()
        );
    }
}

/// WP-220 fix round 4, Part B's tie: `stay` of a using-declaration keeps its using-shadow
/// (a unit of its own at the same span, tied both ways) wherever the extract writes the
/// using-declaration's row: a plain root, an inline one, an `extern "C++"` block (the
/// subtree path) and an `#include`d file (W1). Without the tie the shadow is a mover at
/// the stayer's span: the block is refused again, pinning it, and never converges.
#[test]
fn stay_of_a_using_declaration_keeps_its_shadow() {
    let dep = "#pragma once\nnamespace dep_ns { inline int g() { return 0; } }\n";
    let using_decl = "using ::dep_ns::g;\n";
    for (tag, open, body, close) in [
        ("plain", "namespace legacy {\n", using_decl, "}\n"),
        ("inline", "inline namespace legacy {\n", using_decl, "}\n"),
        ("linkage", "namespace legacy {\n", "extern \"C++\" {\nusing ::dep_ns::g;\n}\n", "}\n"),
        ("included", "namespace legacy {\n", "#include \"u.h\"\n", "}\n"),
    ] {
        let hdr = format!(
            "#pragma once\n#include \"d.h\"\n{open}{body}inline int h() {{ return 1; }}\n{close}"
        );
        let main_cpp = "#include \"x.h\"\nint main() { return legacy::g() + legacy::h() - 1; }\n";
        let name = format!("fr4_tie_{tag}");
        let files = [("d.h", dep), ("u.h", using_decl), ("x.h", hdr.as_str()), ("m.cpp", main_cpp)];
        let r = converge(&name, &files, &one("m.cpp"), "stay legacy::g\n");
        let needle = if tag == "included" { "#include \"u.h\"" } else { "using ::dep_ns::g;" };
        let (lo, _) = range_of(&r, "x.h", needle);
        let at: BTreeSet<Digest> = spans_of(&r, "x.h")
            .into_iter()
            .filter(|&((span_lo, span_hi), _)| span_lo <= lo && lo < span_hi)
            .flat_map(|(_, keys)| keys)
            .collect();
        let names = r.fx.names();
        let using = names.iter().find(|(n, _)| *n == "legacy::g" || *n == "g").map(|(_, k)| *k);
        let using = using.unwrap_or_else(|| panic!("{name}: no using-declaration: {names:?}"));
        let h = names.iter().find(|(n, _)| n.ends_with("h()")).map(|(_, k)| *k).unwrap();
        let shadows: Vec<&Digest> = at.iter().filter(|&&k| k != using).collect();
        assert!(at.contains(&using), "{name}: {at:?} {names:?}");
        assert_eq!(shadows.len(), 1, "{name}: the using-shadow's row: {at:?} {names:?}");
        // An included declaration and its shadow stay within the include's wrap.
        assert_eq!(r.rounds.len(), 1, "{name}: {:?}", r.rounds);
        let kept = &r.out.stay_set.kept;
        assert!(kept.contains(&using) && kept.contains(shadows[0]), "{name}: {kept:?}");
        assert!(!kept.contains(&h), "{name}: `h`: {kept:?}");
    }
}

/// Review 220e N1 (class: E1 is unmet for a declaration kind). A `using enum` has no key
/// of its own (content-keyed), but each of its using-shadows (the enumerators it brings
/// into `legacy`) is a unit `slip units` lists, whose text is the `using enum`'s. When a
/// macro writes `struct K` and the `using enum` at one span (or a foreign declaration
/// holds both), `stay legacy::K` keeps the span, so the shadows' text stays, and
/// contract E1 (`spec/migrate.md` §5.2) puts their keys in `kept`. Today the planner
/// keeps `K` alone and verify finds the shadows `stale … left` (a right image rejected,
/// fail closed). Writing the shadows' rows (as for a using-declaration) is the fix, but
/// a block the fold refuses then pins each shadow as `stay legacy::<enumerator>`, which
/// the policy binder does not bind ("names no entity", `relocate_refusals` `open1`,
/// `open3`, `sf_d1`): blocked on the binder (ledger row 73, or a Kiln designator for a
/// using-shadow). The `using enum` itself would stay `stale` (`using_enum_unkept`).
/// Variants: a scoped and an unscoped enumeration, one in another namespace, a foreign
/// declaration. clang 19 compiles each pre and right post image.
#[test]
#[ignore = "blocked: a refused block's pin of a using-enum shadow names no entity \
            (policy binder, ledger row 73); review 220e N1"]
fn stay_set_holds_a_kept_using_enum_and_its_shadows() {
    kept_with_k(&[
        ("e220_using_enum_macro", "#define DECLS {k} using enum ::dep_ns::E;\nDECLS\n", 2, true),
        ("e220_ue_macro_unscoped", "#define DECLS {k} using enum ::dep_ns::F;\nDECLS\n", 2, true),
        ("e220_ue_macro_other_ns", "#define DECLS {k} using enum ::other::G;\nDECLS\n", 1, true),
        (
            "e220_ue_foreign",
            "#include \"begin.h\"\n{k}\nusing enum ::dep_ns::E;\n#include \"end.h\"\n",
            2,
            false,
        ),
    ]);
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
        assert_eq!(stays_either(r, "legacy::P"), pn == "stay_P", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::operator=="), pn == "stay_P", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    });
    let x = "namespace legacy {\nnamespace detail {\ntemplate <class E> int tag(E) { return 0; }\n}\n\
             using $(detail|~x.h:int tag(E):legacy::detail)::tag;\n\
             enum G { g1 = 1 };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint tag(unsigned) { return 1; }\n\
             int main() { return tag($(legacy::g1|~x.h:g1 =:legacy::g1)) + $(legacy::K){}.k; }\n";
    f1_case("function", x, m, &pols(&both("G")), |pn, r| {
        assert_eq!(stays_either(r, "legacy::G"), pn == "stay_G", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::tag"), pn == "stay_G", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    });
    let x = "namespace ext {\ntemplate <class T> int describe(const T &) { return 0; }\n}\n\
             namespace legacy {\nusing ::ext::describe;\nstruct S { int v; };\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint describe(...) { return 1; }\n\
             int main() { return describe($(legacy::S){}) + $(legacy::K){}.k; }\n";
    f1_case("outside", x, m, &pols(&both("S")), |pn, r| {
        assert_eq!(stays_either(r, "legacy::S"), pn == "stay_S", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::describe"), pn == "stay_S", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::K"), pn == "stay_K", "{pn}:\n{}", r.summary());
    });
    let x = "namespace ext {\ntemplate <class T> int describe(const T &) { return 0; }\n}\n\
             namespace legacy {\nusing ::ext::describe;\ninline namespace v1 { struct S { int v; }; }\nstruct K { int k; };\n}\n";
    let m = "#include \"x.h\"\nint describe(...) { return 1; }\n\
             int main() { return describe($(legacy::v1::S|legacy::S){}) + $(legacy::K){}.k; }\n";
    let v =
        [("none".to_owned(), String::new()), ("stay_S".to_owned(), "stay legacy::S\n".to_owned())];
    f1_case("inline", x, m, &pols(&v), |pn, r| {
        assert_eq!(stays_either(r, "legacy::S"), pn == "stay_S", "{pn}:\n{}", r.summary());
        assert_eq!(stays_either(r, "legacy::describe"), pn == "stay_S", "{pn}:\n{}", r.summary());
        assert!(!stays_either(r, "legacy::K"), "{pn}:\n{}", r.summary());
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
fn render_wp221_kiln_km1_extracts() {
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
    // Kiln WP-3874 (pin 7445c40de, ledger row 46): KM1 is fixed; every case now
    // extracts cleanly without tripping Pass 3b's `member_outside_its_declaration`
    // invariant (the check itself stays in `members.rs`).
    for (t, files) in &cases {
        let m = "#include \"x.h\"\nint main() { return 0; }\n";
        let mut fs: Vec<(&str, &str)> = files.iter().map(|(a, b)| (*a, b.as_str())).collect();
        fs.push(("m.cpp", m));
        Fixture::try_build(&format!("wp221_km1_{t}"), &fs, &one("m.cpp")).unwrap_or_else(
            |(_tree, _scratch, e)| panic!("{t}: extract failed after Kiln WP-3874: {e}"),
        );
    }
}

/// The outcome Kiln request KM1 is for (un-ignored in WP-233, fixed by Kiln
/// WP-3874, pin 7445c40de): with `C<char>` and `g` listed in the opening that
/// writes them, every policy renders, compiles, and verifies.
#[test]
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

/// PR #83 FR1 item 8: render + verify the libc++ KM1 shape (`__fwd/string.h` +
/// `__string/char_traits.h`: an explicit specialization `C<char>` with a member
/// function followed by a class template `base_` in the same opening), across
/// `none`, `stay legacy::C`, and `stay legacy::base_` (Kiln WP-3874, pin 7445c40de).
#[test]
fn render_wp221_kiln_km1_libcxx_renders() {
    let base = "template <class C_, class I_, I_ E_>\nstruct base_ {\n  using char_type = C_;\n  static I_ eof() { return E_; }\n};\n";
    let libcxx_def = format!(
        "#include \"fwd.h\"\nnamespace legacy {{\ntemplate <> struct C<char> {{ static int f() {{ return 1; }} }};\n{base}}}\n"
    );
    let m = "#include \"x.h\"\nint main() { return $(legacy::C)<char>::f() == 1 && $(legacy::base_)<char, int, -1>::eof() == -1 ? 0 : 1; }\n";
    for (pn, pol) in
        [("none", ""), ("stay_c", "stay legacy::C\n"), ("stay_base", "stay legacy::base_\n")]
    {
        let fs = [("fwd.h", KM1_FWD), ("x.h", libcxx_def.as_str()), ("m.cpp", m)];
        let _ = run(&format!("wp221_km1r_libcxx_{pn}"), &fs, &one("m.cpp"), pol);
    }
}

/// The closing commit's variants of shapes that write using-shadows, or none (review
/// 220e N1). In a foreign declaration (`extern "C++" {` and `}` written by headers)
/// every unit is recorded at the declaration's home span; before the closing commit that
/// path wrote no using-shadow rows, so `using ::dep_ns::g;` beside a kept `K` left its
/// key and its shadow out of `kept` (E1; verify: `stale … left legacy::g`). The block
/// spans inclusions, so the fold refuses it `IncludeSplit` and it stays whole (`h`
/// too). `plain` (a `using enum` with its own text, moving) and `in_class` (a class
/// member, no unit of its own) record nothing beside `K`.
#[test]
fn stay_set_shadow_variants() {
    kept_with_k(&[
        (
            "e220_ue_foreign_using_declaration",
            "#include \"begin.h\"\n{k}\nusing ::dep_ns::g;\n#include \"end.h\"\n",
            2,
            false,
        ),
        ("e220_ue_plain", "{k}\nusing enum ::dep_ns::E;\n", 0, true),
        (
            "e220_ue_in_class",
            "struct K { using enum ::dep_ns::E; int v = int(ea) - 1; };\n",
            0,
            true,
        ),
    ]);
}

/// Runs each `(tag, body, others, h_moves)` under `stay legacy::K`: `x.h` holds
/// `namespace legacy {` + `body` (`{k}` is `struct K { int v; };`) + `inline int h()`.
/// Every key recorded at a span holding `K`'s row is kept (contract E1); `others` is the
/// number of keys there besides `K`; `h_moves` whether `h` is not kept.
fn kept_with_k(cases: &[(&str, &str, usize, bool)]) {
    let dep = "#pragma once\nnamespace dep_ns { enum class E { ea = 1, eb = 2 }; \
               enum F { fa = 1, fb = 2 }; inline int g() { return 0; } }\n\
               namespace other { enum class G { g1 = 1 }; }\n";
    let main_cpp =
        "#include \"x.h\"\nint main() { return $(legacy::K){}.v + $(legacy::h)() - 1; }\n";
    for &(tag, body, others, h_moves) in cases {
        let body = body.replace("{k}", "struct K { int v; };");
        let header = format!(
            "#pragma once\n#include \"d.h\"\nnamespace legacy {{\n{body}\
             inline int h() {{ return 1; }}\n}}\n"
        );
        let files = [
            ("d.h", dep),
            ("begin.h", "extern \"C++\" {\n"),
            ("end.h", "}\n"),
            ("x.h", header.as_str()),
            ("m.cpp", main_cpp),
        ];
        let r = run(tag, &files, &one("m.cpp"), "stay legacy::K\n");
        let names = r.fx.names();
        let (key_k, key_h) = (r.fx.key("legacy::K"), r.fx.key("legacy::h()"));
        let at: BTreeSet<Digest> = spans_of(&r, "x.h")
            .into_values()
            .filter(|keys| keys.contains(&key_k))
            .flatten()
            .collect();
        assert!(at.contains(&key_k), "{tag}: no row of K: {names:?}");
        assert_eq!(at.len() - 1, others, "{tag}: the keys with K: {at:?} {names:?}");
        let kept = &r.out.stay_set.kept;
        for key in &at {
            assert!(
                kept.contains(key),
                "{tag}: {key:?} (with K) is not kept: {kept:?}\n{}",
                r.summary()
            );
        }
        assert_eq!(!kept.contains(&key_h), h_moves, "{tag}: `h` moves: {kept:?}");
    }
}

/// WP-232 FR1 (R2, blocked on **Kiln WP-3961(b)** — directive chains per written
/// reference): WP-228 N-3 shape where a macro-written using-directive (`M(A);`) names
/// `inner::deep`, found through an earlier non-macro `using namespace hub;`. Under
/// `none` and `stay_K` every image compiles and verifies cleanly. Under `stay_A` and
/// `stay_D`, U1 pairing is deleted (no heuristic guessing which directive a name was
/// found through), so before WP-252 `using namespace hub;` moved to `acme` and the
/// post-image was pinned rejected (`clang++-19`: `use of undeclared identifier 'inner'`;
/// `slip verify`: `not_parsed=1`). **WP-252 (rule H-F) fixes that image:** `A` stays in
/// the refused `macro_body` span with no run, so the root refuses `stay_not_honoured`,
/// pins every mover, and the cured image keeps `legacy` whole; it compiles and verifies.
/// The `stay_A`/`stay_D` rows record that (the shape returns to DU-1 under K6a).
#[test]
fn render_wp228_n3_directive_found_via_using_directive() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace hub { namespace inner::deep { struct D { int d; }; } \
             namespace al1 = inner::deep; struct H { int h; }; }\n\
             using namespace hub;\n\
             #define M(n) using namespace inner::deep; struct n { int v; }\n\
             M(A);\n\
             struct K { int k; };\n}\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::A){1}.v + $(legacy::hub::inner::deep::D){2}.d \
             + $(legacy::hub::H){3}.h + $(legacy::K){4}.k; }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    // (suffix, policy, A, D, K, H, kept whole by H-F)
    for (sfx, pol, a_stays, d_stays, k_stays, h_stays, whole) in [
        ("none", "", false, false, false, false, false),
        ("stay_A", "stay legacy::A\n", true, true, true, true, true),
        ("stay_D", "stay legacy::hub::inner::deep::D\n", true, true, true, true, true),
        ("stay_K", "stay legacy::K\n", false, false, true, false, false),
    ] {
        let tag = format!("wp228_n3_{sfx}");
        let r = run(&tag, &files, &one("m.cpp"), pol);
        assert_eq!(hf_kept_whole(&r, "x.h"), whole, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::A"), a_stays, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::hub::inner::deep::D"), d_stays, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::K"), k_stays, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::hub::H"), h_stays, "{tag}: {}", r.summary());
        // WP-245 (DU-1): `inner` in `M`'s body is found through `using namespace hub;`
        // (a one-link path), and every link ends on its side: kept.
        wp245_du1::assert_du(&r, "x.h", &[("<macro legacy::hub::inner>", "Keep")]);
    }
}

/// WP-232 direct P1 test: a staying macro-written using-directive and a staying
/// anonymous union both export their keyed unnamed units into `StaySetPart.kept` and
/// verify cleanly under `slip verify` while a sibling function moves to `acme`.
#[test]
fn render_wp232_staying_macro_udir_and_anon_union_verify() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace inner { struct I { int i; }; }\n\
             #define M(n) using namespace inner; struct n { int v; }\n\
             M(A);\n\
             static union { int au; float af; };\n\
             inline int moved_fn() { return 7; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::A){1}.v + $(legacy::inner::I){2}.i \
             + $(legacy::au) + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_direct_p1",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::A\nstay legacy::au\n",
    );
    assert!(r.stays("legacy::A"), "{}", r.summary());
    assert!(r.stays("legacy::inner::I"), "{}", r.summary());
    assert!(r.stays("legacy::au"), "{}", r.summary());
    // WP-252 H-F (`hf_kept_whole`, carried): `A` stays in the refused `macro_body` span,
    // so the root is kept whole and `moved_fn` stays with it (was: moved).
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::moved_fn()"), "{}", r.summary());
    // Both unnamed units are exported, each where its identity says (design 232r §3.1):
    // the macro-written using-directive (program-wide) to `StaySetPart.kept` by key, the
    // `static` anonymous union's object (TU-local) to `local_kept` as `(key, x.h)` and
    // not to `kept` (kills "TU-local unit exported by raw key", M6).
    let units = extracted_unnamed_units(&r.fx);
    assert_eq!(units.len(), 2, "expected 2 keyed unnamed units: {units:?}");
    let x_h = r.fx.tree.root().join("x.h").to_string_lossy().into_owned().into_bytes();
    for (key, flags) in &units {
        let (kept, local) = (
            r.out.stay_set.kept.contains(key),
            r.out.stay_set.local_kept.iter().any(|lr| lr.key == *key && lr.file == x_h),
        );
        if flags & UnnamedUnit::TU_LOCAL != 0 {
            assert!(local && !kept, "TU-local unit {key:?}: kept {kept}, local {local}");
        } else {
            assert!(kept && !local, "unit {key:?}: kept {kept}, local {local}");
        }
    }
    let flags: BTreeSet<u8> = units.iter().map(|unit| unit.1).collect();
    assert_eq!(flags, BTreeSet::from([UnnamedUnit::USING_DIRECTIVE, UnnamedUnit::TU_LOCAL]));
}

/// WP-232 fix round 2 (design 232r §2.2, the interim fail-closed rule): a friend
/// declarator that names an earlier-declared entity under the rule root is requalified
/// from the root by its referent, whether class and entity end on one side or not:
/// nothing is kept (the friend keep of fix round 1 decided lookup from how Kiln stores
/// the `FriendForm` row, review 232b WA-A). Both images compile; verify's verdict is the
/// pin file's (`requalified_dependent_friend`, FD-1). Also confirms Kiln records
/// `FriendForm.{entity, found}` on the class template pattern's dependent friend
/// specialization (what FD-1 writes by referent).
#[test]
fn render_wp232_friend_requalified_not_kept() {
    // 1. Both move (`none`): the dependent friend function template specialization is
    //    requalified to `::acme::fsp<>`.
    let h = "namespace legacy {\n\
             template <class U> constexpr int fsp(U u) { return u.p; }\n\
             template <class T> struct FS { friend constexpr int $(fsp|legacy::fsp)<>(FS); private: int p = 10; };\n\
             struct Other {};\n\
             }\n";
    let c = "#include \"h.h\"\n\
             static_assert($(legacy::fsp)($(legacy::FS)<int>{}) == 10);\n\
             $(legacy::Other) go;\n";
    let r = run("wp232_friend_both_move", &[("h.h", h), ("c.cpp", c)], &one("c.cpp"), "");
    assert!(!r.stays("legacy::FS") && !r.stays("legacy::Other"), "{}", r.summary());
    let post_h = std::fs::read_to_string(r.fx.tree.root().join("zz_post/h.h")).unwrap();
    assert!(
        post_h.contains("friend constexpr int ::acme::fsp<>(FS);"),
        "both_move: a marked friend must be requalified:\n{post_h}"
    );

    // 2. Both stay (`stay legacy::S` + `stay legacy::f(legacy::S)`): the non-template
    //    `constexpr` friend (a `FriendForm` row with no qualifier) is requalified to
    //    `::legacy::f`.
    let hs = "namespace legacy {\n\
              struct S;\n\
              constexpr int f(S u);\n\
              struct S { friend constexpr int $(f|legacy::f(legacy::S))(S); private: int p = 10; };\n\
              constexpr int f(S u) { return u.p; }\n\
              struct Other {};\n\
              }\n";
    let cs = "#include \"h.h\"\n\
              static_assert($(legacy::f|legacy::f(legacy::S))($(legacy::S){}) == 10);\n\
              $(legacy::Other) go;\n";
    let r = run(
        "wp232_friend_both_stay",
        &[("h.h", hs), ("c.cpp", cs)],
        &one("c.cpp"),
        "stay legacy::S\nstay legacy::f(legacy::S)\n",
    );
    assert!(
        r.stays("legacy::S") && r.stays("legacy::f(legacy::S)") && !r.stays("legacy::Other"),
        "{}",
        r.summary()
    );
    let post_hs = std::fs::read_to_string(r.fx.tree.root().join("zz_post/h.h")).unwrap();
    assert!(
        post_hs.contains("friend constexpr int ::legacy::f(S);"),
        "both_stay: a marked friend must be requalified:\n{post_hs}"
    );
    // Confirm on a live Kiln parse that `FriendForm` in `legacy::FS`'s pattern already
    // records `entity = Some(first(fsp))` and `found = [first(fsp)]`.
    let tree_parent = case_scratch::Scratch::from_root(common::work_root, "fixture-tree").unwrap();
    let tree = Tree::new(
        &tree_parent,
        "wp232_kiln_friend_form",
        &[
            (
                "h.h",
                b"namespace legacy {\n\
                  template <class U> constexpr int fsp(U u) { return u.p; }\n\
                  template <class T> struct FS { friend constexpr int fsp<>(FS); private: int p = 10; };\n\
                  }\n",
            ),
            ("c.cpp", b"#include \"h.h\"\nstatic_assert(legacy::fsp(legacy::FS<int>{}) == 10);\n"),
        ],
    )
    .expect("create tree");
    let obs = tree.observer("c.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.written = true;
    let (_, found_form) = std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let ast = unit.ast();
                let mut fsp_first = None;
                let mut spec_rows = Vec::new();
                for d in ast.decls.ids() {
                    if ast.decls.get(d).kind() == DeclKind::FunctionTemplate
                        && slip_digest::display_name(ast, d).contains("legacy::fsp")
                    {
                        fsp_first = Some(ast.first(d));
                    }
                    if ast.decls.get(d).kind() == DeclKind::Friend
                        && let Some(row) = ast.decls.friend_form_row(d)
                    {
                        let found: Vec<_> = ast
                            .lists
                            .iter::<slip_kiln::kiln::ast::ids::DeclId>(row.found)
                            .map(|x| ast.first(x))
                            .collect();
                        spec_rows.push((row.kind, row.flags, row.entity, found));
                    }
                }
                (fsp_first, spec_rows)
            })
        })
        .expect("spawn")
        .join()
        .expect("join")
        .expect("parse");
    let (fsp_first, spec_rows) = found_form.expect("unit");
    let fsp_first = fsp_first.expect("legacy::fsp FunctionTemplate");
    assert!(
        spec_rows.iter().any(|(k, fl, ent, found)| {
            *k == slip_kiln::kiln::ast::friend_form::FriendFormKind::Specialization
                && fl.contains(slip_kiln::kiln::ast::friend_form::FriendFormFlags::DEPENDENT)
                && *ent == Some(fsp_first)
                && found == &[fsp_first]
        }),
        "expected Kiln FriendForm::Specialization to record entity & found = {fsp_first:?}, got {spec_rows:?}"
    );
}

/// WP-232 variant 1: using-directive at global scope vs inside `namespace legacy` (both
/// `AllStayers` whole block and `Mixed` stayer run). All compile with clang-19 and verify.
#[test]
fn render_wp232_variant_udir_global_vs_namespace() {
    // 1a. Global-scope `using namespace ext;` outside `namespace legacy`.
    let x_global = "#pragma once\n\
                    namespace ext { struct E { int e; }; }\n\
                    using namespace ext;\n\
                    namespace legacy {\n\
                    struct S { E x; };\n\
                    inline int moved_fn() { return 1; }\n\
                    }\n";
    let m_global =
        "#include \"x.h\"\nint use() { return $(legacy::S){{1}}.x.e + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v1_global_udir",
        &[("x.h", x_global), ("m.cpp", m_global)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::moved_fn()"), "{}", r.summary());

    // 1b. Inside `namespace legacy`, whole block stays (`AllStayers`) via policy.
    let x_ns_all = "#pragma once\n\
                    namespace ext { struct E { int e; }; }\n\
                    namespace legacy {\n\
                    using namespace ext;\n\
                    struct S { E x; };\n\
                    }\n\
                    namespace legacy {\n\
                    inline int moved_fn() { return 2; }\n\
                    }\n";
    let m_ns_all =
        "#include \"x.h\"\nint use() { return $(legacy::S){{2}}.x.e + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v1_ns_all_stayers_udir",
        &[("x.h", x_ns_all), ("m.cpp", m_ns_all)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::moved_fn()"), "{}", r.summary());

    // 1c. Inside `namespace legacy`, `Mixed` block with macro-written `using namespace ::ext;`
    //     in a stayer run beside a moving function.
    let x_ns_mixed = "#pragma once\n\
                      namespace ext { struct E { int e; }; }\n\
                      namespace legacy {\n\
                      #define M(n) using namespace ::ext; struct n { E x; }\n\
                      M(S);\n\
                      inline int moved_fn() { return 3; }\n\
                      }\n";
    let m_ns_mixed =
        "#include \"x.h\"\nint use() { return $(legacy::S){{3}}.x.e + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v1_ns_mixed_udir",
        &[("x.h", x_ns_mixed), ("m.cpp", m_ns_mixed)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    // WP-300 (194r §2.3): the staying `M(S);` is macro-written, in no run: the root
    // refuses and `moved_fn` is pinned (it moved before W1).
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::S") && r.stays("legacy::moved_fn()"), "{}", r.summary());
}

/// WP-232 variant 2: nested blocks holding unnamed units (`using namespace`, anonymous
/// union) under `AllStayers` outer (including an inner block with 0 named stayers!),
/// `Mixed` outer with `AllStayers` inner, and `Mixed` outer with `Mixed` inner.
#[test]
fn render_wp232_variant_nested_blocks() {
    // 2a. Staying outer `AllStayers` block containing a nested `namespace sub` that holds
    //     ONLY an unnamed `using namespace ext;` (0 named units inside `sub`!), plus a
    //     nested `namespace sub2` holding a staying `static union`.
    let x_a = "#pragma once\n\
               namespace ext { struct E { int e; }; }\n\
               namespace legacy {\n\
               struct S { int s; };\n\
               namespace sub {\n\
               using namespace ext;\n\
               }\n\
               namespace sub2 {\n\
               static union { int nu; float nf; };\n\
               }\n\
               }\n\
               namespace legacy { inline int moved_fn() { return 4; } }\n";
    let m_a = "#include \"x.h\"\n\
               int use() { return $(legacy::S){1}.s + $(legacy::sub2::nu) + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v2_nested_all_stayers",
        &[("x.h", x_a), ("m.cpp", m_a)],
        &one("m.cpp"),
        "stay legacy::S\nstay legacy::sub2::nu\n",
    );
    assert!(r.stays("legacy::S") && r.stays("legacy::sub2::nu") && !r.stays("legacy::moved_fn()"));

    // 2b. `Mixed` outer block with a nested `namespace sub` holding a staying anonymous
    //     union (`stay legacy::sub::su`) beside moving `moved_fn` in outer `legacy`.
    let x_b = "#pragma once\n\
               namespace legacy {\n\
               namespace sub {\n\
               static union { int su; float sf; };\n\
               }\n\
               inline int moved_fn() { return 5; }\n\
               }\n";
    let m_b =
        "#include \"x.h\"\nint use() { return $(legacy::sub::su) + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v2_mixed_outer_stay_inner_union",
        &[("x.h", x_b), ("m.cpp", m_b)],
        &one("m.cpp"),
        "stay legacy::sub::su\n",
    );
    assert!(r.stays("legacy::sub::su") && !r.stays("legacy::moved_fn()"), "{}", r.summary());

    // 2c. `Mixed` outer with `Mixed` nested `namespace sub`: staying macro-written
    //     `using namespace ::ext;` + `struct S` in a stayer run beside moving `struct M`
    //     and moving plain `using namespace ::ext2;`.
    let x_c = "#pragma once\n\
               namespace ext { struct E { int e; }; }\n\
               namespace ext2 { struct E2 { int e2; }; }\n\
               namespace legacy {\n\
               namespace sub {\n\
               #define MS(n) using namespace ::ext; struct n { E x; }\n\
               MS(S);\n\
               using namespace ::ext2;\n\
               struct M { E2 y; };\n\
               }\n\
               inline int moved_fn() { return 6; }\n\
               }\n";
    let m_c = "#include \"x.h\"\n\
               int use() { return $(legacy::sub::S){{1}}.x.e + $(legacy::sub::M){{2}}.y.e2 \
               + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v2_mixed_outer_mixed_inner",
        &[("x.h", x_c), ("m.cpp", m_c)],
        &one("m.cpp"),
        "stay legacy::sub::S\n",
    );
    // WP-300 (194r §2.3): the staying `MS(S);` is macro-written, in no run: the root
    // refuses and `M` and `moved_fn` are pinned (they moved before W1).
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert!(
        r.stays("legacy::sub::S") && r.stays("legacy::sub::M") && r.stays("legacy::moved_fn()"),
        "{}",
        r.summary()
    );
}

/// WP-232 variant 3: anonymous union with members of class type (constructors & fields),
/// both `static union { S s = S(3); int k; };` (user-defined constructor with member
/// initializer in a `Mixed` block) and an unnamed-namespace `union { T s2 = T{}; int k2; };`
/// (class with default member initializers & method in a staying `AllStayers` block).
#[test]
fn render_wp232_variant_anon_union_class_members() {
    // 3a. `Mixed` block: `static union { S s = S(3); int k; };` stays while `moved_fn` moves.
    let x_a = "#pragma once\n\
               namespace legacy {\n\
               struct S { int x; constexpr S(int v) : x(v) {} };\n\
               static union { S s = S(3); int k; };\n\
               inline int moved_fn() { return 9; }\n\
               }\n";
    let m_a = "#include \"x.h\"\n\
               int use() { return $(legacy::s).x + $(legacy::k) + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v3_anon_union_class_ctor",
        &[("x.h", x_a), ("m.cpp", m_a)],
        &one("m.cpp"),
        "stay legacy::S\nstay legacy::s\n",
    );
    assert!(
        r.stays("legacy::S") && r.stays("legacy::s") && !r.stays("legacy::moved_fn()"),
        "{}",
        r.summary()
    );

    // 3b. `AllStayers` block (via `IncludeSplit` with `stay legacy::T`) holding an
    //     unnamed-namespace `union { T s2 = T{}; int k2; };` whose member `T` has default
    //     member initializers & methods, beside a separate moving `namespace legacy` block.
    let begin_h = "extern \"C++\" {\n";
    let end_h = "}\n";
    let x_b = "#pragma once\n\
               namespace legacy {\n\
               #include \"begin.h\"\n\
               struct T { int a = 4; int b = 5; constexpr int sum() const { return a + b; } };\n\
               namespace {\n\
               union { T s2 = T{}; int k2; };\n\
               }\n\
               #include \"end.h\"\n\
               }\n\
               namespace legacy {\n\
               inline int moved_fn() { return 10; }\n\
               }\n";
    let m_b = "#include \"x.h\"\n\
               int use() { return legacy::s2.sum() + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_v3_anon_union_unnamed_ns_class",
        &[("begin.h", begin_h), ("end.h", end_h), ("x.h", x_b), ("m.cpp", m_b)],
        &one("m.cpp"),
        "stay legacy::T\n",
    );
    assert!(r.stays("legacy::T") && !r.stays("legacy::moved_fn()"), "{}", r.summary());
}

/// WP-232 variant 4 (also kills mutant (b)): a staying block mixing a keyless
/// `UnkeyedUnit` (lambda in requires-clause) with a keyed unnamed `using namespace ext;`
/// and a named stayer `K`. The kept export MUST include `K` and the keyed using-directive
/// while leaving the keyless unit OUT (never matching names or synthesising keys).
#[test]
fn render_wp232_variant_keyless_excluded_from_kept() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             using namespace ext;\n\
             template <class T> requires ([] { return true; }()) int rf(T v) { return v; }\n\
             struct K { E x; };\n\
             }\n\
             namespace legacy {\n\
             inline int moved_fn() { return 11; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::K){{1}}.x.e + legacy::rf(2) + $(legacy::moved_fn)(); }\n";
    let r = converge(
        "wp232_v4_keyless_excluded",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::K\n",
    );
    // Verify clang-19 compiles pre and post cleanly.
    let root = r.fx.tree.root();
    let (pre_dir, post_dir) = (root.join("zz_pre"), root.join("zz_post"));
    for (rel, pre, marks) in &r.fx.sources {
        let post = render(&r, rel, pre, marks);
        for (d, text) in [(&pre_dir, pre.as_str()), (&post_dir, post.as_str())] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
    }
    let cc = oracle::oracle();
    let (ok, diag) = clang(cc, &pre_dir, "m.cpp", &[]);
    assert!(ok, "pre compile failed:\n{diag}");
    let (ok, diag) = clang(cc, &post_dir, "m.cpp", &[]);
    assert!(ok, "post compile failed:\n{diag}");
    // Extract recorded 1 unkeyed (`rf`), 1 keyed unnamed (`using namespace ext;`), and `K`.
    let mut unkeyed_names = Vec::new();
    let mut unnamed_keys = BTreeSet::new();
    for obs in &r.fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                for op in MembersFact::from_bytes(pl).unwrap().openings {
                    for u in op.unkeyed {
                        unkeyed_names.push(u.name);
                    }
                    for u in op.unnamed {
                        unnamed_keys.insert(u.key);
                    }
                }
            }
        }
    }
    assert!(
        unkeyed_names.iter().any(|n| n.contains("rf")),
        "expected keyless `rf` in MembersFact.unkeyed, got {unkeyed_names:?}"
    );
    assert_eq!(unnamed_keys.len(), 1, "expected 1 keyed unnamed directive: {unnamed_keys:?}");
    let key_k = r.fx.key("legacy::K");
    let expected_kept: BTreeSet<Digest> =
        std::iter::once(key_k).chain(unnamed_keys.iter().copied()).collect();
    let actual_kept: BTreeSet<Digest> = r
        .out
        .stay_set
        .kept
        .iter()
        .copied()
        .chain(r.out.stay_set.local_kept.iter().map(|l| l.key))
        .collect();
    assert_eq!(
        actual_kept, expected_kept,
        "kept export must contain exactly K and the keyed using-directive (no keyless unit)"
    );
}

/// WP-232 FR1 (R1 — Bug class 1: Slip approximating lookup instead of reading Kiln's
/// record). Port of review probe `zz232_r2b_keep_captured_by_destination`.
/// A dependency declares `acme::sub::f(double) -> 2`, while `legacy::f(int) -> 1`.
/// Unqualified `f(1)` inside `legacy::sub::g()` is NOT a `FriendForm`, so it MUST NOT
/// be kept unqualified (which would be captured by `acme::sub::f(double)` and fail the
/// `static_assert` post-move). Respelled to `::acme::f(1)`, `clang++-19` passes the
/// `static_assert` and `slip verify` verifies cleanly. Kills the "broad R2(b) keep
/// reinstated" mutant.
#[test]
fn render_wp232_r1_unqual_not_kept_captured_by_destination() {
    let dep = "#pragma once\n\
               namespace acme { namespace sub { constexpr int f(double) { return 2; } } }\n";
    let x = "#pragma once\n\
             #include \"dep/acme.h\"\n\
             namespace legacy {\n\
             constexpr int f(int) { return 1; }\n\
             namespace sub { constexpr int g() { return $(f|legacy::f)(1); } }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::sub::g)() == 1);\n\
             int use() { return $(legacy::sub::g)(); }\n";
    let r = run(
        "wp232_r1_capture",
        &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "",
    );
    let post = std::fs::read_to_string(r.fx.tree.root().join("zz_post/x.h")).unwrap();
    assert!(
        post.contains("::acme::f(1)"),
        "non-friend unqualified call must be respelled to avoid capture by acme::sub::f:\n{post}"
    );
}

/// WP-232 FR1 (R1 variants, ports of `zz232_r2b_keep_inline_and_hiding` and
/// `zz232_r2b_adl_only`): non-friend unqualified marks across inline namespaces,
/// hiding declarations, and ADL-only calls are respelled (only U4 `FriendForm`
/// redeclarations are kept), compiling cleanly with `clang++-19` and verifying cleanly.
#[test]
fn render_wp232_r1_unqual_inline_hiding_and_adl() {
    // 1. Inline namespace and hiding declaration with `static_assert` checks.
    let x1 = "#pragma once\n\
              namespace legacy {\n\
              constexpr int f(int) { return 1; }\n\
              inline namespace v1 { constexpr int h(int) { return 3; } \
              constexpr int k() { return $(f|legacy::f)(1); } }\n\
              namespace sub { constexpr int f(double) { return 2; } \
              constexpr int g() { return $(f|legacy::sub::f)(1); } }\n\
              struct Mv { int m; };\n\
              }\n";
    let m1 = "#include \"x.h\"\n\
              static_assert($(legacy::sub::g)() == 2 && $(legacy::k)() == 1);\n\
              int use() { return $(legacy::sub::g)() + $(legacy::k)() + $(legacy::Mv){1}.m; }\n";
    let r1 = run(
        "wp232_r1_inline_hiding",
        &[("x.h", x1), ("m.cpp", m1)],
        &one("m.cpp"),
        "stay legacy::f\nstay legacy::sub::f\nstay legacy::sub::g\nstay legacy::v1::k\n",
    );
    let post1 = std::fs::read_to_string(r1.fx.tree.root().join("zz_post/x.h")).unwrap();
    assert!(post1.contains("::legacy::f(1)") && post1.contains("::legacy::sub::f(1)"), "{post1}");

    // 2. ADL-only call where callee & arg type stay while caller moves.
    let x2 = "#pragma once\n\
              namespace legacy {\n\
              namespace d { struct T {}; constexpr int h(T) { return 1; } }\n\
              namespace sub { constexpr int g() { return $(h|legacy::d::h)($(d::T|legacy::d::T){}); } }\n\
              }\n";
    let m2 = "#include \"x.h\"\n\
              static_assert($(legacy::sub::g)() == 1);\n\
              int use() { return $(legacy::sub::g)(); }\n";
    let r2 = run(
        "wp232_r1_adl_only",
        &[("x.h", x2), ("m.cpp", m2)],
        &one("m.cpp"),
        "stay legacy::d::h\nstay legacy::d::T\n",
    );
    let post2 = std::fs::read_to_string(r2.fx.tree.root().join("zz_post/x.h")).unwrap();
    assert!(post2.contains("::legacy::d::h(::legacy::d::T{})"), "{post2}");
}

/// WP-232 FR1 (R2 — Bug class 1; blocked on **Kiln WP-3961(b)** — directive chains per
/// written reference). Port of review probe `zz232_u1_enclosing_block`: the using-directive
/// `using namespace hub;` lies in an enclosing block outside `namespace sub`. Pinned
/// rejected until WP-252, whose rule H-F keeps the root whole (the image compiles).
#[test]
fn render_wp232_u1_enclosing_block() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace hub { namespace inner { struct D { int d; }; } }\n\
             using namespace hub;\n\
             namespace sub {\n\
             #define M(n) using namespace inner; struct n { int v; }\n\
             M(A);\n\
             struct K { int k; };\n}\n}\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::sub::A){1}.v + $(legacy::hub::inner::D){2}.d \
             + $(legacy::sub::K){4}.k; }\n";
    // WP-252 H-F (`hf_kept_whole`): the root is kept whole and the image compiles (was:
    // pinned rejected, `expected namespace name`).
    let r = run(
        "wp232_u1_enclosing_block",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::sub::A\n",
    );
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::sub::A") && r.stays("legacy::hub::inner::D"), "{}", r.summary());
    assert!(r.stays("legacy::sub::K"), "{}", r.summary());
    // WP-245 (DU-1): `inner` is found through the enclosing `using namespace hub;`; the
    // root kept whole, the link is on its side: kept.
    wp245_du1::assert_du(&r, "x.h", &[("<macro legacy::hub::inner>", "Keep")]);
}

/// WP-232 FR1 (R2 — Bug class 1; blocked on **Kiln WP-3961(b)** — directive chains per
/// written reference). Port of review probe `zz232_u1_transitive`: `inner` is found
/// transitively through `using namespace hub2;` whose namespace nominates `hub`. Pinned
/// rejected until WP-252, whose rule H-F keeps the root whole (the image compiles).
#[test]
fn render_wp232_u1_transitive() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace hub { namespace inner { struct D { int d; }; } }\n\
             namespace hub2 { using namespace hub; }\n\
             using namespace hub2;\n\
             #define M(n) using namespace inner; struct n { int v; }\n\
             M(A);\n\
             struct K { int k; };\n}\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::A){1}.v + $(legacy::hub::inner::D){2}.d \
             + $(legacy::K){4}.k; }\n";
    // WP-252 H-F (`hf_kept_whole`): the root is kept whole and the image compiles (was:
    // pinned rejected, `expected namespace name`).
    let r =
        run("wp232_u1_transitive", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::A\n");
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::A") && r.stays("legacy::hub::inner::D"), "{}", r.summary());
    assert!(r.stays("legacy::K"), "{}", r.summary());
    // WP-245 (DU-1): `inner`'s path is `hub2`'s then `hub`'s directive (U1 reach credits
    // both); both on its side: kept.
    wp245_du1::assert_du(&r, "x.h", &[("<macro legacy::hub::inner>", "Keep")]);
}

/// WP-232 FR1 (R2 — Bug class 1; blocked on **Kiln WP-3961(b)** — directive chains per
/// written reference). Port of review probe `zz232_u1_two_directives`: two preceding
/// directives (`hub1` and `hub2`) before `M(A)`. Pinned rejected until WP-252, whose rule
/// H-F keeps the root whole (the image compiles).
#[test]
fn render_wp232_u1_two_directives() {
    let x = "#pragma once\nnamespace legacy {\n\
             namespace hub1 { namespace inner1 { struct D1 { int d; }; } }\n\
             namespace hub2 { namespace inner2 { struct D2 { int d; }; } }\n\
             using namespace hub1;\n\
             using namespace hub2;\n\
             #define M(n) using namespace inner2; struct n { int v; }\n\
             M(A);\n\
             struct K { int k; };\n}\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::A){1}.v + $(legacy::hub2::inner2::D2){2}.d \
             + $(legacy::hub1::inner1::D1){3}.d + $(legacy::K){4}.k; }\n";
    // WP-252 H-F (`hf_kept_whole`): the root is kept whole and the image compiles (was:
    // pinned rejected, `expected namespace name`).
    let r = run(
        "wp232_u1_two_directives",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::A\n",
    );
    assert!(hf_kept_whole(&r, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::A") && r.stays("legacy::hub2::inner2::D2"), "{}", r.summary());
    assert!(r.stays("legacy::K"), "{}", r.summary());
    // WP-245 (DU-1): `inner2` is found through `using namespace hub2;` alone: kept.
    wp245_du1::assert_du(&r, "x.h", &[("<macro legacy::hub2::inner2>", "Keep")]);
}

/// Helper: collect every `unnamed` key recorded in `MembersFact` across all extracted blobs.
fn extracted_unnamed_keys(fx: &Fixture) -> BTreeSet<Digest> {
    let mut keys = BTreeSet::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                for op in MembersFact::from_bytes(pl).unwrap().openings {
                    for u in op.unnamed {
                        keys.insert(u.key);
                    }
                }
            }
        }
    }
    keys
}

/// Design 232r §5.5: extracts and folds `files` as [`converge`] does (each round's
/// refusal pins added to the next) until the fold fails, and returns its
/// `FoldError::ContentKeySplit` as `(staying (file, offset), moving (file, offset))`, the
/// files relative to the case's tree. Panics on any other outcome (a fold that converges,
/// or another error).
fn content_key_split_error(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
) -> ((String, u64), (String, u64)) {
    content_key_split_error_std(tag, files, obs, policy, "c++20")
}

/// [`content_key_split_error`] with an explicit `-std=` flag.
fn content_key_split_error_std(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
    std: &str,
) -> ((String, u64), (String, u64)) {
    match fold_rounds_std(tag, files, obs, policy, std).pop() {
        Some(Round::Split(staying, moving)) => (staying, moving),
        other => panic!("{tag}: expected FoldError::ContentKeySplit; the fold ended {other:?}"),
    }
}

/// One fold round of [`fold_rounds`].
#[derive(Debug, PartialEq, Eq)]
enum Round {
    /// The round returned, with its refusal kinds in file and block order; a round
    /// with none converged (and ends the run).
    Refused(Vec<BlockRefusalKind>),
    /// The round failed `FoldError::ContentKeySplit`: (staying (file, offset), moving
    /// (file, offset)), the files relative to the case's tree.
    Split((String, u64), (String, u64)),
}

/// Extracts and folds `files` as [`converge`] does (each round's refusal pins added to
/// the next), and returns every round until one converges or fails
/// `FoldError::ContentKeySplit` (WP-243: which round reads a collision). Panics on any
/// other error, on refusals that pin nothing new, and after 4 rounds.
fn fold_rounds(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
) -> Vec<Round> {
    fold_rounds_std(tag, files, obs, policy, "c++20")
}

/// [`fold_rounds`] with an explicit `-std=` flag.
fn fold_rounds_std(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
    std: &str,
) -> Vec<Round> {
    let fx = Fixture::build_std(tag, files, obs, std);
    let rel = |p: &[u8]| {
        String::from_utf8_lossy(p)
            .strip_prefix(&format!("{}/", fx.tree.root().to_string_lossy()))
            .unwrap_or_default()
            .to_owned()
    };
    let mut pins: Vec<Digest> = Vec::new();
    let mut rounds = Vec::new();
    for _ in 0..4 {
        let mut opts =
            FoldOptions::new(fx.rule.clone(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(policy).unwrap();
        opts.pins.clone_from(&pins);
        match fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts) {
            Err(FoldError::ContentKeySplit { id, staying, moving }) => {
                let e = FoldError::ContentKeySplit {
                    id,
                    staying: staying.clone(),
                    moving: moving.clone(),
                };
                let text = e.to_string();
                assert!(text.starts_with("fold: content_key_split: "), "{tag}: {text}");
                assert!(text.contains("remove one copy by hand"), "{tag}: the repair: {text}");
                rounds.push(Round::Split((rel(&staying.0), staying.1), (rel(&moving.0), moving.1)));
                eprintln!("fold_rounds {tag}: {rounds:?}");
                return rounds;
            }
            Err(e) => panic!("{tag}: fold: {e} (after {rounds:?})"),
            Ok(out) => {
                let refusals: Vec<_> = out
                    .file_parts
                    .values()
                    .flat_map(|p| &p.blocks)
                    .flat_map(|b| &b.refusals)
                    .collect();
                rounds.push(Round::Refused(refusals.iter().map(|r| r.kind).collect()));
                if refusals.is_empty() {
                    eprintln!("fold_rounds {tag}: {rounds:?}");
                    return rounds;
                }
                let fresh: BTreeSet<Digest> = refusals
                    .iter()
                    .flat_map(|r| r.pins.iter().copied())
                    .filter(|k| !pins.contains(k))
                    .collect();
                assert!(!fresh.is_empty(), "{tag}: refusals that pin nothing new: {rounds:?}");
                pins.extend(fresh);
            }
        }
    }
    panic!("{tag}: no outcome in 4 rounds: {rounds:?}")
}

/// Byte offset of the `n`th (0-based) occurrence of `needle` in `src`.
fn nth_offset(src: &str, needle: &str, n: usize) -> u64 {
    src.match_indices(needle).nth(n).unwrap_or_else(|| panic!("no #{n} `{needle}`")).0 as u64
}

/// WP-232 (port of review probe `zz232_collision_udir_split_blocks`; design 232r Rule C,
/// class DU): two textually identical `using namespace ::ext;` in two `namespace legacy`
/// blocks split across stay/move. A collision path may not change a directive's side
/// (fix round 1 pinned `M`, which keeps the moving copy in `legacy`): the fold fails
/// `content_key_split`, naming the staying and the moving copy.
#[test]
fn render_wp232_collision_udir_split_blocks() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let (staying, moving) =
        content_key_split_error("wp232_coll_udir", &files, &one("m.cpp"), "stay legacy::S\n");
    let at = |n| nth_offset(x, "using namespace ::ext;", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// WP-232 FR1 (R3 — Bug class 2). Port of review probe
/// `zz232_collision_static_assert_split_blocks`: identical `static_assert`s split across
/// staying/moving blocks. Fix rounds 1 and 2 pinned `M`; design 232r §5.5 (the
/// fallback): every collision fails the fold, naming both copies.
#[test]
fn render_wp232_collision_static_assert_split_blocks() {
    let x = "#pragma once\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct S { int x; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M { int y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::M){2}.y; }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let (staying, moving) =
        content_key_split_error("wp232_coll_sa", &files, &one("m.cpp"), "stay legacy::S\n");
    let at = |n| ("x.h".to_owned(), nth_offset(x, "static_assert(", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// WP-232 (port of review probe `zz232_collision_macro_udir_mixed`; design 232r Rule C,
/// the span-mover variant of `b2`): a macro writes the same `using namespace ::ext;`
/// twice inside one `Mixed` block, once in a stayer run (`MM(S)`) and once with a mover
/// (`MM(T)`), beside an unrelated mover. Pinning `T` at its span (fix round 1) would keep
/// the moving copy of a directive: the fold failed `content_key_split` instead. From
/// WP-300 (194r §2.3) the staying `MM(S)` is macro-written, in no run: rule H-F refuses
/// the root in round 1, pinning `T` and `moved_fn` with it, and nothing collides
/// (`render_wp232_collision_static_assert_split_blocks` keeps the split covered).
#[test]
fn render_wp232_collision_macro_udir_mixed() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             #define MM(n) using namespace ::ext; struct n { E x; }\n\
             MM(S);\n\
             MM(T);\n\
             inline int moved_fn() { return 5; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::T){{2}}.x.e \
             + $(legacy::moved_fn)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    assert_eq!(
        fold_rounds("wp232_coll_macro", &files, &one("m.cpp"), "stay legacy::S\n"),
        vec![Round::Refused(vec![BlockRefusalKind::StayNotHonoured]), Round::Refused(vec![])]
    );
}

/// WP-232 FR1 (port of review probe `zz232_two_anon_unions_split`): two anonymous unions
/// in one namespace split across stay/move have distinct unnamed-object keys (no
/// collision) and verify cleanly.
#[test]
fn render_wp232_two_anon_unions_split() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             static union { int ua; float fa; };\n\
             struct Gap { int g; };\n\
             static union { int ub; float fb; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::ua) + $(legacy::ub) + $(legacy::Gap){3}.g; }\n";
    let r = run("wp232_two_au", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::ua\n");
    assert!(r.stays("legacy::ua") && !r.stays("legacy::ub"), "{}", r.summary());
}

/// WP-232 FR1 (port of review probe `zz232_nested_mixed_only_unnamed`): a `Mixed` root
/// holding a nested opening whose only content is a `using namespace ::ext;` (0 named
/// stayers) moves the nested opening to `acme::sub` and verifies cleanly.
#[test]
fn render_wp232_nested_mixed_only_unnamed() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             struct S { int s; };\n\
             namespace sub { using namespace ::ext; }\n\
             inline int mv() { return 1; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::mv)(); }\n";
    let r = run(
        "wp232_nested_only_udir",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::mv()"), "{}", r.summary());
}

/// WP-232 FR1 (R3 variant 1 — Bug class 2): the same file-scope `asm("")` twice, split
/// across staying (`S`) and moving (`M`) blocks beside an unrelated moving block
/// (`moved_fn`). Wrapped in `extern "C++" { ... }` because Kiln's `parse_file_scope_asm`
/// currently records no `decl_extents` on direct-member `FileScopeAsm` (Kiln request KM2,
/// `docs/requests/KM2-file-scope-asm-extent.md`), whereas `collect_subtree_units` walks
/// `FileScopeAsm` inside `extern "C++"`. Design 232r §5.5: the collision fails the
/// fold, naming both copies (fix rounds 1 and 2 pinned `M`).
#[test]
fn render_wp232_collision_asm_split_blocks() {
    let x = "#pragma once\n\
             namespace legacy { extern \"C++\" { asm(\"\"); struct S { int x; }; } }\n\
             namespace legacy { extern \"C++\" { asm(\"\"); struct M { int y; }; } }\n\
             namespace legacy { inline int moved_fn() { return 3; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::M){2}.y + $(legacy::moved_fn)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let (staying, moving) =
        content_key_split_error("wp232_coll_asm", &files, &one("m.cpp"), "stay legacy::S\n");
    // Each copy's unit is its linkage block's span (the extract's `collect_subtree_units`).
    let at = |n| ("x.h".to_owned(), nth_offset(x, "extern", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// Direct-member sibling of `render_wp232_collision_asm_split_blocks` (Kiln request
/// KM2, `docs/requests/KM2-file-scope-asm-extent.md`). Since Kiln WP-4000 (#1075,
/// `9ba2e8364`) a direct `asm` has its declaration extent, so the extract records its
/// unit and the collision fails the fold (design 232r §5.5), naming both copies at the
/// `asm` itself. Before WP-241's pin the extract recorded no unit, each copy went with
/// its block and verify rejected the image (pin `wp232_km2_coll_direct_asm`, removed).
#[test]
fn render_wp232_km2_collision_direct_asm_split_blocks() {
    let x = "#pragma once\n\
             namespace legacy { asm(\"\"); struct S { int x; }; }\n\
             namespace legacy { asm(\"\"); struct M { int y; }; }\n\
             namespace legacy { inline int moved_fn() { return 3; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::M){2}.y + $(legacy::moved_fn)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let (staying, moving) = content_key_split_error(
        "wp232_km2_coll_direct_asm",
        &files,
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| ("x.h".to_owned(), nth_offset(x, "asm", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// WP-232 FR1 (R3 variant 2 — Bug class 2): the same C++26 `consteval { ... }` block
/// twice, split across staying (`S`) and moving (`M`) blocks beside an unrelated moving
/// block (`moved_fn`), under `-std=c++26`. Design 232r §5.5: the collision fails the
/// fold, naming both copies (fix rounds 1 and 2 pinned `M`).
#[test]
fn render_wp232_collision_consteval_split_blocks() {
    let x = "#pragma once\n\
             namespace legacy { consteval { int a = 1; (void)a; } struct S { int x; }; }\n\
             namespace legacy { consteval { int a = 1; (void)a; } struct M { int y; }; }\n\
             namespace legacy { inline int moved_fn() { return 4; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::M){2}.y + $(legacy::moved_fn)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let (staying, moving) = content_key_split_error_std(
        "wp232_coll_consteval",
        &files,
        &one("m.cpp"),
        "stay legacy::S\n",
        "c++26",
    );
    let at = |n| ("x.h".to_owned(), nth_offset(x, "consteval {", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// WP-232 (fix round 1's R3 variant 3; design 232r Rule C): three identical
/// `using namespace ::ext;` copies across 3 blocks (`S1`, `S2`, `M`), under a 2/1 split
/// (`S1`, `S2` stay, `M` moves) and a 1/2 split (`S1` stays, `S2`, `M` move), beside an
/// unrelated moving sibling. A directive collision: the fold fails on the first moving
/// copy, both ways.
#[test]
fn render_wp232_collision_three_copies_two_one_split() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { using namespace ::ext; struct S1 { E x; }; }\n\
             namespace legacy { using namespace ::ext; struct S2 { E x; }; }\n\
             namespace legacy { using namespace ::ext; struct M { E x; }; }\n\
             namespace legacy { inline int moved_fn() { return 6; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S1){{1}}.x.e + $(legacy::S2){{2}}.x.e \
             + $(legacy::M){{3}}.x.e + $(legacy::moved_fn)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let at = |n| ("x.h".to_owned(), nth_offset(x, "using namespace ::ext;", n));
    let pol_2_1 = "stay legacy::S1\nstay legacy::S2\n";
    let (staying, moving) =
        content_key_split_error("wp232_coll_3copy_2_1", &files, &one("m.cpp"), pol_2_1);
    assert_eq!((staying, moving), (at(0), at(2)));
    let pol_1_2 = "stay legacy::S1\n";
    let (staying, moving) =
        content_key_split_error("wp232_coll_3copy_1_2", &files, &one("m.cpp"), pol_1_2);
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// WP-232 (fix round 1's R3 variant 4): a cross-file `static_assert` collision (`a.h`
/// staying block vs `b.h` moving block), and an empty-mover block holding a colliding
/// using-directive (review 232b WA-B: keeping it whole drops the directive's effect from
/// the moving side). Design 232r §5.5: both fail the fold, naming both copies.
#[test]
fn render_wp232_collision_cross_file_and_empty_block() {
    // 4a. Cross-file collision between `a.h` and `b.h`.
    let a = "#pragma once\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct S { int x; }; }\n";
    let b = "#pragma once\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M { int y; }; }\n\
             namespace legacy { inline int moved_fn() { return 8; } }\n";
    let m = "#include \"a.h\"\n#include \"b.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::M){2}.y + $(legacy::moved_fn)(); }\n";
    let files = [("a.h", a), ("b.h", b), ("m.cpp", m)];
    let (staying, moving) =
        content_key_split_error("wp232_coll_xfile", &files, &one("m.cpp"), "stay legacy::S\n");
    assert_eq!(staying, ("a.h".to_owned(), nth_offset(a, "static_assert(", 0)));
    assert_eq!(moving, ("b.h".to_owned(), nth_offset(b, "static_assert(", 0)));

    // 4b. Empty-mover colliding block (`namespace legacy { using namespace ::ext; }`):
    //     fix round 1 kept it whole; a directive's side is not the fold's to change.
    let xe = "#pragma once\n\
              namespace ext { struct E { int e; }; }\n\
              namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
              namespace legacy { using namespace ::ext; }\n\
              namespace legacy { inline int moved_fn() { return 9; } }\n";
    let me = "#include \"x.h\"\n\
              int use() { return $(legacy::S){{1}}.x.e + $(legacy::moved_fn)(); }\n";
    let (staying, moving) = content_key_split_error(
        "wp232_coll_empty_blk",
        &[("x.h", xe), ("m.cpp", me)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| ("x.h".to_owned(), nth_offset(xe, "using namespace ::ext;", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// WP-232 FR1 (R4(b) — kills mutant K3 for `DeclKind::StaticAssert`): a namespace-scope
/// `static_assert` in a stayer block exports its content key into `StaySetPart.kept`,
/// compiles with `clang++-19`, and verifies cleanly while a sibling block moves.
#[test]
fn render_wp232_staying_static_assert_verifies() {
    let x = "#pragma once\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct S { int x; }; }\n\
             namespace legacy { inline int moved_fn() { return 11; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_k3_static_assert",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::moved_fn()"), "{}", r.summary());
    let unnamed = extracted_unnamed_keys(&r.fx);
    assert_eq!(unnamed.len(), 1, "expected 1 static_assert content key: {unnamed:?}");
    for k in &unnamed {
        assert!(r.out.stay_set.kept.contains(k), "static_assert key {k} missing from kept");
    }
}

/// WP-232 FR1 (R4(b) — kills mutant K3 for `DeclKind::FileScopeAsm`): a file-scope `asm`
/// inside a stayer block (via `extern "C++" { ... }`, exercising `collect_subtree_units`
/// while direct-member `FileScopeAsm` awaits Kiln request KM2,
/// `docs/requests/KM2-file-scope-asm-extent.md`) exports its content key into
/// `StaySetPart.kept`, compiles with `clang++-19`, and verifies cleanly while a sibling
/// block moves.
#[test]
fn render_wp232_staying_file_scope_asm_verifies() {
    let x = "#pragma once\n\
             namespace legacy { extern \"C++\" { asm(\"\"); struct S { int x; }; } }\n\
             namespace legacy { inline int moved_fn() { return 12; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_k3_file_scope_asm",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::moved_fn()"), "{}", r.summary());
    let unnamed = extracted_unnamed_keys(&r.fx);
    assert_eq!(unnamed.len(), 1, "expected 1 file-scope asm content key: {unnamed:?}");
    for k in &unnamed {
        assert!(r.out.stay_set.kept.contains(k), "file-scope asm key {k} missing from kept");
    }
}

/// Direct-member sibling of `render_wp232_staying_file_scope_asm_verifies` (Kiln
/// request KM2, `docs/requests/KM2-file-scope-asm-extent.md`). Since Kiln WP-4000
/// (#1075, `9ba2e8364`) the staying direct `asm` has its declaration extent: the extract
/// records its content key, the fold exports it in `kept`, and verify accepts the image
/// (pin `wp232_km2_direct_asm`, removed by WP-241).
#[test]
fn render_wp232_km2_staying_direct_asm_verifies() {
    let x = "#pragma once\n\
             namespace legacy { asm(\"\"); struct S { int x; }; }\n\
             namespace legacy { inline int moved_fn() { return 12; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::moved_fn)(); }\n";
    let r =
        run("wp232_km2_direct_asm", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::moved_fn()"), "{}", r.summary());
    let unnamed = extracted_unnamed_keys(&r.fx);
    assert_eq!(unnamed.len(), 1, "expected 1 direct file-scope asm content key: {unnamed:?}");
    for k in &unnamed {
        assert!(r.out.stay_set.kept.contains(k), "direct asm key {k} missing from kept");
    }
}

/// WP-232 FR1 (R4(b) — kills mutant K3 for `DeclKind::ConstevalBlock`): a C++26
/// `consteval { ... }` block inside a stayer block exports its content key into
/// `StaySetPart.kept` and verifies cleanly under `slip verify` (`-std=c++26`) while a
/// sibling block moves.
#[test]
fn render_wp232_staying_consteval_block_verifies() {
    let x = "#pragma once\n\
             namespace legacy { consteval { int a = 1; (void)a; } struct S { int x; }; }\n\
             namespace legacy { inline int moved_fn() { return 13; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.x + $(legacy::moved_fn)(); }\n";
    let r = run_c26_verify(
        "wp232_k3_consteval_block",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::moved_fn()"), "{}", r.summary());
    let unnamed = extracted_unnamed_keys(&r.fx);
    assert_eq!(unnamed.len(), 1, "expected 1 consteval block content key: {unnamed:?}");
    for k in &unnamed {
        assert!(r.out.stay_set.kept.contains(k), "consteval block key {k} missing from kept");
    }
}

// ===================================================================================
// WP-232 fix round 2 (design 232r §5.2): review 232b's probes by their own names, and
// the design's proofs. Bug classes: (A) "Slip decides lookup from how a record is
// stored" (the friend keep, deleted: a marked friend is requalified like any mark);
// (DU) "a collision path changes a using-directive's side" (design 232r §5.5, the
// fallback: every content-key collision, of any kind, is `FoldError::ContentKeySplit`).

/// The post image of `rel` in a converged case.
fn post_of(r: &Done, rel: &str) -> String {
    std::fs::read_to_string(r.fx.tree.root().join("zz_post").join(rel)).unwrap()
}

/// The dependency and header of review 232b's friend capture probes (Q1a): `legacy::g`
/// is befriended by the unqualified `g<>`, which ordinary lookup from `acme::inner::C`
/// would resolve to the dependency's `acme::inner::g` once `C` moves ([temp.friend]/1.3;
/// clang 19: a kept `g<>` returns 3 where the pre-image returns 1).
const WP232B_ACME_G: &str = "#pragma once\n\
    namespace acme { namespace inner { template <class U> constexpr int g(U) { return 2; } } }\n";

fn wp232b_friend_cap_header(class_head: &str) -> String {
    format!(
        "#pragma once\n\
         #include \"dep/acme.h\"\n\
         namespace legacy {{\n\
         template <class U> constexpr int g(U u) {{ if constexpr (requires {{ u.p; }}) return 1; else return 3; }}\n\
         namespace inner {{\n\
         {class_head} {{ friend constexpr int $(g|legacy::g)<>(C); private: {{T}} p = 1; }};\n\
         }}\n\
         }}\n"
    )
}

/// Review 232b Q1a (class A): the friend keep of fix round 1 kept `g<>` unqualified,
/// and the destination's `acme::inner::g` captured it. The marked friend is requalified
/// to `::acme::g<>`, which names the moved `legacy::g` whatever lookup finds in `acme`.
#[test]
fn friend_spec_captured_by_destination() {
    let x = wp232b_friend_cap_header("struct C").replace("{T}", "int");
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)($(legacy::inner::C){}); }\n";
    let r = run(
        "wp232b_friend_cap",
        &[("dep/acme.h", WP232B_ACME_G), ("x.h", &x), ("m.cpp", m)],
        &one("m.cpp"),
        "",
    );
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int ::acme::g<>(C);"), "not requalified:\n{post}");
    assert!(!post.contains("int g<>(C)"), "kept a capturable friend spelling:\n{post}");
}

/// Review 232b Q1a with a `static_assert` that proves the meaning in both images: the
/// pre-image and the post-image compile (the post image returns 1 only if the friend
/// names the moved `g`).
#[test]
fn friend_spec_captured_static_assert() {
    let x = wp232b_friend_cap_header("struct C").replace("{T}", "int");
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::inner::C){}) == 1);\n";
    let r = run(
        "wp232b_friend_cap_sa",
        &[("dep/acme.h", WP232B_ACME_G), ("x.h", &x), ("m.cpp", m)],
        &one("m.cpp"),
        "",
    );
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int ::acme::g<>(C);"), "not requalified:\n{post}");
}

/// Review 232b Q1b: the same capture with the friend in a class template (a DEPENDENT
/// `FriendForm` row).
#[test]
fn friend_spec_in_class_template_captured() {
    let x = wp232b_friend_cap_header("template <class T> struct C").replace("{T}", "T");
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)($(legacy::inner::C)<int>{}); }\n";
    let r = run(
        "wp232b_friend_tmpl_cap",
        &[("dep/acme.h", WP232B_ACME_G), ("x.h", &x), ("m.cpp", m)],
        &one("m.cpp"),
        "",
    );
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int ::acme::g<>(C);"), "not requalified:\n{post}");
    assert!(!post.contains("int g<>(C)"), "kept a capturable friend spelling:\n{post}");
}

/// Review 232b Q1c: a friend declared through a macro argument: requalified in the
/// argument like any mark.
#[test]
fn friend_in_macro() {
    let x = "#pragma once\n\
             #define BEFRIEND(n) friend constexpr int n<>(C);\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { return u.p; }\n\
             struct C { BEFRIEND($(g|legacy::g)) private: int p = 1; };\n\
             struct Other {};\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n\
             $(legacy::Other) go;\n";
    let r = run("wp232b_friend_macro", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = post_of(&r, "x.h");
    assert!(post.contains("BEFRIEND(::acme::g)"), "not requalified:\n{post}");
}

/// Review 232b Q1d: an unqualified friend function template (no template-id, so no
/// `FriendForm` specialization row), both sides moving.
#[test]
fn friend_function_template() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int h(U u);\n\
             struct C { template <class U> friend constexpr int $(h|legacy::h)(U); private: int p = 1; };\n\
             template <class U> constexpr int h(U u) { return u.p; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::h)($(legacy::C){}) == 1);\n";
    let r = run("wp232b_friend_fntmpl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int ::acme::h(U);"), "not requalified:\n{post}");
}

/// Review 232b Q1: an unqualified template-id keeps its binding with the class.
/// The qualified spelling permits the split and is respelled on the move.
#[test]
fn friend_spec_split() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { return u.p; }\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n";
    let r =
        run("wp232b_friend_split", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::C\n");
    assert_eq!(r.reasons("legacy::g"), [StayReason::S7Primary], "{}", r.summary());
    let qualified = x.replace("$(g|legacy::g)", "$(::legacy::g|legacy::g)");
    let r = run(
        "wp232b_friend_split_qualified",
        &[("x.h", &qualified), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::C\n",
    );
    assert!(r.stays("legacy::C") && !r.stays("legacy::g"), "{}", r.summary());
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int acme::g<>(C);"), "not requalified:\n{post}");
}

/// Design 232r `a3` (both move): a non-template friend `f` of `legacy::inner::C`, with
/// `acme::inner::f(double)` and `acme::f(long)` in a dependency. Requalified to
/// `::acme::inner::f`, the friend names the moved `f(C)` and nothing of the dependency.
#[test]
fn render_wp232r_a3_friend_both_move() {
    let dep = "#pragma once\n\
               namespace acme { namespace inner { constexpr int f(double) { return 2; } } \
               constexpr int f(long) { return 4; } }\n";
    let x = "#pragma once\n\
             #include \"dep/acme.h\"\n\
             namespace legacy { namespace inner {\n\
             struct C;\n\
             constexpr int f(C);\n\
             struct C { friend constexpr int $(f|legacy::inner::f(legacy::inner::C))(C); private: int p = 1; };\n\
             constexpr int f(C c) { return c.p; }\n\
             } }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::inner::f|legacy::inner::f(legacy::inner::C))\
             ($(legacy::inner::C){}) == 1);\n";
    let r = run("wp232r_a3", &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    assert!(!r.stays("legacy::inner::C"), "{}", r.summary());
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int ::acme::inner::f(C);"), "not requalified:\n{post}");
}

/// Design 232r `a3s`: an unqualified friend template stays with `legacy::C`.
/// The qualified form can keep access across the split by respelling `h`.
#[test]
fn render_wp232r_a3s_friend_template_split() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int h(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             struct C { template <class U> friend constexpr int $(h|legacy::h)(U); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::h)($(legacy::C){}) == 1);\n";
    let r = run("wp232r_a3s", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::C\n");
    assert_eq!(r.reasons("legacy::h"), [StayReason::S7Primary], "{}", r.summary());
    let qualified = x.replace("$(h|legacy::h)", "$(::legacy::h|legacy::h)");
    let r = run(
        "wp232r_a3s_qualified",
        &[("x.h", &qualified), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::C\n",
    );
    assert!(r.stays("legacy::C") && !r.stays("legacy::h"), "{}", r.summary());
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int acme::h(U);"), "not requalified:\n{post}");
}

/// Design 232r `a6`: `friend X;` in `legacy::inner::C`, with `acme::inner::X` in a
/// dependency: kept unqualified it would befriend `acme::inner::X` (clang 19: 3, not 1).
#[test]
fn render_wp232r_a6_friend_type() {
    let peek =
        "template <class T> static constexpr int peek(T t) { return requires { t.p; } ? 1 : 3; }";
    let dep = format!(
        "#pragma once\nnamespace acme {{ namespace inner {{ struct X {{ {peek} }}; }} }}\n"
    );
    let x = format!(
        "#pragma once\n\
         #include \"dep/acme.h\"\n\
         namespace legacy {{ struct X {{ {peek} }};\n\
         namespace inner {{ struct C {{ friend $(X|legacy::X); private: int p = 1; }}; }} }}\n"
    );
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::X)::peek($(legacy::inner::C){}) == 1);\n";
    let r = run("wp232r_a6", &[("dep/acme.h", &dep), ("x.h", &x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend ::acme::X;"), "not requalified:\n{post}");
}

/// Design 232r `a5` shape: a friend DEFINITION cannot be qualified (clang 19: "friend
/// function definition cannot be qualified"), so its name is no mark. What the extract
/// does with it: `f` is tied to `S` (it is declared in `S` only), the two stay or move
/// together, and the ADL call keeps finding it.
#[test]
fn render_wp232r_a5_friend_definition() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             struct S { friend constexpr int f(S s) { return s.v; } int v = 1; };\n\
             struct Other {};\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert(f($(legacy::S){}) == 1);\n\
             $(legacy::Other) go;\n";
    for (tag, policy, stays) in
        [("wp232r_a5_move", "", false), ("wp232r_a5_stay", "stay legacy::S\n", true)]
    {
        let r = run(tag, &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), policy);
        assert_eq!(r.stays("legacy::S"), stays, "{tag}: {}", r.summary());
        assert_eq!(r.stays("legacy::f(legacy::S)"), stays, "{tag}: the tie: {}", r.summary());
        assert!(!r.stays("legacy::Other"), "{tag}: {}", r.summary());
        let post = post_of(&r, "x.h");
        assert!(post.contains("friend constexpr int f(S s)"), "{tag}: respelled:\n{post}");
    }
}

// --- Content-key collisions (class DU, design 232r §5.5: every collision fails the fold)

/// Review 232b Q2a: one directive in three files, one copy staying, two moving: a
/// directive collision fails the fold, naming the staying copy and the first moving one.
#[test]
fn three_files() {
    let eh = "#pragma once\nnamespace ext { struct E { int e; }; }\n";
    let ah = "#pragma once\n#include \"e.h\"\nnamespace legacy { using namespace ::ext; struct S { E x; }; }\n";
    let bh = "#pragma once\n#include \"e.h\"\nnamespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let ch = "#pragma once\n#include \"e.h\"\nnamespace legacy { using namespace ::ext; struct N { E z; }; }\n";
    let m = "#include \"a.h\"\n#include \"b.h\"\n#include \"c.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e + $(legacy::N){{3}}.z.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232b_three_files",
        &[("e.h", eh), ("a.h", ah), ("b.h", bh), ("c.h", ch), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = nth_offset(ah, "using namespace ::ext;", 0);
    assert_eq!(staying, ("a.h".to_owned(), at));
    assert_eq!(moving, ("b.h".to_owned(), at));
}

/// Review 232b Q2b: a `static_assert`, an `asm` (in `extern "C++"`) and a directive, each
/// copied across a staying and a moving block. Design 232r §5.5: every collision fails
/// the fold; the error names the first staying and moving copy of the smallest colliding
/// id.
#[test]
fn mix() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { extern \"C++\" { asm(\"\"); } struct T { int t; }; }\n\
             namespace legacy { extern \"C++\" { asm(\"\"); } using namespace ::ext; struct M { E y; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct N { int n; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::T){2}.t + $(legacy::M){{3}}.y.e \
             + $(legacy::N){4}.n; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232b_mix",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\nstay legacy::T\n",
    );
    // The smallest colliding id is the `asm`'s: its linkage blocks in `T`'s and `M`'s roots.
    let at = |n| ("x.h".to_owned(), nth_offset(x, "extern", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// Review 232b Q2c: both copies in the inline namespace `legacy::v1`.
#[test]
fn inline_ns() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { inline namespace v1 { using namespace ::ext; struct S { E x; }; } }\n\
             namespace legacy { inline namespace v1 { using namespace ::ext; struct M { E y; }; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232b_inline_ns",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::v1::S\n",
    );
    let at = |n| nth_offset(x, "using namespace ::ext;", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// Review 232b Q2c': one copy in `legacy::v1`, one directly in `legacy`: two parents,
/// two keys, no collision; each copy goes with its block and the image verifies.
#[test]
fn inline_vs_outer() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { inline namespace v1 { using namespace ::ext; struct S { E x; }; } }\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let r = run(
        "wp232b_inline_outer",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::v1::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
}

/// Review 232b Q2d: copies of a directive written by one macro, across blocks.
#[test]
fn macro_copies() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             #define UX using namespace ::ext;\n\
             namespace legacy { UX struct S { E x; }; }\n\
             namespace legacy { UX struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232b_macro_copies",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| nth_offset(x, "UX struct", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// Review 232b Q2 N (over-refusal): a large moving block holding the directive of a
/// staying block. Fix round 1 pinned every mover of the block; Rule C fails the fold
/// instead (a pin would change the directive's side). The operator removes one copy or
/// ends both blocks on one side. CS-1 (design 232r §5.4, on evidence) is the package
/// that would let verify hold a split key and the fold split such a block.
#[test]
fn over_refusal() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; struct N { int n; }; \
             inline int f() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e + $(legacy::N){3}.n \
             + $(legacy::f)(); }\n";
    let (staying, moving) = content_key_split_error(
        "wp232b_over",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| nth_offset(x, "using namespace ::ext;", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// Review 232b Q2 control: no staying copy; the directive-only block moves and `M`
/// keeps finding `ext::E` in `acme`. Kiln WP-4536's ordinary type route
/// reaches P0 without making `M` an ADL stayer.
#[test]
fn empty_root_control() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){{2}}.y.e; }\n";
    let r = run("wp232b_empty_ctl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
    let post = post_of(&r, "m.cpp");
    assert!(post.contains("acme::M"), "{post}");
}

/// Review 232b Q2: a staying copy and a directive-only block. Fix round 1 kept the
/// directive-only root whole, so `acme` lost the directive; Rule C fails the fold.
#[test]
fn empty_root_kept() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { using namespace ::ext; struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){{2}}.y.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232b_empty_kept",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| nth_offset(x, "using namespace ::ext;", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// Review 232b Q2/Q3 (design 232r `b4`, class DU positional, plain N-3): a nested
/// opening whose members all stay, inside a `Mixed` root. The directive goes with the
/// moving part (`unnamed_stays` reads the root), the staying `S` loses it. Was pinned
/// rejected (`unknown type name 'E'`) until Kiln recorded the directive path of every row
/// (WP-4004); now DU-1 (WP-245, design 232r §3.4) requalifies the unmarked `E` in `S`
/// (R4, `::ext::E`: its directive moved, its use stays), and the image compiles with clang
/// 19 and verifies.
#[test]
fn nested_allstayers_in_mixed() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             struct M { int m; };\n\
             namespace in { using namespace ::ext; struct S { E x; }; }\n\
             struct N { int n; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::M){1}.m + $(legacy::in::S){{2}}.x.e + $(legacy::N){3}.n; }\n";
    let r =
        run("wp232b_nested_as", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::in::S\n");
    assert!(r.stays("legacy::in::S") && !r.stays("legacy::M"), "{}", r.summary());
    wp245_du1::assert_du(&r, "x.h", &[("E", "R4 ::ext::E")]);
}

/// Review 232b Q2/Q3 with a second copy of the nested directive in a moving block: both
/// copies read as moving (no collision), so it is the plain N-3 shape again: DU-1
/// requalifies `S`'s `E` (its directive moved) and keeps `T`'s (both move).
#[test]
fn nested_allstayers_in_mixed_copy() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy {\n\
             struct M { int m; };\n\
             namespace in { using namespace ::ext; struct S { E x; }; }\n\
             struct N { int n; };\n\
             }\n\
             namespace legacy { namespace in { using namespace ::ext; struct T { E y; }; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::M){1}.m + $(legacy::in::S){{2}}.x.e + $(legacy::N){3}.n \
             + $(legacy::in::T){{4}}.y.e; }\n";
    let r = run(
        "wp232b_nested_as_copy",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::in::S\n",
    );
    wp245_du1::assert_du(&r, "x.h", &[("E", "R4 ::ext::E"), ("E", "Keep")]);
    assert!(r.stays("legacy::in::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Review 232b Q2 (design 232r `b1`) + WP-234 Ruling #2: `h(1)` in `k()` reaches
/// `ext::h(int)` through both `using namespace ::ext;` directives under `--from`.
/// Ruling #2 pins both explicit content-keyed directives (`unkeyed_by_text`) and holds
/// `k()` via `S4Adl` (`ord_ns(Pinned, Keyed(k))`): all three blocks stay, `static_assert`
/// (`k() == 1`) holds, and the image verifies cleanly without silent miscompile.
#[test]
fn empty_root_overload() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { using namespace ::ext; struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::k)() == 1);\n\
             int use() { return $(legacy::S){1}.s + $(legacy::k)(); }\n";
    let r = run("wp232b_empty_ovl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && r.stays("legacy::k()"), "{}", r.summary());
    assert!(r.reasons("legacy::k()").contains(&StayReason::S4Adl), "{}", r.summary());
}

/// Review 232b Q2 control of `empty_root_overload` + WP-234 Ruling #2: the explicit
/// content-keyed `using namespace ::ext;` under `--from` is pinned (`unkeyed_by_text`),
/// so `k()` stays via `S4Adl` (sound over-stay; `h(1)` keeps calling `ext::h(int)`).
#[test]
fn empty_root_overload_control() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::k)() == 1);\n\
             int use() { return $(legacy::S){1}.s + $(legacy::k)(); }\n";
    let r =
        run("wp232b_empty_ovl_ctl", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(r.stays("legacy::S") && r.stays("legacy::k()"), "{}", r.summary());
    assert!(r.reasons("legacy::k()").contains(&StayReason::S4Adl), "{}", r.summary());
}

/// Review 232b Q2: a read-only (dependency) copy of the directive in `legacy` and an
/// owned copy that moves. The read-only copy is no unit of the plan (its text never
/// moves and it is in no opening of the fold), so nothing collides: the owned copy goes
/// with `M` to `acme`, the dependency keeps its own, and the image verifies.
#[test]
fn readonly_copy() {
    let dep = "#pragma once\n\
               namespace ext { struct E { int e; }; }\n\
               namespace legacy { using namespace ::ext; }\n";
    let x = "#pragma once\n\
             #include \"dep/old.h\"\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::M){{2}}.y.e; }\n";
    let r =
        run("wp232b_ro_copy", &[("dep/old.h", dep), ("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    assert!(!r.stays("legacy::M"), "{}", r.summary());
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
}

/// Review 232b Q2: a read-only copy, an owned copy in a staying block, nothing moving.
#[test]
fn readonly_copy_split() {
    let dep = "#pragma once\n\
               namespace ext { struct E { int e; }; }\n\
               namespace legacy { using namespace ::ext; }\n";
    let x = "#pragma once\n\
             #include \"dep/old.h\"\n\
             namespace legacy { using namespace ::ext; struct S { E x; }; }\n\
             namespace legacy { struct M { int y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){2}.y; }\n";
    let r = run(
        "wp232b_ro_split",
        &[("dep/old.h", dep), ("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Design 232r `b2` (class DU, the pin path): the moving copy of the directive is in a
/// block with a mover, which fix round 1 pinned, so `k` (another block) moved to `acme`
/// Design 232r `b2` (WP-234 Ruling #2 × WP-243): `k()` calls `h(1)` through `using
/// namespace ::ext;` under `--from`, so round 0 refuses `UnkeyedUnit` on the moving
/// directive's block (pinning `M`) and defers Pass 5b (WP-243). In round 1 `M` stays
/// (`S6Pin`), both directive copies stay (`AllStayers`), no collision remains, and the
/// image compiles (clang 19: `h(1) == 1`) and verifies cleanly.
#[test]
fn render_wp232r_b2_directive_collision_pin_path() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } struct E { int e; }; }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { using namespace ::ext; struct S { int s; }; }\n\
             namespace legacy { using namespace ::ext; struct M { E y; }; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::k)() == 1);\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){{2}}.y.e + $(legacy::k)(); }\n";
    assert_eq!(
        fold_rounds(
            "wp232r_b2_rounds",
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            "stay legacy::S\n"
        ),
        vec![Round::Refused(vec![BlockRefusalKind::UnkeyedUnit]), Round::Refused(vec![])]
    );
    let r = run("wp232r_b2", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::S\n");
    assert!(
        r.stays("legacy::S") && r.stays("legacy::M") && r.stays("legacy::k()"),
        "{}",
        r.summary()
    );
    assert!(r.reasons("legacy::M").contains(&StayReason::S6Pin), "{}", r.summary());
}

/// Design 232r §4 (class DU, the former pin path; §5.5): a `static_assert` collision
/// whose moving root also holds a using-directive (of another key, no collision of its
/// own). Pinning the root would keep that directive in `legacy`; the fold fails, naming
/// the `static_assert` copies.
#[test]
fn render_wp232r_collision_static_assert_root_with_directive() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct S { int s; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); using namespace ::ext; struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){{2}}.y.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232r_sa_root_udir",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| nth_offset(x, "static_assert(", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// Design 232r `b5` (class DU positional, N-3 with a call) — FIXED by WP-234 Ruling #2!
/// Previously `M` moved with the directive while `s` stayed and silently called `::h(long)`
/// (2, not 1), pinned `directive_user_split` in `relocate_render.p1`. Now `using namespace
/// ::ext;` is pinned (`unkeyed_by_text`), which pins `M` (sound over-stay, `S6Pin`), `s()`
/// keeps calling `ext::h(int)` (1), and both `clang++-19` and `slip verify` accept!
#[test]
fn render_wp232r_b5_directive_user_split_call() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { struct M { int m; }; using namespace ::ext; \
             constexpr int s() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::s)() == 1);\n\
             int use() { return $(legacy::M){1}.m + $(legacy::s)(); }\n";
    let r = run("wp232r_b5", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "stay legacy::s()\n");
    assert!(r.stays("legacy::s()") && r.stays("legacy::M"), "{}", r.summary());
    assert!(r.reasons("legacy::M").contains(&StayReason::S6Pin), "{}", r.summary());
    // WP-245 (DU-1): `h`'s path is the one directive, on the side of `s`: kept.
    wp245_du1::assert_du(&r, "x.h", &[("h", "Keep")]);
}

// --- Fix round 2's own variants (design 232r §4's Variants column and more)

/// Class A variant: `friend X<int>;` (a friend type written without a class-key binds by
/// ordinary lookup) in `legacy::inner::C`, with `acme::inner::X` in a dependency.
#[test]
fn render_wp232r_var_friend_type_template_id() {
    let peek = "static constexpr int peek(auto t) { return requires { t.p; } ? 1 : 3; }";
    let dep = format!(
        "#pragma once\nnamespace acme {{ namespace inner {{ template <class T> struct X {{ {peek} }}; }} }}\n"
    );
    let x = format!(
        "#pragma once\n\
         #include \"dep/acme.h\"\n\
         namespace legacy {{ template <class T> struct X {{ {peek} }};\n\
         namespace inner {{ struct C {{ friend $(X|legacy::X)<int>; private: int p = 1; }}; }} }}\n"
    );
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::X)<int>::peek($(legacy::inner::C){}) == 1);\n";
    let r = run(
        "wp232r_var_friend_type_tid",
        &[("dep/acme.h", &dep), ("x.h", &x), ("m.cpp", m)],
        &one("m.cpp"),
        "",
    );
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend ::acme::X<int>;"), "not requalified:\n{post}");
}

/// Class A variant: `friend class X;` split (the class stays, `X` moves): requalified to
/// `friend class ::acme::X;` (kept, it would declare a new `legacy::X`).
#[test]
fn render_wp232r_var_friend_class_split() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             struct X { static constexpr int peek(auto t) { return requires { t.p; } ? 1 : 3; } };\n\
             struct C { friend class $(X|legacy::X); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::X)::peek($(legacy::C){}) == 1);\n";
    let r = run(
        "wp232r_var_friend_class_split",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::C\n",
    );
    assert_eq!(r.reasons("legacy::X"), [StayReason::S7Primary], "{}", r.summary());
    let qualified = x.replace("$(X|legacy::X)", "$(::legacy::X|legacy::X)");
    let r = run(
        "wp232r_var_friend_class_split_qualified",
        &[("x.h", &qualified), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::C\n",
    );
    assert!(r.stays("legacy::C") && !r.stays("legacy::X"), "{}", r.summary());
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend class acme::X;"), "not requalified:\n{post}");
}

/// Class A variant: only the qualified friend can move away from the
/// befriended template.
#[test]
fn render_wp232r_var_friend_class_moves_function_stays() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n";
    let r = run(
        "wp232r_var_friend_fn_stays",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::g\n",
    );
    assert_eq!(r.reasons("legacy::C"), [StayReason::S7Primary], "{}", r.summary());
    let qualified = x.replace("$(g|legacy::g)", "$(::legacy::g|legacy::g)");
    let r = run(
        "wp232r_var_friend_fn_stays_qualified",
        &[("x.h", &qualified), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::g\n",
    );
    assert!(r.stays("legacy::g") && !r.stays("legacy::C"), "{}", r.summary());
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int legacy::g<>(C);"), "not requalified:\n{post}");
}

/// Class A variant: the befriending class is in an inline namespace.
#[test]
fn render_wp232r_var_friend_class_in_inline_namespace() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             inline namespace v1 { struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; }; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::g)($(legacy::C){}) == 1);\n";
    let r = run("wp232r_var_friend_inline_ns", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int ::acme::g<>(C);"), "not requalified:\n{post}");
}

/// Class A variant: an operator template-id friend (`operator==<>`).
#[test]
fn render_wp232r_var_friend_operator_template_id() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             template <class U> constexpr bool operator==(const U &u, int) { return requires { u.p; }; }\n\
             namespace inner { struct C { friend constexpr bool $(operator==|legacy::operator==)<>(const C &, int); \
             private: int p = 1; }; }\n\
             }\n";
    let m = "#include \"x.h\"\n\
             static_assert($(legacy::operator==)($(legacy::inner::C){}, 0));\n";
    let r = run("wp232r_var_friend_op_tid", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr bool ::acme::operator==<>(const C &, int);"), "{post}");
}

/// Class DU variant: a directive-only nested opening in the moving root, its copy in a
/// staying root: Rule C fails the fold.
#[test]
fn render_wp232r_var_directive_only_nested_opening() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { namespace in { using namespace ::ext; struct S { E x; }; } }\n\
             namespace legacy { namespace in { using namespace ::ext; } struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::in::S){{1}}.x.e + $(legacy::M){2}.m; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232r_var_udir_nested_only",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::in::S\n",
    );
    let at = |n| nth_offset(x, "using namespace ::ext;", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// Class DU variant: the directive collision in two files, the moving copy written by
/// a macro defined in a third header.
#[test]
fn render_wp232r_var_directive_two_files_macro_copy() {
    let u =
        "#pragma once\nnamespace ext { struct E { int e; }; }\n#define UX using namespace ::ext;\n";
    let a = "#pragma once\n#include \"u.h\"\nnamespace legacy { using namespace ::ext; struct S { E x; }; }\n";
    let b = "#pragma once\n#include \"u.h\"\nnamespace legacy { UX struct M { E y; }; }\n";
    let m = "#include \"a.h\"\n#include \"b.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232r_var_udir_two_files_macro",
        &[("u.h", u), ("a.h", a), ("b.h", b), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert_eq!(staying, ("a.h".to_owned(), nth_offset(a, "using namespace ::ext;", 0)));
    assert_eq!(moving, ("b.h".to_owned(), nth_offset(b, "UX", 0)));
}

/// Class DU variant (the former pin path, nested): a `static_assert` collision whose moving
/// root holds a using-directive in a NESTED opening only.
#[test]
fn render_wp232r_var_static_assert_root_with_nested_directive() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct S { int s; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); namespace in { using namespace ::ext; struct T { E t; }; } \
             struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::in::T){{3}}.t.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232r_var_sa_root_nested_udir",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| nth_offset(x, "static_assert(", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

/// Class DU control: a `static_assert` collision whose STAYING root holds a directive
/// and whose moving root holds none. Fix round 2 pinned the moving root (Rule C clause
/// 2); design 232r §5.5 (the fallback): it fails the fold like every collision.
#[test]
fn render_wp232r_var_static_assert_staying_root_with_directive_errors() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); using namespace ::ext; struct S { E s; }; }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M { int m; }; }\n\
             namespace legacy { inline int moved_fn() { return 3; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.s.e + $(legacy::M){2}.m + $(legacy::moved_fn)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let (staying, moving) = content_key_split_error(
        "wp232r_var_sa_staying_udir",
        &files,
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| ("x.h".to_owned(), nth_offset(x, "static_assert(", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// Every `unnamed` unit recorded in `MembersFact` across the extracted blobs, as
/// `(raw key, flags)`.
fn extracted_unnamed_units(fx: &Fixture) -> Vec<(Digest, u8)> {
    let mut units = Vec::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                for op in MembersFact::from_bytes(pl).unwrap().openings {
                    units.extend(op.unnamed.iter().map(|u| (u.key, u.flags)));
                }
            }
        }
    }
    units
}

/// Design 232r Q7 (TU-local identity): the same using-directive in the unnamed
/// namespaces of two headers of one TU. Each copy is TU-local, so its unit id is
/// `local_unit_key(key, file)` with its own file: two units, no collision, no Rule C
/// error; `S` and its copy stay, `M` and its copy move, and the image builds. Kills
/// "collision compared on raw key for TU-local units" (M7). Verify rejects the image
/// (its stated limit for two TU-local units of one key): pinned `tu_local_one_key`.
#[test]
fn render_wp232r_tu_local_directive_two_files_no_collision() {
    let uh = "#pragma once\nnamespace ext { struct E { int e; }; }\n";
    let ah = "#pragma once\n#include \"u.h\"\n\
             namespace legacy { namespace { using namespace ::ext; } struct S { E x; }; }\n";
    let bh = "#pragma once\n#include \"u.h\"\n\
             namespace legacy { namespace { using namespace ::ext; } struct M { E y; }; }\n";
    let m = "#include \"a.h\"\n#include \"b.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let files = [("u.h", uh), ("a.h", ah), ("b.h", bh), ("m.cpp", m)];
    let r = run("wp232r_tu_udir_two_files", &files, &one("m.cpp"), "stay legacy::S\n");
    let units = extracted_unnamed_units(&r.fx);
    assert_eq!(units.len(), 2, "{units:?}");
    assert_eq!(units[0].0, units[1].0, "one raw key: {units:?}");
    let both = UnnamedUnit::USING_DIRECTIVE | UnnamedUnit::TU_LOCAL;
    assert!(units.iter().all(|u| u.1 == both), "flags: {units:?}");
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// The two-TU form of the case above: each `.cpp` file has its own unnamed namespace
/// in `legacy` with the same directive. Two units, no collision; pinned
/// `tu_local_one_key` as above.
#[test]
fn render_wp232r_tu_local_directive_two_tus_no_collision() {
    let uh = "#pragma once\nnamespace ext { struct E { int e; }; }\n";
    let ah = "#include \"u.h\"\n\
             namespace legacy { namespace { using namespace ::ext; } struct S { E x; }; }\n\
             int a() { return $(legacy::S){{1}}.x.e; }\n";
    let bh = "#include \"u.h\"\n\
             namespace legacy { namespace { using namespace ::ext; } struct M { E y; }; }\n\
             int b() { return $(legacy::M){{2}}.y.e; }\n";
    let m = "int a();\nint b();\nint main() { return a() + b() == 3 ? 0 : 1; }\n";
    let obs: [(&str, &[&str]); 3] = [("a.cpp", &[]), ("b.cpp", &[]), ("m.cpp", &[])];
    let files = [("u.h", uh), ("a.cpp", ah), ("b.cpp", bh), ("m.cpp", m)];
    let r = run("wp232r_tu_udir_two_tus", &files, &obs, "stay legacy::S\n");
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
    link("wp232r_tu_udir_two_tus", &r, &["a.cpp", "b.cpp", "m.cpp"]);
}

/// Design 232r Q7 (TU-local identity, class DU): the same directive twice in the
/// unnamed namespace of ONE file, one copy in a staying block and one in a moving
/// block. One unit id (`local_unit_key(key, x.h)`), so a collision of a directive: Rule
/// C fails the fold, naming both copies.
#[test]
fn render_wp232r_tu_local_directive_one_file_collision() {
    let x = "#pragma once\n\
             namespace ext { struct E { int e; }; }\n\
             namespace legacy { namespace { using namespace ::ext; } struct S { E x; }; }\n\
             namespace legacy { namespace { using namespace ::ext; } struct M { E y; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){{2}}.y.e; }\n";
    let (staying, moving) = content_key_split_error(
        "wp232r_tu_udir_one_file",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| nth_offset(x, "using namespace ::ext;", n);
    assert_eq!(staying, ("x.h".to_owned(), at(0)));
    assert_eq!(moving, ("x.h".to_owned(), at(1)));
}

// --- Re-check c of fix round 2 (design 232r §5.5, the fallback): a pin made in a root
// with no directive spread through the stay fixed point (redeclarations of one unit
// key, S7 primary to specialisation) into another root holding `using namespace
// ::ext;`, and `k`'s `h(1)` changed from `ext::h(int)` (1) to `::h(long)` (2). Every
// collision now fails the fold, so no pin is made at all.

/// The header of review 232c's WA 1: the colliding `static_assert`s sit in roots with no
/// directive; `M` is redeclared in a third root that holds one.
const WP232R_DU_X: &str = "#pragma once\n\
    namespace ext { constexpr int h(int) { return 1; } }\n\
    constexpr int h(long) { return 2; }\n\
    namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
    namespace legacy { static_assert(sizeof(int) >= 2); struct M; }\n\
    namespace legacy { using namespace ::ext; struct M { int m; }; }\n\
    namespace legacy { constexpr int k() { return h(1); } }\n";

/// Review 232c WA 1 (WP-234 Ruling #2 × WP-243): `k()` uses `using namespace ::ext;`, so
/// round 0 refuses `UnkeyedUnit` on `M`'s defining root (pinning `M`) and holds `k()` via
/// `S4Adl`, deferring Pass 5b (WP-243). In round 1 `M` stays (`S6Pin`), both `static_assert`
/// copies stay, no collision remains, and the image compiles and verifies cleanly.
#[test]
fn render_wp232r_du_cross_root_pin() {
    let x = WP232R_DU_X;
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::k)(); }\n";
    assert_eq!(
        fold_rounds(
            "wp232r_du_cross_root_pin_rounds",
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            "stay legacy::S\n",
        ),
        vec![Round::Refused(vec![BlockRefusalKind::UnkeyedUnit]), Round::Refused(vec![])]
    );
    let r = run(
        "wp232r_du_cross_root_pin",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(
        r.stays("legacy::S") && r.stays("legacy::M") && r.stays("legacy::k()"),
        "{}",
        r.summary()
    );
    assert!(r.reasons("legacy::M").contains(&StayReason::S6Pin), "{}", r.summary());
}

/// Review 232c WA 1 through S7 (WP-234 Ruling #2 × WP-243): round 0 refuses `UnkeyedUnit` on
/// `T1<int>`'s directive root (pinning `T1`, keeping the primary via S7) and holds `k()` via
/// `S4Adl`; round 1 has both `static_assert`s staying and verifies cleanly.
#[test]
fn render_wp232r_du_cross_root_s7() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); template <class T> struct T1 { int t; }; }\n\
             namespace legacy { using namespace ::ext; template <> struct T1<int> { int u; }; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::T1)<int>{2}.u \
             + $(legacy::T1)<long>{3}.t + $(legacy::k)(); }\n";
    assert_eq!(
        fold_rounds(
            "wp232r_du_cross_root_s7_rounds",
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            "stay legacy::S\n",
        ),
        vec![Round::Refused(vec![BlockRefusalKind::UnkeyedUnit]), Round::Refused(vec![])]
    );
    let r = run(
        "wp232r_du_cross_root_s7",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(
        r.stays("legacy::S") && r.stays("legacy::T1") && r.stays("legacy::k()"),
        "{}",
        r.summary()
    );
}

/// Review 232c WA 1 through a span pin (WP-234 Ruling #2 × WP-243): round 0 refuses
/// `UnkeyedUnit` on `N`'s directive root (pinning `N`) and holds `k()` via `S4Adl`; round 1
/// keeps the `SA(N)` macro span (`static_assert` + `N`), with no collision. Until WP-300
/// `Other` moved; the macro span is in no run, so round 1 refuses and pins it.
#[test]
fn render_wp232r_du_cross_root_span_pin() {
    let x = "#pragma once\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             #define SA(n) static_assert(sizeof(int) >= 2); struct n\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { SA(N); struct Other { int o; }; }\n\
             namespace legacy { using namespace ::ext; struct N { int n; }; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::N){2}.n \
             + $(legacy::Other){3}.o + $(legacy::k)(); }\n";
    assert_eq!(
        fold_rounds(
            "wp232r_du_cross_root_span_pin_rounds",
            &[("x.h", x), ("m.cpp", m)],
            &one("m.cpp"),
            "stay legacy::S\n",
        ),
        vec![
            Round::Refused(vec![BlockRefusalKind::UnkeyedUnit]),
            Round::Refused(vec![BlockRefusalKind::StayNotHonoured]),
            Round::Refused(vec![])
        ]
    );
    let r = run(
        "wp232r_du_cross_root_span_pin",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(
        r.stays("legacy::S") && r.stays("legacy::N") && r.stays("legacy::k()"),
        "{}",
        r.summary()
    );
    // WP-300 (194r §2.3): the kept `SA(N)` span is macro-written, in no run: its root
    // refuses in round 1 and `Other` is pinned (it moved before W1).
    assert!(r.stays("legacy::Other"), "{}", r.summary());
}

/// Review 232c WA 1 across two files (WP-234 Ruling #2 × WP-243): round 0 refuses
/// `UnkeyedUnit` on `y.h`'s directive root (pinning `M`) and holds `k()` via `S4Adl`;
/// round 1 keeps both `static_assert`s in `x.h` and verifies cleanly.
#[test]
fn render_wp232r_du_cross_root_two_files() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M; }\n";
    let y = "#pragma once\n#include \"x.h\"\n\
             namespace ext { constexpr int h(int) { return 1; } }\n\
             constexpr int h(long) { return 2; }\n\
             namespace legacy { using namespace ::ext; struct M { int m; }; }\n\
             namespace legacy { constexpr int k() { return h(1); } }\n";
    let m = "#include \"y.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::k)(); }\n";
    assert_eq!(
        fold_rounds(
            "wp232r_du_cross_root_two_files_rounds",
            &[("x.h", x), ("y.h", y), ("m.cpp", m)],
            &one("m.cpp"),
            "stay legacy::S\n",
        ),
        vec![Round::Refused(vec![BlockRefusalKind::UnkeyedUnit]), Round::Refused(vec![])]
    );
    let r = run(
        "wp232r_du_cross_root_two_files",
        &[("x.h", x), ("y.h", y), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(
        r.stays("legacy::S") && r.stays("legacy::M") && r.stays("legacy::k()"),
        "{}",
        r.summary()
    );
    assert!(r.reasons("legacy::M").contains(&StayReason::S6Pin), "{}", r.summary());
}

/// Review 232c's control for WA 1: the same shape with no directive anywhere. It is
/// still a content-key collision (the two `static_assert`s), so under the fallback it
/// fails the fold too; fix round 2 pinned `M` and verified.
#[test]
fn render_wp232r_du_cross_root_control_no_directive() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); struct M; }\n\
             namespace legacy { struct M { int m; }; }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m + $(legacy::k)(); }\n";
    let (staying, moving) = content_key_split_error(
        "wp232r_du_cross_root_control",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    let at = |n| ("x.h".to_owned(), nth_offset(x, "static_assert(", n));
    assert_eq!((staying, moving), (at(0), at(1)));
}

/// Review 232c MF 2 (design 232r §3.1): a TU-local directive written by an `#include`
/// inside an unnamed namespace has its file (`inner.inc`), not the opening's (`x.h`);
/// the unit id would be scoped by the wrong file, so the extract fails closed with
/// `unit_unknown: unnamed_scope`. Kills "`unnamed_scopes_check` off" end to end.
#[test]
fn render_wp232r_tu_local_include_in_unnamed_fails_closed() {
    let u = "#pragma once\nnamespace ext { struct E { int e; }; }\n";
    let inc = "using namespace ::ext;\n";
    let x = "#pragma once\n#include \"u.h\"\n\
             namespace legacy { namespace {\n#include \"inner.inc\"\n} struct S { E x; }; }\n\
             namespace legacy { struct M { int m; }; }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){{1}}.x.e + $(legacy::M){2}.m; }\n";
    let files = [("u.h", u), ("inner.inc", inc), ("x.h", x), ("m.cpp", m)];
    let Err((_tree, _scratch, e)) =
        Fixture::try_build("wp232r_tu_inc_unnamed", &files, &one("m.cpp"))
    else {
        panic!("expected the extract to fail closed with `unit_unknown: unnamed_scope`");
    };
    assert!(e.contains("unit_unknown: unnamed_scope"), "{e}");
}

/// Review 232c N 2, Kiln WP-4009 (sema; #1075 `9ba2e8364`): `friend class Y;` inside
/// `legacy::C`, with `using namespace impl;` in `legacy` (the innermost enclosing
/// namespace). Clang 19 binds the friend to `legacy::impl::Y` (`[namespace.memdef]`:
/// ordinary lookup through the directive finds it), so `Y::peek(C{})` reads `p` and
/// returns 1 in both images (`link_run` runs both). Since WP-4009 Kiln binds it too, and
/// verify accepts the right image (pin `wp232r_kiln_wp4009_friend_udir`, class
/// `kiln_wp4009_friend_class_through_directive`, removed by WP-241; ledger row 93).
/// gcc declares a new `legacy::Y` here; clang 19 and Kiln agree.
#[test]
fn render_wp232r_wp4009_friend_class_through_directive_verifies() {
    let x = "#pragma once\n\
             namespace legacy {\n\
             namespace impl { struct Y { static constexpr int peek(auto t) { return requires { t.p; } ? 1 : 3; } }; }\n\
             using namespace impl;\n\
             struct C { friend class $(Y|legacy::impl::Y); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int main() { return $(legacy::impl::Y)::peek($(legacy::C){}) == 1 ? 0 : 1; }\n";
    let r = run("wp232r_kiln_wp4009_friend_udir", &[("x.h", x), ("m.cpp", m)], &one("m.cpp"), "");
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
    link_run("wp232r_kiln_wp4009_friend_udir", &r, &["m.cpp"]);
}

/// Review 232c N 1 (design 09's S5 arrival, outside design 232r): every marked friend
/// is requalified, and `use()` calls `legacy::g<C>` by a template-id; a dependency's
/// more constrained `acme::g` arrives at it once `g` and `C` move, so the post image
/// returns 5 where the pre image returns 1. The fold pins nothing for an arrival; verify
/// rejects the wrong image (`changed use()`): pinned `s5_arrival`. Fails closed.
#[test]
fn render_wp232r_friend_spec_unqualified_arrival_rejected() {
    let dep = "#pragma once\n\
               namespace acme { template <class U> requires true constexpr int g(U u) \
               { if constexpr (requires { u.p; }) return 5; else return 2; } }\n";
    let x = "#pragma once\n#include \"dep/acme.h\"\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             struct C { friend constexpr int $(g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)<$(legacy::C)>($(legacy::C){}); }\n";
    let r = run(
        "wp232r_friend_unq_arrival",
        &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "",
    );
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int ::acme::g<>(C);"), "not requalified:\n{post}");
}

// --- WP-232 closing commit (check d of the fallback): the fallback's known limits and
// the remaining review probes. Tests, spec and ledger only (no source change).

/// The header of check d's N-1 (macro span): a macro writes a `static_assert`, a stayer
/// `P` and a mover `Q` in one invocation; block 1 holds a staying copy.
const WP232_N1_MACRO_X: &str = "#pragma once\n\
    #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
    namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
    namespace legacy { SM }\n\
    namespace legacy { constexpr int k() { return 1; } }\n";
const WP232_N1_MACRO_M: &str = "#include \"x.h\"\n\
    int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p + $(legacy::Q){3}.q \
    + $(legacy::k)(); }\n";

/// Check d N-1 (fixed by WP-243). Round 1 refuses `macro_body` at `SM` (pinning `Q`), so
/// the span is in no stayer run and its `static_assert` reads as moving against block
/// 1's staying copy; before WP-243 Pass 5b failed the fold there, in a round whose plan
/// is never applied. Pass 5b now reads collisions only in a round with no refusal: after
/// the pin the whole block stays, nothing collides, and the image compiles and verifies.
#[test]
fn render_wp232_collision_read_after_refusals_macro_span() {
    let files = [("x.h", WP232_N1_MACRO_X), ("m.cpp", WP232_N1_MACRO_M)];
    let policy = "stay legacy::S\nstay legacy::P\n";
    let r = run("wp232_n1_macro_span", &files, &one("m.cpp"), policy);
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(r.stays("legacy::P") && r.stays("legacy::Q"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
    assert_eq!(r.dispositions("x.h")[..2], [STAY, STAY], "{}", r.summary());
}

/// The control of the case above: without block 1's copy there is no collision; round
/// 1 refuses `macro_body` (pinning `Q`) and block 2 then stays whole.
#[test]
fn render_wp232_collision_read_in_refused_round_macro_span_control() {
    let x = WP232_N1_MACRO_X
        .replace("struct S { int s; }; static_assert(sizeof(int) >= 2);", "struct S { int s; };");
    let r = run(
        "wp232_n1_macro_span_ctl",
        &[("x.h", &x), ("m.cpp", WP232_N1_MACRO_M)],
        &one("m.cpp"),
        "stay legacy::S\nstay legacy::P\n",
    );
    assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(r.stays("legacy::P") && r.stays("legacy::Q"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

/// Check d N-1, the block-level form: `pq.inc` writes an opening of `legacy::inner`
/// holding a `static_assert`, a stayer `P` and a mover `Q`, included in `legacy`; its
/// root is in the includer, so it refuses `include_split` in round 1 and its
/// `static_assert` reads as moving against the staying copy beside `S`.
const WP232_N1_INC: &str = "namespace inner { static_assert(sizeof(int) >= 2); \
    struct P { int p; }; struct Q { int q; }; }\n";
const WP232_N1_INC_X: &str = "#pragma once\n\
    namespace legacy { namespace inner { static_assert(sizeof(int) >= 2); struct S { int s; }; } }\n\
    namespace legacy {\n#include \"pq.inc\"\n}\n\
    namespace legacy { constexpr int k() { return 1; } }\n";
const WP232_N1_INC_M: &str = "#include \"x.h\"\n\
    int use() { return $(legacy::inner::S){1}.s + $(legacy::inner::P){2}.p \
    + $(legacy::inner::Q){3}.q + $(legacy::k)(); }\n";

/// Check d N-1, included mixed opening (fixed by WP-243): the same provisional
/// collision as the macro-span form, from an `include_split` refusal in round 1. Read
/// only in the refusal-free round 2, where `pq.inc`'s opening stays whole: the fold
/// converges, and the image compiles and verifies.
#[test]
fn render_wp232_collision_read_after_refusals_included_mixed() {
    let files = [("pq.inc", WP232_N1_INC), ("x.h", WP232_N1_INC_X), ("m.cpp", WP232_N1_INC_M)];
    let policy = "stay legacy::inner::S\nstay legacy::inner::P\n";
    let r = run("wp232_n1_inc_mixed", &files, &one("m.cpp"), policy);
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.refused(0, "pq.inc", IS), "{}", r.summary());
    assert!(r.stays("legacy::inner::P") && r.stays("legacy::inner::Q"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

/// The control of the case above: without the copy beside `S`, no collision; the fold
/// converges.
#[test]
fn render_wp232_collision_read_in_refused_round_included_mixed_control() {
    let x = WP232_N1_INC_X.replace("static_assert(sizeof(int) >= 2); struct S", "struct S");
    let r = run(
        "wp232_n1_inc_mixed_ctl",
        &[("pq.inc", WP232_N1_INC), ("x.h", &x), ("m.cpp", WP232_N1_INC_M)],
        &one("m.cpp"),
        "stay legacy::inner::S\nstay legacy::inner::P\n",
    );
    assert!(r.stays("legacy::inner::P") && r.stays("legacy::inner::Q"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

// --- WP-243: Pass 5b reads collisions only in a round with no refusal (check d N-1's
// class: a check that reads a round's provisional state as final).

/// WP-243 variant 1, a refusal in round 2: `SM` refuses `macro_body` in round 1 (pinning
/// the primary `Q`), which keeps `Q<int>` by S7 in round 2, where `TM` (`Q<int>` with
/// the mover `R`) refuses `macro_body` in turn. Round 1 has no collision (both copies of
/// the `static_assert` move); round 2's sides collide (`SM`'s copy stays, `TM`'s is in a
/// refused span), although round 2 also applies nothing; round 3 keeps both. Kills a
/// check of every round and a check of every round after the first ("the last").
#[test]
fn render_wp243_collision_read_after_refusal_in_round_2() {
    let x = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; \
             template <class T> struct Q { T q; };\n\
             #define TM static_assert(sizeof(int) >= 2); template <> struct Q<int> { int z; }; \
             struct R { int r; };\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { SM }\n\
             namespace legacy { TM }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p + $(legacy::Q)<char>{3}.q \
             + $(legacy::Q|legacy::Q<int>)<int>{4}.z + $(legacy::R){5}.r + $(legacy::k)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let policy = "stay legacy::S\nstay legacy::P\n";
    let r = run("wp243_round2_refusal", &files, &one("m.cpp"), policy);
    assert_eq!(r.rounds.len(), 3, "{}", r.summary());
    assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(r.refused(1, "x.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(r.stays("legacy::Q<int>") && r.stays("legacy::R"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

/// WP-243 variant 2, two refusals in one round: the macro-span form (`SM`, `macro_body`)
/// and the included form (`pq.inc`, `include_split`) of check d N-1 in one header, each
/// refused span holding a copy of a `static_assert` that also stays in block 1. Round 1
/// refuses both and applies nothing; round 2 keeps both spans whole and nothing collides.
#[test]
fn render_wp243_collision_read_after_two_refusals_in_one_round() {
    let x = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); \
             namespace inner { static_assert(sizeof(int) >= 2); struct S { int s; }; } }\n\
             namespace legacy { SM }\n\
             namespace legacy {\n#include \"pq.inc\"\n}\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p + $(legacy::Q){3}.q \
             + $(legacy::inner::S){4}.s + $(legacy::inner::P){5}.p + $(legacy::inner::Q){6}.q \
             + $(legacy::k)(); }\n";
    let files = [("pq.inc", WP232_N1_INC), ("x.h", x), ("m.cpp", m)];
    let policy = "stay legacy::S\nstay legacy::P\nstay legacy::inner::S\nstay legacy::inner::P\n";
    let r = run("wp243_two_refusals", &files, &one("m.cpp"), policy);
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(r.refused(0, "pq.inc", IS), "{}", r.summary());
    assert!(r.stays("legacy::Q") && r.stays("legacy::inner::Q"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

/// WP-243 variant 3, a true collision behind a refusal (review 232d's
/// `zz232d_round2_true_collision`): round 1 refuses `macro_body` at `SM` and reads no
/// collision; in round 2, the first with no refusal, `SM`'s copy stays and block 3's
/// moves, and the fold fails, naming both. Kills "never check".
#[test]
fn render_wp243_true_collision_after_refusal_errors() {
    let x = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; }\n\
             namespace legacy { SM }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); constexpr int k() { return 1; } }\n";
    let files = [("x.h", x), ("m.cpp", WP232_N1_MACRO_M)];
    let rounds =
        fold_rounds("wp243_true_behind", &files, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
    assert_eq!(
        rounds,
        [
            // WP-252: the staying `P` lies in the refused span, so rule H-F refuses
            // its root too (its pins are the span's mover `Q`: same cure).
            Round::Refused(vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody]),
            Round::Split(
                ("x.h".to_owned(), nth_offset(x, "SM }", 0)),
                ("x.h".to_owned(), nth_offset(x, "static_assert(", 1)),
            ),
        ]
    );
}

/// WP-243 variant 3b, a true collision already in round 1 beside a refusal elsewhere:
/// block 2 (`S`, staying) and block 4 (moving) hold one `static_assert`, while `SM`
/// refuses `macro_body`. The refused round 1 reads nothing; round 2, refusal-free, fails
/// with both offsets (the error is not lost, only read in the round that is applied).
#[test]
fn render_wp243_true_collision_beside_refusal_errors_in_next_round() {
    let x = "#pragma once\n\
             #define SM struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(long) >= 4); }\n\
             namespace legacy { SM }\n\
             namespace legacy { static_assert(sizeof(long) >= 4); constexpr int k() { return 1; } }\n";
    let files = [("x.h", x), ("m.cpp", WP232_N1_MACRO_M)];
    let rounds =
        fold_rounds("wp243_true_beside", &files, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
    let at = |n| nth_offset(x, "static_assert(", n);
    assert_eq!(
        rounds,
        [
            // WP-252: the staying `P` lies in the refused span, so rule H-F refuses
            // its root too (its pins are the span's mover `Q`: same cure).
            Round::Refused(vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody]),
            Round::Split(("x.h".to_owned(), at(0)), ("x.h".to_owned(), at(1))),
        ]
    );
}

/// WP-243 variant 4, the refusal in another TU's file: `n.cpp` alone includes `y.h`,
/// whose `SM` refuses `macro_body` in round 1 with a copy of the `static_assert` that
/// stays beside `S` in `m.cpp`'s `x.h`. The round refuses as a whole (one fold over
/// every observer), so nothing is read until round 2, where both copies stay.
#[test]
fn render_wp243_collision_read_after_refusal_in_other_tu() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let y = "#pragma once\n\
             #define SM static_assert(sizeof(int) >= 2); struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { SM }\n";
    let mc = "#include \"x.h\"\nint use() { return $(legacy::S){1}.s + $(legacy::k)(); }\n";
    let nc = "#include \"y.h\"\nint use2() { return $(legacy::P){2}.p + $(legacy::Q){3}.q; }\n";
    let files = [("x.h", x), ("y.h", y), ("m.cpp", mc), ("n.cpp", nc)];
    let obs: [(&str, &[&str]); 2] = [("m.cpp", &[]), ("n.cpp", &[])];
    let r = run("wp243_other_tu", &files, &obs, "stay legacy::S\nstay legacy::P\n");
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.refused(0, "y.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(!r.refused_any(0, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::Q"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

/// WP-243 variant 4b, the refusal in another TU's file, whose pin keeps a third file:
/// `n.cpp` alone includes `y.h`, whose `SM` refuses `macro_body` in round 1 (pinning the
/// primary `Q`); `z.h`, included by `y.h` and refusing nothing, holds `Q<int>` and a copy
/// of the `static_assert` that stays beside `S` in `m.cpp`'s `x.h`. In round 1 `z.h`'s
/// block reads `AllMovers`; once `Q` is pinned, `Q<int>` keeps it whole (S7). Kills a
/// check of each file (or TU) that refuses nothing: the round is provisional everywhere.
#[test]
fn render_wp243_collision_read_after_refusal_in_other_tu_keeps_third_file() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let y = "#pragma once\n\
             #define SM struct P { int p; }; template <class T> struct Q { T q; };\n\
             namespace legacy { SM }\n\
             #include \"z.h\"\n";
    let z = "#pragma once\n\
             namespace legacy { template <> struct Q<int> { int z; }; \
             static_assert(sizeof(int) >= 2); }\n";
    let mc = "#include \"x.h\"\nint use() { return $(legacy::S){1}.s + $(legacy::k)(); }\n";
    let nc = "#include \"y.h\"\n\
             int use2() { return $(legacy::P){2}.p + $(legacy::Q)<char>{3}.q \
             + $(legacy::Q|legacy::Q<int>)<int>{4}.z; }\n";
    let files = [("x.h", x), ("y.h", y), ("z.h", z), ("m.cpp", mc), ("n.cpp", nc)];
    let obs: [(&str, &[&str]); 2] = [("m.cpp", &[]), ("n.cpp", &[])];
    let r = run("wp243_other_tu_third", &files, &obs, "stay legacy::S\nstay legacy::P\n");
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.refused(0, "y.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(!r.refused_any(0, "z.h") && !r.refused_any(0, "x.h"), "{}", r.summary());
    assert!(r.stays("legacy::Q<int>"), "{}", r.summary());
    assert_eq!(r.dispositions("z.h"), [STAY], "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

/// WP-243 variant 5, a refusal whose pin keeps an unrefused block: `SM` refuses
/// `macro_body` in round 1, pinning the primary `Q`; block 3 holds `Q<int>` and a copy of
/// block 1's staying `static_assert`, and is neither refused nor in a refused span, but
/// reads `AllMovers` in round 1 because `Q<int>` follows `Q` only once `Q` is pinned
/// (S7). Round 2 keeps block 3 whole and nothing collides. Kills a check that skips only
/// the units of refused spans and blocks: the whole round is provisional.
#[test]
fn render_wp243_collision_read_after_refusal_pin_keeps_other_block() {
    let x = "#pragma once\n\
             #define SM struct P { int p; }; template <class T> struct Q { T q; };\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { SM }\n\
             namespace legacy { template <> struct Q<int> { int z; }; static_assert(sizeof(int) >= 2); }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::P){2}.p + $(legacy::Q)<char>{3}.q \
             + $(legacy::Q|legacy::Q<int>)<int>{4}.z + $(legacy::k)(); }\n";
    let files = [("x.h", x), ("m.cpp", m)];
    let r = run("wp243_pin_keeps_other", &files, &one("m.cpp"), "stay legacy::S\nstay legacy::P\n");
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.refused(0, "x.h", BlockRefusalKind::MacroBody), "{}", r.summary());
    assert!(r.stays("legacy::Q<int>"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
    assert_eq!(r.dispositions("x.h")[..3], [STAY, STAY, STAY], "{}", r.summary());
}

/// Review 243 MF-1, variant A: a true collision whose two copies both sit in a refused
/// block (`pq.inc`'s included mixed opening refuses `include_split`), with a third copy
/// in a moving block of `x.h`. Round 1 refuses and reads nothing; round 2, with no
/// refusal, keeps the included block whole (both its copies stay) while the third copy
/// moves with `k2`, and the fold fails, naming a `pq.inc` copy and the `x.h` copy. A
/// collision whose staying copies sat in a block-refused opening is not lost.
#[test]
fn render_wp243_both_copies_in_refused_block_true_collision() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); struct P { int p; }; \
               static_assert(sizeof(int) >= 2); struct Q { int q; }; }\n";
    let x = "#pragma once\n\
             namespace legacy { namespace inner { struct S { int s; }; } }\n\
             namespace legacy {\n#include \"pq.inc\"\n}\n\
             namespace legacy { namespace inner { static_assert(sizeof(int) >= 2); \
             constexpr int k2() { return 1; } } }\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::inner::S){1}.s + $(legacy::inner::P){2}.p \
             + $(legacy::inner::Q){3}.q + $(legacy::inner::k2)() + $(legacy::k)(); }\n";
    let files = [("pq.inc", inc), ("x.h", x), ("m.cpp", m)];
    let rounds = fold_rounds(
        "wp243_both_in_refused",
        &files,
        &one("m.cpp"),
        "stay legacy::inner::S\nstay legacy::inner::P\n",
    );
    assert_eq!(
        rounds,
        [
            // WP-252: the staying `P` lies in each refused span, so rule H-F refuses
            // each root too (its pins are the span's mover `Q`: same cure).
            Round::Refused(vec![
                IS,
                BlockRefusalKind::StayNotHonoured,
                BlockRefusalKind::StayNotHonoured,
                IS,
            ]),
            Round::Split(
                ("pq.inc".to_owned(), nth_offset(inc, "static_assert(", 0)),
                ("x.h".to_owned(), nth_offset(x, "static_assert(", 0)),
            ),
        ]
    );
}

/// Review 243 MF-1, variant A's control: without the moving copy, round 2 keeps the
/// included block whole (both copies stay, `Q` with them) and converges.
#[test]
fn render_wp243_both_copies_in_refused_block_control() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); struct P { int p; }; \
               static_assert(sizeof(int) >= 2); struct Q { int q; }; }\n";
    let x = "#pragma once\n\
             namespace legacy { namespace inner { struct S { int s; }; } }\n\
             namespace legacy {\n#include \"pq.inc\"\n}\n\
             namespace legacy { constexpr int k() { return 1; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::inner::S){1}.s + $(legacy::inner::P){2}.p \
             + $(legacy::inner::Q){3}.q + $(legacy::k)(); }\n";
    let files = [("pq.inc", inc), ("x.h", x), ("m.cpp", m)];
    let r = run(
        "wp243_both_in_refused_ctl",
        &files,
        &one("m.cpp"),
        "stay legacy::inner::S\nstay legacy::inner::P\n",
    );
    assert_eq!(r.rounds.len(), 2, "{}", r.summary());
    assert!(r.refused(0, "pq.inc", IS), "{}", r.summary());
    assert!(r.stays("legacy::inner::Q"), "{}", r.summary());
    assert!(!r.stays("legacy::k()"), "{}", r.summary());
}

/// Review 243 MF-1, variant B: a true collision across two TUs, only one TU's file
/// refusing. `x.h` (TU `m.cpp`) holds a copy beside the staying `S`; `y.h` (TU `n.cpp`)
/// refuses `macro_body` at `SM` and holds a moving copy in a separate, unrefused block.
/// Round 1 refuses as a whole and reads nothing; round 2, with no refusal, fails with the
/// `x.h` staying copy and the `y.h` moving copy.
#[test]
fn render_wp243_two_tus_true_collision_one_refuses() {
    let x = "#pragma once\n\
             namespace legacy { struct S { int s; }; static_assert(sizeof(int) >= 2); }\n";
    let y = "#pragma once\n\
             #define SM struct P { int p; }; struct Q { int q; };\n\
             namespace legacy { SM }\n\
             namespace legacy { static_assert(sizeof(int) >= 2); constexpr int k() { return 1; } }\n";
    let mc = "#include \"x.h\"\nint use() { return $(legacy::S){1}.s; }\n";
    let nc = "#include \"y.h\"\n\
              int use2() { return $(legacy::P){2}.p + $(legacy::Q){3}.q + $(legacy::k)(); }\n";
    let files = [("x.h", x), ("y.h", y), ("m.cpp", mc), ("n.cpp", nc)];
    let obs: [(&str, &[&str]); 2] = [("m.cpp", &[]), ("n.cpp", &[])];
    let rounds = fold_rounds("wp243_two_tus", &files, &obs, "stay legacy::S\nstay legacy::P\n");
    assert_eq!(
        rounds,
        [
            // WP-252: the staying `P` lies in the refused span, so rule H-F refuses
            // its root too (its pins are the span's mover `Q`: same cure).
            Round::Refused(vec![BlockRefusalKind::StayNotHonoured, BlockRefusalKind::MacroBody]),
            Round::Split(
                ("x.h".to_owned(), nth_offset(x, "static_assert(", 0)),
                ("y.h".to_owned(), nth_offset(y, "static_assert(", 0)),
            ),
        ]
    );
}

/// Check d N-2: `in.inc` writes an opening of `legacy::inner` that holds only a
/// content-keyed unit (no member), included in a staying block of `legacy`.
const WP232_N2_X: &str = "#pragma once\n\
    namespace legacy { struct S { int s; };\n#include \"in.inc\"\n}\n\
    namespace legacy { struct M { int m; }; }\n";
const WP232_N2_M: &str = "#include \"x.h\"\n\
    int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";

/// Check d N-2 (known limit; fails closed, a spurious error with a false message): ONE
/// `static_assert`, recorded twice by the extract, at the include span in the includer
/// (staying) and in `in.inc`'s own opening, which has no stayer and so reads
/// `AllMovers` although its text stays. Pass 5b reports a collision of the unit with
/// itself, and the repair it offers ("remove one copy by hand") is impossible. Fix
/// round 2's kept root absorbed it; with the check off the image compiles and verifies.
/// → design CS-1 (with refusing the minimum). Asserts today's error.
#[test]
fn known_limit_wp232_included_unnamed_only_opening_self_collision() {
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); }\n";
    let x = WP232_N2_X;
    let (staying, moving) = content_key_split_error(
        "wp232_n2_inc_one",
        &[("in.inc", inc), ("x.h", x), ("m.cpp", WP232_N2_M)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert_eq!(staying, ("x.h".to_owned(), nth_offset(x, "#include \"in.inc\"", 0)));
    assert_eq!(moving, ("in.inc".to_owned(), nth_offset(inc, "static_assert(", 0)));
}

/// The directive form of the case above (`namespace inner { using namespace ::ext; }`):
/// the same self-collision. → design CS-1. Asserts today's error.
#[test]
fn known_limit_wp232_included_unnamed_only_opening_self_collision_directive() {
    let inc = "namespace inner { using namespace ::ext; }\n";
    let x = format!(
        "#pragma once\nnamespace ext {{ struct E {{ int e; }}; }}\n{}",
        &WP232_N2_X["#pragma once\n".len()..]
    );
    let (staying, moving) = content_key_split_error(
        "wp232_n2_inc_one_udir",
        &[("in.inc", inc), ("x.h", &x), ("m.cpp", WP232_N2_M)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert_eq!(staying, ("x.h".to_owned(), nth_offset(&x, "#include \"in.inc\"", 0)));
    assert_eq!(moving, ("in.inc".to_owned(), nth_offset(inc, "using namespace", 0)));
}

/// Controls of check d N-2: the included file has no opening of its own (the
/// `static_assert` is written directly in `legacy`), or the includer moves too. One
/// record, or two that agree: the fold converges.
#[test]
fn render_wp232_included_unnamed_only_opening_controls() {
    let flat = "static_assert(sizeof(int) >= 2);\n";
    let r = run(
        "wp232_n2_inc_flat",
        &[("in.inc", flat), ("x.h", WP232_N2_X), ("m.cpp", WP232_N2_M)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
    let inc = "namespace inner { static_assert(sizeof(int) >= 2); }\n";
    let r = run(
        "wp232_n2_inc_all_move",
        &[("in.inc", inc), ("x.h", WP232_N2_X), ("m.cpp", WP232_N2_M)],
        &one("m.cpp"),
        "",
    );
    assert!(!r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// Review 232c N 1 (MF-1 of check d), the qualified form: a template-id friend written
/// `::legacy::g<>` is respelled `acme::g<>` (the reference render writes the marked
/// qualified name), and the dependency's more
/// constrained `acme::g` arrives at `use()`'s call once `g` and `C` move (1 to 5). The
/// fold pins nothing for an arrival; verify rejects the wrong image: pinned
/// `s5_arrival`. Fails closed.
#[test]
fn render_wp232r_friend_spec_qualified_arrival_rejected() {
    let dep = "#pragma once\n\
               namespace acme { template <class U> requires true constexpr int g(U u) \
               { if constexpr (requires { u.p; }) return 5; else return 2; } }\n";
    let x = "#pragma once\n#include \"dep/acme.h\"\n\
             namespace legacy {\n\
             template <class U> constexpr int g(U u) { if constexpr (requires { u.p; }) return 1; else return 3; }\n\
             struct C { friend constexpr int $(::legacy::g|legacy::g)<>(C); private: int p = 1; };\n\
             }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::g)<$(legacy::C)>($(legacy::C){}); }\n";
    let r = run(
        "wp232r_friend_q_arrival",
        &[("dep/acme.h", dep), ("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "",
    );
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
    let post = post_of(&r, "x.h");
    assert!(post.contains("friend constexpr int acme::g<>(C);"), "not requalified:\n{post}");
}

/// Check d N-5: the `static_assert` form of `tu_local_one_key`: TU-local copies in the
/// unnamed namespaces of two files of one TU are two units (ids scoped by file), so no
/// collision; one stays, one moves. Verify rejects the image by its `spec/verify.md`
/// §2.3 limit (one raw key, `stale … moved`): pinned `tu_local_one_key`. Fails closed.
#[test]
fn render_wp232r_tu_local_static_assert_two_files_no_collision() {
    let x = "#pragma once\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct S { int s; }; }\n";
    let y = "#pragma once\n#include \"x.h\"\n\
             namespace legacy { namespace { static_assert(sizeof(int) >= 2); } struct M { int m; }; }\n";
    let m = "#include \"y.h\"\n\
             int use() { return $(legacy::S){1}.s + $(legacy::M){2}.m; }\n";
    let r = run(
        "wp232r_tu_sa_two_files",
        &[("x.h", x), ("y.h", y), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::S\n",
    );
    assert!(r.rounds.iter().all(Vec::is_empty), "{}", r.summary());
    assert!(r.stays("legacy::S") && !r.stays("legacy::M"), "{}", r.summary());
}

/// KM2 variant: a staying `asm` in a nested opening (no `extern "C++"`). Since Kiln
/// WP-4000 (#1075, `9ba2e8364`) it has its declaration extent: its content key is
/// recorded and kept, and verify accepts the image (pin `wp232_km2_nested_asm`, removed
/// by WP-241).
#[test]
fn render_wp232r_km2_nested_opening_asm() {
    let x = "#pragma once\n\
             namespace legacy { namespace in { asm(\"\"); struct S { int x; }; } }\n\
             namespace legacy { inline int moved_fn() { return 12; } }\n";
    let m = "#include \"x.h\"\n\
             int use() { return $(legacy::in::S){1}.x + $(legacy::moved_fn)(); }\n";
    let r = run(
        "wp232_km2_nested_asm",
        &[("x.h", x), ("m.cpp", m)],
        &one("m.cpp"),
        "stay legacy::in::S\n",
    );
    assert!(r.stays("legacy::in::S") && !r.stays("legacy::moved_fn()"), "{}", r.summary());
    let unnamed = extracted_unnamed_keys(&r.fx);
    assert_eq!(unnamed.len(), 1, "expected 1 nested file-scope asm content key: {unnamed:?}");
    for k in &unnamed {
        assert!(r.out.stay_set.kept.contains(k), "nested asm key {k} missing from kept");
    }
}

/// The review of P-b, landed as permanent tests (its fix round).
#[path = "pb224_review/cases.rs"]
mod pb224_review_cases;

/// WP-234 (Design 227r P1): lookup holds extracted from Kiln's lookup-route records.
#[path = "wp234_holds/cases.rs"]
mod wp234_holds;

/// WP-245 (DU-1): the reference render's use of `directive_keep`.
#[path = "wp245_du1/du1.rs"]
mod du1;

/// WP-245 (DU-1): the variant probes, landed as permanent tests.
#[path = "wp245_du1/cases.rs"]
mod wp245_du1;

#[path = "wp321_operator_ties/cases.rs"]
mod wp321_operator_ties;

#[path = "wp346_review/cases.rs"]
mod wp346_review;

#[path = "wp406_paired_routes/cases.rs"]
mod wp406_paired_routes;

#[path = "wp356_bringers/cases.rs"]
mod wp356_bringers;

#[path = "wp323_member_declarators/cases.rs"]
mod wp323_member_declarators;

#[path = "wp329_split_segments/cases.rs"]
mod wp329_split_segments;

/// WP-305 (U1): the fold-level `using namespace` decision and its fallbacks.
#[path = "wp305_u1/cases.rs"]
mod wp305_u1;

/// WP-306: LLVM reductions checking Kiln's written lookup routes.
#[path = "wp306_routes/cases.rs"]
mod wp306_routes;

/// WP-254 fix round 2 (design 254r): the binding rule and the one derivation of `kept`.
#[path = "wp254_own_g/cases.rs"]
mod wp254_own_g;

/// WP-358: a lambda a kept declaration's text holds, its closure at namespace scope.
#[path = "wp358_lambda_owner/cases.rs"]
mod wp358_lambda_owner;

/// WP-254 FR1 (MF2 / M9): a qualified TU-scope definition written directly in a `--rebuilt`
/// file (no enclosing `--from` opening: the binding is the qualifier tokens, design 254r
/// B-qual, `Bindings::qualifier_tokens`) stays as `S1gGenerated` and verifies cleanly under
/// `clang++-19` + `slip verify`.
#[test]
fn own_g_rebuilt_qualified_definition_at_tu_scope_stays_s1g() {
    let files = [
        ("api.h", "#pragma once\nnamespace legacy { int q(); int other(); }\n"),
        ("gen/q.inc", "int legacy::q() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/q.inc\"\n\
             namespace legacy { int other() { return 2; } }\n\
             int main() { return $(legacy::q|legacy::q)() + $(legacy::other|legacy::other)(); }\n",
        ),
    ];
    let r = run("own_g_qualdef", &files, &one("a.cpp"), "");
    assert_eq!(r.reasons("legacy::q()"), vec![StayReason::S1gGenerated], "{}", r.summary());
    assert!(!r.stays("legacy::other()"), "{}", r.summary());
}

/// WP-254 FR1 (SF1): `using ::other::o;` (`Using` + `UsingShadow`), `using namespace ::other;`
/// (`UsingDirective`), and `static_assert(...)` (`StaticAssert`) inside a `--rebuilt` root
/// opening all share `Keys::keepable_unit_key` with verify R7.3 and verify cleanly under
/// `clang++-19` + `slip verify`.
#[test]
fn own_g_rebuilt_root_using_decl_directive_static_assert_verify() {
    let files = [
        ("dep/other.h", "#pragma once\nnamespace other { inline int o() { return 0; } }\n"),
        (
            "gen/k.h",
            "#pragma once\n#include \"dep/other.h\"\n\
             namespace legacy {\n\
             using ::other::o;\n\
             using namespace ::other;\n\
             static_assert(sizeof(int) > 0);\n\
             }\n",
        ),
        (
            "a.cpp",
            "#include \"gen/k.h\"\n\
             namespace legacy { int mv() { return 5; } }\n\
             int main() { return $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = run("own_g_sf1_udir_sa", &files, &one("a.cpp"), "");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert!(
        r.out.stay_set.kept.len() >= 4,
        "Using, UsingShadow, UsingDirective, and StaticAssert must all be exported in kept: {}",
        r.summary()
    );
}

/// WP-254 FR1 (SF1): all 17 constructs inside a `--rebuilt` root opening (`gen/sink.h`) stay
/// as `S1g`, leave `legacy::mv` free to move, and verify cleanly under `clang++-19` +
/// `slip verify` with zero `left` and zero `kept unfit`.
#[test]
fn own_g_rebuilt_root_kitchen_sink_verify() {
    let files = [
        ("dep/other.h", "#pragma once\nnamespace other { inline int o() { return 0; } }\n"),
        (
            "gen/sink.h",
            "#pragma once\n#include \"dep/other.h\"\n\
             namespace legacy {\n\
             int kf();\n\
             struct KS { int m(); friend int kfriend(KS) { return 0; } };\n\
             template <class T> struct KT;\n\
             template <class T> int ktf(T) { return 0; }\n\
             template <class T> constexpr int kv = 1;\n\
             template <class T> concept KC = true;\n\
             enum class KE { a };\n\
             typedef int KTd;\n\
             using KU = int;\n\
             namespace kalias = ::other;\n\
             using ::other::o;\n\
             using namespace ::other;\n\
             inline namespace kin { inline int kinf() { return 0; } }\n\
             namespace { inline int kanon() { return 0; } }\n\
             extern \"C++\" { int kcpp(); }\n\
             static_assert(sizeof(int) > 0);\n\
             template <> int ktf<char>(char);\n\
             template <class T> KT(T) -> KT<T>;\n\
             }\n",
        ),
        (
            "a.cpp",
            "#include \"gen/sink.h\"\n\
             namespace legacy { int kf() { return 1; } template <class T> struct KT { KT(T) {} T t; };\n\
             int KS::m() { return 2; } int kcpp() { return 3; } template <> int ktf<char>(char) { return 4; }\n\
             int mv() { return 5; } }\n\
             int main() { return $(legacy::kf|legacy::kf)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = run("own_g_sf1_sink", &files, &one("a.cpp"), "");
    assert!(r.stays("legacy::kf()"), "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

use common::case_scratch;

// ---------------------------------------------------------------------------
// WP-249 (195-K K2): the requalifier's claims, judged by clang and verify (J0).
// Each case converges by the fold and is planned by the engine (`engine_oracle`);
// these read the engine's image.

/// The engine's run of a converged case.
fn engine(done: &Done) -> &EngineRun {
    done.engine.as_ref().unwrap_or_else(|| panic!("the engine did not run:\n{}", done.summary()))
}

/// The engine's image of `rel`.
fn engine_text(done: &Done, rel: &str) -> String {
    std::fs::read_to_string(engine(done).dir.join(rel)).unwrap()
}

/// Links `mains` of the image in `dir` and runs it: its exit status, or `None` when it
/// does not compile.
fn exit_of(dir: &Path, mains: &[&str]) -> Option<i32> {
    let exe = dir.join("zz_rq.out");
    let o = oracle::oracle()
        .link()
        .args(["-std=c++20", "-Wno-everything"])
        .arg(format!("-I{}", dir.display()))
        .arg(format!("-I{}/dep", dir.display()))
        .args(mains.iter().map(|m| dir.join(m)))
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("run clang++");
    if !o.status.success() {
        return None;
    }
    proc::built(&exe).status().ok().and_then(|s| s.code())
}

/// A K2 case of one or more observers (no extra words), converged with no policy.
fn rq_case(tag: &str, files: &[(&str, &str)], mains: &[&str]) -> Done {
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    converge(tag, files, &obs, "")
}

/// The engine image of `done` exits as its pre image does.
fn rq_same_exit(tag: &str, done: &Done, mains: &[&str]) -> Option<i32> {
    let e = engine(done);
    let (pre, post) = case_exits(done, mains);
    assert!(pre.is_some(), "{tag}: the pre image does not build");
    assert_eq!(
        post,
        pre,
        "{tag}: the engine image exits {post:?}, the pre image {pre:?}:\n{}\n{}",
        e.refusals.join("\n"),
        done.fx.sources.iter().fold(String::new(), |mut out, (r, _, _)| {
            let _ = write!(out, "--- {r}\n{}", engine_text(done, r));
            out
        })
    );
    post
}

/// 195-K c1 (F1 of WP-234's review): a C function a dependency declares in the old root,
/// called unqualified from moved code, where a global C++ overload would win once the
/// call sits in `acme`. P0 proposes `Spell` (the found declaration stays): rung 3
/// writes `::legacy::cf` (`c1_post_requal.cpp`); a kept row would exit 2
/// (`c1_post_kept.cpp`).
#[test]
fn rq_c1_clinkage_respelled_rooted() {
    // The probe's shape: the dependency's declaration in the old root holds `g`
    // (WP-234), so nothing moves and the image is the pre image.
    let dep_files = [
        ("dep/c.h", "namespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\n"),
        (
            "m.cpp",
            "#include \"c.h\"\nint cf(long) { return 2; }\n\
             namespace legacy { int g() { return cf(1); } }\n\
             int main() { return legacy::g(); }\n",
        ),
    ];
    let done = rq_case("rq_c1_dep", &dep_files, &["m.cpp"]);
    assert!(done.stays("legacy::g"), "{}", done.summary());
    if engine(&done).accepted {
        assert_eq!(rq_same_exit("rq_c1_dep", &done, &["m.cpp"]), Some(0));
    }
    // The C function stays by policy (owned, no hold): `g` moves and `cf(1)` is
    // spelled `::legacy::cf` (rung 3).
    let files = [
        ("c.h", "namespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\n"),
        (
            "m.cpp",
            "#include \"c.h\"\nint cf(long) { return 2; }\n\
             namespace legacy { int g() { return cf(1); } }\n\
             int main() { return legacy::g(); }\n",
        ),
    ];
    let done = converge("rq_c1", &files, &one("m.cpp"), "stay legacy::cf\n");
    assert!(!done.stays("legacy::g"), "{}", done.summary());
    assert!(engine(&done).accepted, "{:?}", engine(&done).refusals);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("return ::legacy::cf(1);"), "{m}");
    assert_eq!(rq_same_exit("rq_c1", &done, &["m.cpp"]), Some(0));
}

/// 195-K c1b: a C function has a declaration in a dependency and an owned
/// unqualified redeclaration in a moving opening. Kiln WP-4215 records the
/// redeclaration and WP-4731 certifies that its spelling is kept. Verify
/// checks the kept definition alongside the respelled call.
#[test]
fn rq_c1b_clinkage_unqualified_redecl_kept() {
    let files = [
        ("dep/c.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
        (
            "m.cpp",
            "#include \"c.h\"\n\
             namespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\n\
             int cf(long) { return 2; }\n\
             namespace legacy { int g() { return cf(1); } }\n\
             int main() { return legacy::g(); }\n",
        ),
    ];
    let done = rq_case("rq_c1b", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    assert!(e.refusals.is_empty(), "{:?}", e.refusals);
    assert_eq!(e.pin_none, 0, "{}", done.summary());
    let m = engine_text(&done, "m.cpp");
    assert!(
        m.contains("namespace acme { extern \"C\" { inline int cf(int) { return 0; } } }"),
        "{m}"
    );
    assert!(m.contains("return ::acme::cf(1);"), "{m}");
    assert_eq!(rq_same_exit("rq_c1b", &done, &["m.cpp"]), Some(0));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{m}");
    }
}

/// The verify target's outcome for `done` is exactly the rejection of a
/// C-linkage stayer `name` (`c_linkage_stayer`, `spec/verify.md` §2.3): `kept
/// unfit` (and `kept unheld`) of that key, every observer verified, nothing
/// else. A C-linkage entity a declaration of which stays is kept by the plan,
/// and verify cannot yet say where its declarations lie, so it never accepts
/// such a run, right or wrong.
fn only_c_linkage_stayer(done: &Done, name: &str) -> Result<(), String> {
    let e = engine(done);
    let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| o);
    let Some(verify_cli::Outcome::Rejected(r)) = outcome else {
        return Err(format!("not a rejection: {outcome:?}"));
    };
    let kept = |line: &str, how: &str| {
        line.strip_prefix(how).and_then(|l| l.split_once(' ')).is_some_and(|(_, n)| n == name)
    };
    let ok = r.lines.iter().all(|l| {
        kept(l, "kept unfit ")
            || kept(l, "kept unheld ")
            || l == "verdict not_verified"
            || l.strip_prefix("observers verified=").is_some_and(|n| n.parse::<u64>().is_ok())
    });
    if ok && r.lines.iter().any(|l| kept(l, "kept unfit ")) { Ok(()) } else { Err(r.text.clone()) }
}

/// WP-252 (`spec/migrate.md` §11.5; Kiln WP-5408): the wp406 C-linkage case
/// with `legacy::c_var` declared only in a dependency, so the file's own
/// `legacy` opening moves whole. The directive retarget asks the global
/// unqualified definition again; a rooted declarator-id (`int
/// ::legacy::c_var = 1;`) would drop the global binding `::c_var`. Kiln's
/// in-place query does not certify a path for it, and the plan's projection
/// with its certified retarget gives the keep-as-written verdict, so the
/// definition keeps its bytes with no edit and the image keeps the program.
/// The only namespace declaration is in the read-only dependency, so the plan
/// takes no C-linkage stayer (unlike the wp406 case, whose own opening keeps
/// one) and verify accepts the image.
#[test]
fn wp252_c_linkage_definition_outside_the_moving_opening_is_kept() {
    let main = r#"#include "dep/dep.h"
namespace legacy {
struct M {
  unsigned long long v;
};
namespace literals {
constexpr M operator""_m(unsigned long long v) { return {v}; }
}
}
using namespace legacy::literals;
static_assert((5_m).v == 5);
inline int k() { return legacy::c_var; }
extern "C" { int c_var = 1; }
int main() { return k() - 1; }
"#;
    let dep = "#pragma once\nnamespace legacy {\nextern \"C\" { extern int c_var; }\n}\n";
    let tag = "wp252_c_linkage_in_place";
    let done = converge(tag, &[("a.cpp", main), ("dep/dep.h", dep)], &one("a.cpp"), "");
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: {:?}\n{}", e.refusals, done.summary());
    assert!(e.refusals.is_empty(), "{tag}: {:?}", e.refusals);
    assert_eq!(e.pin_none, 0, "{tag}: {}", done.summary());
    let m = engine_text(&done, "a.cpp");
    assert!(m.contains("using namespace acme::literals;"), "{tag}:\n{m}");
    assert!(m.contains("\nextern \"C\" { int c_var = 1; }\n"), "{tag}:\n{m}");
    let (pre, post) = case_exits(&done, &["a.cpp"]);
    assert!(pre.is_some() && post == pre, "{tag}: exits {pre:?} -> {post:?}\n{m}");
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{tag}:\n{m}");
    }
}

/// `spec/migrate.md` §11.3 (WP-249 fix round 4; re-check 3 probe
/// `zz249r3_e_unq_redecl_nested`): an unqualified redeclaration (a `redecl` row, class
/// D) whose prior declaration moves with it is kept. The image renames the root
/// openings and leaves `int f()` unqualified; clang and verify accept it, exit 0 → 0.
#[test]
fn rq_unqualified_redecl_with_its_declaration_kept() {
    let files = [(
        "m.cpp",
        "namespace legacy { namespace sub { int f(); } }\n\
         namespace legacy { namespace sub { int f() { return 1; } } }\n\
         int main() { return legacy::sub::f() - 1; }\n",
    )];
    let done = rq_case("rq_unq_redecl_kept", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted && e.refusals.is_empty(), "{:?}", e.refusals);
    let m = engine_text(&done, "m.cpp");
    let want = "namespace acme { namespace sub { int f(); } }\n\
                namespace acme { namespace sub { int f() { return 1; } } }\n\
                int main() { return acme::sub::f() - 1; }\n";
    assert_eq!(m, want, "the redeclaration is kept unqualified");
    assert!(e.clang_ok, "clang rejects the image:\n{m}");
    if verify_target() {
        assert_eq!(e.verified, Some(true), "verify does not accept the image:\n{m}");
    }
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
}

/// 195-K q1: a rooted qualifier fixes where lookup happens, not who wins there. The
/// resident `acme::f(Q, int)` beats the mover's `f(Q, long)` once both are in `acme`:
/// the engine's rung-1 image compiles and changes `u`; `slip verify` must reject it (J0:
/// the judge is downstream), and clang's `static_assert` does.
#[test]
fn rq_q1_resident_overload_is_rejected_by_verify() {
    let files = [
        (
            "dep/r.h",
            "namespace other { struct Q {}; }\nnamespace acme { constexpr int f(other::Q, int) { return 9; } }\n",
        ),
        (
            "m.cpp",
            "#include \"r.h\"\n\
             namespace legacy { constexpr int f(other::Q, long) { return 2; } }\n\
             constexpr int u = legacy::f(other::Q{}, 1);\n\
             static_assert(u == 2);\nint main() {}\n",
        ),
    ];
    let done = rq_case("rq_q1", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("u = acme::f(other::Q{}, 1)"), "{m}");
    assert!(!e.clang_ok, "the image keeps u == 2 only if the resident lost:\n{m}");
    assert_ne!(e.verified, Some(true));
}

/// 195-K j1: the image judged is the image emitted. The alias target
/// `legacy::x` is a name with no anchor (195-Ka §3.1): its retarget is the fold's
/// U1/U3 decision (WP-245), not K2's, so under K2 it is left as written and the
/// use through it is spelled by its anchor `T` (rung 3). The emitted image is
/// ill-formed (`legacy` no longer names a namespace) and clang, the J0 judge,
/// rejects it: never a silent change.
#[test]
fn rq_j1_alias_retarget_then_use() {
    let files = [(
        "m.cpp",
        "namespace legacy { namespace x { struct T { static constexpr int v = 1; }; } }\n\
             namespace L = legacy::x;\n\
             static_assert(L::T::v == 1);\nint main() { return L::T::v - 1; }\n",
    )];
    let done = rq_case("rq_j1", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("namespace L = legacy::x;"), "{m}");
    assert!(m.contains("static_assert(::acme::x::T::v == 1);"), "{m}");
    assert!(!e.clang_ok, "{m}");
    assert_ne!(e.verified, Some(true));
}

/// 195-K ip1: the opening is renamed where it stands (in place), so a resident before
/// and a resident after the mover keep their order; the qualified call keeps finding
/// `f(long)` declared before it.
#[test]
fn rq_ip1_resident_before_and_after() {
    let files = [
        ("dep/a.h", "namespace acme { constexpr int f(long) { return 2; } }\n"),
        ("dep/b.h", "namespace acme { constexpr int f(int) { return 1; } }\n"),
        (
            "m.cpp",
            "#include \"a.h\"\n\
             namespace legacy { constexpr int k() { return acme::f(1); } }\n\
             #include \"b.h\"\n\
             static_assert(legacy::k() == 2);\nint main() { return legacy::k() - 2; }\n",
        ),
    ];
    let done = rq_case("rq_ip1", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    assert!(e.clang_ok, "{}", engine_text(&done, "m.cpp"));
    assert_eq!(rq_same_exit("rq_ip1", &done, &["m.cpp"]), Some(0));
}

/// RQ-5 / 195-K §2.5: a class T row (an elaborated tag that declares) is never qualified;
/// P0's edit there is refused `tag_declares`.
#[test]
fn rq_tag_declares_never_qualified() {
    let files = [(
        "m.cpp",
        "namespace legacy { struct S; int f(struct S *p) { return p ? 1 : 0; } }\n\
         struct S {};\nint main() { return legacy::f(nullptr); }\n",
    )];
    let done = rq_case("rq_tag", &files, &["m.cpp"]);
    let e = engine(&done);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("struct S *p"), "{m}");
    assert!(!m.contains("struct ::"), "{m}");
    if e.accepted {
        assert_eq!(rq_same_exit("rq_tag", &done, &["m.cpp"]), Some(0));
    }
}

/// A qualified declarator at file scope (`int legacy::x = 1;`) is a class D name with a
/// leader: rung 1 rewrites its root as written.
#[test]
fn rq_qualified_declarator_at_file_scope() {
    let files = [(
        "m.cpp",
        "namespace legacy { extern int x; int f(); }\nint legacy::x = 3;\n\
         int legacy::f() { return x - 3; }\nint main() { return legacy::f(); }\n",
    )];
    let done = rq_case("rq_qdecl", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("int acme::x = 3;"), "{m}");
    assert!(m.contains("int acme::f()"), "{m}");
    assert_eq!(rq_same_exit("rq_qdecl", &done, &["m.cpp"]), Some(0));
}

/// Two views (memory: the new root is already used by dependencies, the old root
/// stays for some): moved code names a dependency's `legacy` type unqualified.
#[test]
fn rq_two_view_dep_type_from_moved_code() {
    let files = [
        (
            "dep/d.h",
            "namespace legacy { struct D { int v = 4; }; }\nnamespace acme { struct D { int v = 9; }; }\n",
        ),
        (
            "m.cpp",
            "#include \"d.h\"\nnamespace legacy { int g() { D d; return d.v - 4; } }\n\
             int main() { return legacy::g(); }\n",
        ),
    ];
    let done = rq_case("rq_tv_dep", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("::legacy::D d;"), "{m}");
    assert_eq!(rq_same_exit("rq_tv_dep", &done, &["m.cpp"]), Some(0));
}

/// Two views: staying code (a policy stay) names a mover unqualified; the mover is
/// requalified into `acme`.
#[test]
fn rq_two_view_mover_from_staying_code() {
    let files = [(
        "m.cpp",
        "namespace legacy { int mv() { return 5; } }\n\
         namespace legacy { int st() { return mv() - 5; } }\n\
         int main() { return legacy::st(); }\n",
    )];
    let done = converge("rq_tv_mover", &files, &one("m.cpp"), "stay legacy::st\n");
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("return ::acme::mv() - 5;"), "{m}");
    assert!(m.contains("return legacy::st();"), "{m}");
    assert_eq!(rq_same_exit("rq_tv_mover", &done, &["m.cpp"]), Some(0));
}

/// Two views: a `detail` namespace on both sides (the dependency's `legacy::detail` stays,
/// the owned `legacy::detail` moves); each use resolves to the same declaration after.
#[test]
fn rq_two_view_detail_on_both_sides() {
    let files = [
        ("dep/d.h", "namespace legacy { namespace detail { inline int dep() { return 3; } } }\n"),
        (
            "m.cpp",
            "#include \"d.h\"\n\
             namespace legacy { namespace detail { inline int own() { return 4; } } }\n\
             namespace legacy { int g() { return detail::dep() + detail::own() - 7; } }\n\
             int main() { return legacy::g(); }\n",
        ),
    ];
    let done = rq_case("rq_tv_detail", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let m = engine_text(&done, "m.cpp");
    assert!(m.contains("legacy::detail::dep()"), "{m}");
    assert_eq!(rq_same_exit("rq_tv_detail", &done, &["m.cpp"]), Some(0));
}

/// Every probe of design 195-K (`docs/design/notes/195k-cxx/`) keeps the clang 19
/// status its `RESULTS.txt` records (`compiles, exit N`, or the first error).
#[test]
fn rq_195k_cxx_probes_keep_their_clang_status() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/design/notes/195k-cxx");
    let results = std::fs::read_to_string(dir.join("RESULTS.txt")).unwrap();
    let work = case_scratch::Scratch::from_root(common::work_root, "rq_195k_cxx").unwrap();
    let mut n = 0;
    for line in results.lines() {
        let (file, want) = line.split_once(": ").unwrap();
        let exe = work.join("a.out");
        let o = oracle::oracle()
            .link()
            .args(["-std=c++20", "-w"])
            .arg(dir.join(file))
            .arg("-o")
            .arg(&exe)
            .output()
            .expect("run clang++");
        let got = if o.status.success() {
            let code = proc::built(&exe).status().unwrap().code().unwrap();
            format!("compiles, exit {code}")
        } else {
            let err = String::from_utf8_lossy(&o.stderr);
            let first = err.lines().find(|l| l.contains("error:")).unwrap_or_default().to_owned();
            format!("ERROR: error: {}", first.split_once("error: ").map_or("", |(_, m)| m))
        };
        let want_head = want.split(" [").next().unwrap();
        assert_eq!(got, want_head, "{file}");
        n += 1;
    }
    assert_eq!(n, 19, "every probe has a line");
}

/// 195-K ip2: a renamed opening with directives between its members: nothing is cut,
/// nothing pasted; the engine's image behaves as the pre image.
#[test]
fn rq_ip2_directives_in_renamed_opening() {
    // `#include <stddef.h>` of the probe declares Kiln's resource headers' types in
    // the root, which the fold refuses unlisted (`unlisted_declaring_file`): an owned
    // header stands in for it.
    let m = "namespace legacy {\n#define LEGACY_HELPER(x) ((x) + 1)\n#ifdef NDEBUG\nconstexpr int mode() { return 0; }\n#else\nconstexpr int mode() { return 1; }\n#endif\n#include \"size.h\"\nconstexpr size_t n() { return LEGACY_HELPER(mode()); }\n#undef LEGACY_HELPER\n}\nstatic_assert(legacy::n() == 2);\nint main() { return legacy::n() - 2; }\n";
    let files = [("size.h", "typedef unsigned long size_t;\n"), ("m.cpp", m)];
    let done = rq_case("rq_ip2", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let t = engine_text(&done, "m.cpp");
    assert!(t.starts_with("namespace acme {\n#define"), "{t}");
    assert!(t.contains("static_assert(acme::n() == 2);"), "{t}");
    assert_eq!(rq_same_exit("rq_ip2", &done, &["m.cpp"]), Some(0));
}

/// 195-K ol1: an out-of-line member definition is lexically a member of the opening it
/// is written in; both openings move together, and its unqualified `v` keeps.
#[test]
fn rq_ol1_out_of_line_members_move_together() {
    let files = [
        ("c.h", "#pragma once\nnamespace legacy { struct C { int m() const; static int v; }; }\n"),
        (
            "m.cpp",
            "#include \"c.h\"\nnamespace legacy { int C::m() const { return v; } int C::v = 4; }\n\
             int main() { return legacy::C{}.m() - 4; }\n",
        ),
    ];
    let done = rq_case("rq_ol1", &files, &["m.cpp"]);
    let e = engine(&done);
    assert!(e.accepted, "{:?}", e.refusals);
    let t = engine_text(&done, "m.cpp");
    assert!(t.contains("return v;"), "{t}");
    assert_eq!(rq_same_exit("rq_ol1", &done, &["m.cpp"]), Some(0));
}

/// WP-249 FR1 (review SF-3, main's `d04`): `h2`'s definition renamed into `acme`
/// beside the mover `mv`, away from its staying declaration in the rebuilt `gen/x.h`
/// (the image main's pipeline wrote before RQ-1 failed it closed). It compiles, so a
/// compile-only oracle passed it; it does not link (`undefined reference to
/// legacy::h2()`), and `slip verify` does not accept it. The plan itself now fails
/// closed (`wp254_own_g::own_g_rebuilt_file_opening_named_by_*_macro_stays_s1g`,
/// `h_violation`); the refusal with pins is K6a's (WP-194 FR6).
#[test]
fn rq_d04_definition_renamed_from_its_staying_declaration_does_not_link() {
    let tag = "rq_d04_link";
    let files: &[(&str, &str)] = &[
        ("n.h", "#pragma once\n#define LNAME legacy\n"),
        ("gen/x.h", "#pragma once\n#include \"n.h\"\nnamespace LNAME { int h2(); }\n"),
        (
            "a.cpp",
            "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\nint main() { return legacy::h2() + legacy::mv(); }\n",
        ),
    ];
    let post_a = "#include \"gen/x.h\"\nnamespace acme { int h2() { return 1; } int mv() { return 2; } }\nint main() { return legacy::h2() + acme::mv(); }\n";
    let done = converge(tag, files, &one("a.cpp"), "");
    let root = done.fx.tree.root().to_path_buf();
    let (pre, post) = (root.join("zz_d04pre"), root.join("zz_d04post"));
    for (rel, text) in files {
        for (d, t) in [(&pre, *text), (&post, if *rel == "a.cpp" { post_a } else { *text })] {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), t).unwrap();
        }
    }
    let cc = oracle::oracle();
    assert!(clang(cc, &post, "a.cpp", &[]).0, "{tag}: the image compiles");
    // The oracle's own verdict (`engine_oracle` counts it as clang rejecting the
    // image), and the pre image's.
    let observers = vec![("a.cpp".to_owned(), Vec::new())];
    let pre_image = PreImage::new(&pre, files.iter().map(|(r, t)| (*r, t.as_bytes())), &observers);
    let none = OraclePolicy::default();
    assert_eq!(
        link_verdict(cc, &pre, &pre_image, &root.join("zz_d04pre_v"), &observers, LA, &none),
        Link::Linked
    );
    match link_verdict(cc, &post, &pre_image, &root.join("zz_d04_v"), &observers, LA, &none) {
        Link::Rejected(diag) => assert!(diag.contains("legacy::h2()"), "{tag}: {diag}"),
        other => panic!("{tag}: the oracle's link verdict is {other:?}"),
    }
    if !verify_target() {
        return;
    }
    let kept = stayer_unit_ids(&done.out.stay_set, &root, &pre);
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..])];
    let img = verify_cli::Image {
        pre: &pre,
        post: &post,
        observers: &obs,
        declared: "relocate legacy => :: acme\n",
        kept_keys: &kept,
        stays: &[],
        std: "c++20",
    };
    let got = verify_cli::try_verify(&verify_cli::slip_bin(), &root.join("zz_d04verify"), &img);
    assert!(
        !matches!(got, Ok(verify_cli::Outcome::Verified)),
        "{tag}: verify accepts an image that does not link: {got:?}"
    );
}

/// A fresh directory `name` under the test root, for a test's hand-made images.
fn test_root(name: &str) -> case_scratch::Scratch {
    case_scratch::Scratch::from_root(common::work_root, name).unwrap()
}

/// WP-249 FR2 (CI cost): the marks' check reuses the engine's compile, exit and
/// verify verdicts only for the engine's very image ([`reusable`]): one byte of
/// one file, one observer's word or the standard differing, it runs its own.
#[test]
fn render_reuse_needs_the_same_bytes() {
    let tag = "reuse_key";
    let files: &[(&str, &str)] = &[(
        "m.cpp",
        "namespace legacy { inline int f() { return 1; } }\nint main() { return $(legacy::f)() - 1; }\n",
    )];
    let obs = one("m.cpp");
    let done = converge(tag, files, &obs, "");
    let image: Vec<(String, Vec<u8>)> = done
        .fx
        .sources
        .iter()
        .map(|(rel, pre, marks)| (rel.clone(), render(&done, rel, pre, marks).into_bytes()))
        .collect();
    assert!(reusable(&done, &image, &obs, "c++20").is_some(), "{tag}: {}", done.summary());
    let mut other = image.clone();
    let at = other[0].1.iter().position(|&c| c == b'1').unwrap();
    other[0].1[at] = b'2';
    assert!(reusable(&done, &other, &obs, "c++20").is_none(), "{tag}: one byte differs");
    let words: &[&str] = &["-DX"];
    assert!(reusable(&done, &image, &[("m.cpp", words)], "c++20").is_none(), "{tag}: words");
    assert!(reusable(&done, &image, &obs, "c++23").is_none(), "{tag}: standard");
    // N3 (re-check 2): the policy half of the key: another policy's lines are not
    // the engine's verify input, so its outcome is not reused.
    let same = reusable(&done, &image, &obs, "c++20");
    assert!(reused_outcome(same, "stay legacy::f\n").is_none(), "{tag}: policy");
    if verify_target() {
        assert!(reused_outcome(same, "").is_some(), "{tag}: the engine's own policy");
    }
    check_images(tag, &done, &obs, "");
}

/// WP-249 FR2, N2 (re-check 1's `zz249r1s_alias_f_stays`, `zz249r1s_dir_v1f_stays`):
/// two known conservative rejections. With `legacy::v1::f` staying in an inline
/// namespace whose opening is split, the engine's image is correct (clang
/// accepts it, it exits as the pre image), and `slip verify` rejects it: it fails
/// closed. Pinned so that the flip is seen when verify accepts them.
///
/// The cause verify gives, for both: a namespace-nominating declaration whose
/// nominee the move splits. The image keeps `namespace L = legacy;` (alias) and
/// `using namespace legacy;` (directive) on the staying part, since `L::f` and
/// `f(1)` must still find the staying `legacy::v1::f`, and respells the moved
/// uses (`::acme::k()`, `::acme::f('c')`); every use resolves as before. Verify
/// judges the declaration itself against the rule, expecting it to nominate the
/// part the rule moves: `finding changed 1 L` (alias) and `finding added 1
/// <using_directive legacy (the part the rule moves)>` / `finding removed 1
/// <using_directive legacy>` (directive). No Kiln record is missing: Kiln
/// resolves every use; the rule for such a declaration is verify's own.
///
/// WP-305 (U1) flips the directive: it reaches a mover (`f(char)`) and a stayer
/// (`v1::f`), so it is paired (`using namespace legacy;` and `using namespace
/// ::acme;`), every use is `keep`, and verify accepts. The alias stays pinned.
#[test]
fn rq_n2_verify_rejects_correct_split_inline_images() {
    let alias = "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nnamespace legacy { inline int k() { return 2; } }\nnamespace V = legacy::v1;\nnamespace L = legacy;\ninline int u() { return V::f() + L::f() + L::k(); }\nint main() { return u() - 4; }\n";
    let dir = "inline int f(long) { return 9; }\nnamespace legacy { inline namespace v1 { inline int f(int) { return 1; } } }\nnamespace legacy { inline int f(char) { return 5; } }\nusing namespace legacy;\ninline int u() { return f(1) + f('c'); }\nint main() { return u() - 6; }\n";
    let alias_lines: &[&str] =
        &["finding changed 1 L", "observers mismatch=1", "verdict not_verified"];
    for (tag, src, lines) in
        [("rq_n2_alias_f_stays", alias, Some(alias_lines)), ("rq_n2_dir_v1f_stays", dir, None)]
    {
        let done = converge(tag, &[("m.cpp", src)], &one("m.cpp"), "stay legacy::v1::f\n");
        let e = engine(&done);
        let (pre, post) = case_exits(&done, &["m.cpp"]);
        assert!(e.accepted && e.clang_ok, "{tag}: {:?}\n{}", e.refusals, done.summary());
        assert_eq!((pre, post), (Some(0), Some(0)), "{tag}: the image is correct");
        if !verify_target() {
            continue;
        }
        let outcome = e.shared.as_ref().and_then(|sh| sh.outcome.as_ref()).map(|(o, _)| o);
        match (outcome, lines) {
            (Some(verify_cli::Outcome::Rejected(r)), Some(lines)) => {
                assert_eq!(r.lines, lines, "{tag}: {}", r.text);
            }
            (Some(verify_cli::Outcome::Verified), None) => {
                let post = post_of(&done, "m.cpp");
                assert!(
                    post.contains("using namespace legacy; using namespace ::acme;\n"),
                    "{tag}: {post}"
                );
            }
            (other, _) => {
                panic!("{tag}: verify's outcome changed (remove the pin if it accepts): {other:?}")
            }
        }
    }
}

/// The rule of the link oracle's hand-made images: `legacy` → `acme`.
const LA: (&str, &str) = ("legacy", "acme");

/// One hand-made image pair for [`link_verdict`]: its tag, the pre image's files,
/// the post image's files that differ, and the observers (each a `main`).
type LinkPair<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [(&'a str, &'a str)], &'a [&'a str]);

/// Writes `pre` and `pre` overlaid by `post` under `root/<tag>_pre` and
/// `root/<tag>_post`. Returns the two directories.
fn link_pair_dirs(root: &Path, &(tag, pre, post, _): &LinkPair<'_>) -> (PathBuf, PathBuf) {
    let (pd, qd) = (root.join(format!("{tag}_pre")), root.join(format!("{tag}_post")));
    for (d, files) in [(&pd, pre), (&qd, pre), (&qd, post)] {
        for (rel, text) in files {
            std::fs::create_dir_all(d.join(rel).parent().unwrap()).unwrap();
            std::fs::write(d.join(rel), text).unwrap();
        }
    }
    (pd, qd)
}

/// [`link_verdict`] of a pair's post image against its pre image under `policy`'s
/// `stay` lines, and of the pre image against itself (always `Linked`); with both
/// exit statuses (`None` without a `main`), for the record. Both images must
/// compile: their objects are the compile check (WP-249 FR3, SF-2).
fn link_pair_policy(
    root: &Path,
    pair: &LinkPair<'_>,
    policy: &str,
) -> (Link, Option<i32>, Option<i32>) {
    link_pair_with(root, pair, &OraclePolicy::stays(policy))
}

/// [`link_pair_policy`] under the oracle's policy `policy`.
fn link_pair_with(
    root: &Path,
    pair: &LinkPair<'_>,
    policy: &OraclePolicy,
) -> (Link, Option<i32>, Option<i32>) {
    let (tag, pre_files, _, mains) = *pair;
    let (pd, qd) = link_pair_dirs(root, pair);
    let observers: Vec<(String, Vec<String>)> =
        mains.iter().map(|m| ((*m).to_owned(), Vec::new())).collect();
    let cc = oracle::oracle();
    let pre = PreImage::new(&pd, pre_files.iter().map(|(r, t)| (*r, t.as_bytes())), &observers);
    let all: Vec<usize> = (0..observers.len()).collect();
    for (i, (ok, diag)) in
        pre.with(|b, d| b.compiles(cc, d, &observers).to_vec()).iter().enumerate()
    {
        assert!(ok, "{tag}: the pre image of {} does not compile:\n{diag}", mains[i]);
    }
    let objs = root.join(format!("{tag}_v"));
    let _ = std::fs::remove_dir_all(&objs);
    if let Err(diag) = ensure_objects(cc, &qd, &objs, &observers, &all) {
        panic!("{tag}: the post image does not compile:\n{diag}");
    }
    // The pre image against itself, on its own objects (compiled above).
    let own_objs = pre.with(|b, _| b.objs.clone());
    let own = link_verdict(cc, &pd, &pre, &own_objs, &observers, LA, policy);
    assert_eq!(own, Link::Linked, "{tag}: the pre image against itself");
    let got = link_verdict(cc, &qd, &pre, &objs, &observers, LA, policy);
    let has_main = pre_files.iter().any(|(_, t)| t.contains("int main("));
    let (a, b) = if has_main {
        let files = ensure_objects(cc, &qd, &objs, &observers, &all).unwrap();
        (
            pre.with(|b, d| b.exit(cc, d, &observers)),
            program_exit(cc, &files, &objs.join("zz_prog.out")),
        )
    } else {
        (None, None)
    };
    eprintln!("link {tag}: {got:?} exit pre={a:?} post={b:?}");
    (got, a, b)
}

/// [`link_pair_policy`] with no policy.
fn link_pair(root: &Path, pair: &LinkPair<'_>) -> (Link, Option<i32>, Option<i32>) {
    link_pair_policy(root, pair, "")
}

/// WP-249 FR2, SF-1 (re-check 1's `zz_review_249r1_link_oracle`): four wrong images
/// that compile and link, which the FR1 oracle (a strict link, else a count of
/// undefined symbols) accepted. Each is the pre image with one translation unit's
/// `legacy` moved to `acme` and another left reading `legacy`:
/// - `weak_undef`: the definition moves away from a weak declaration, which then
///   resolves to null (exit 0 → 8);
/// - `weak_def`: the strong definition moves, so a weak duplicate wins (0 → 8);
/// - `comdat_split`: an inline function with a static local is defined twice, one
///   copy per name (0 → 255): two counters;
/// - `count_fold`: two undefined names become one and one definition moves away
///   from its use: the undefined count is the same, the symbols are not.
///
/// [`mapped_check`] rejects each (the post image's symbols are not the pre image's
/// mapped); a correct image of each (every translation unit moved) links.
#[test]
fn rq_link_oracle_rejects_wrong_images() {
    let root = test_root("rq_link_oracle");
    let w_h = "#pragma once\nnamespace legacy { __attribute__((weak)) int w(); }\n";
    let weak_undef_m =
        "#include \"w.h\"\nint main() { return (&legacy::w ? legacy::w() : 9) - 1; }\n";
    let weak_undef: &[(&str, &str)] = &[
        ("w.h", w_h),
        ("d.cpp", "#include \"w.h\"\nnamespace legacy { int w() { return 1; } }\n"),
        ("m.cpp", weak_undef_m),
    ];
    let weak_def: &[(&str, &str)] = &[
        ("d.cpp", "namespace legacy { int w() { return 1; } }\n"),
        ("e.cpp", "namespace legacy { __attribute__((weak)) int w() { return 9; } }\n"),
        ("m.cpp", "namespace legacy { int w(); }\nint main() { return legacy::w() - 1; }\n"),
    ];
    let c_h =
        "#pragma once\nnamespace legacy { inline int& c() { static int n = 0; return n; } }\n";
    let comdat: &[(&str, &str)] = &[
        ("c.h", c_h),
        ("b.cpp", "#include \"c.h\"\nint bump() { return ++legacy::c(); }\n"),
        (
            "m.cpp",
            "#include \"c.h\"\nint bump();\nint main() { bump(); return legacy::c() - 1; }\n",
        ),
    ];
    let fold: &[(&str, &str)] = &[
        (
            "m.cpp",
            "namespace acme { int a(); }\nnamespace legacy { int a(); int b(); }\nint use() { return acme::a() + legacy::a() + legacy::b(); }\n",
        ),
        ("d.cpp", "namespace legacy { int b() { return 2; } }\n"),
    ];
    let wrong: &[LinkPair<'_>] = &[
        (
            "weak_undef",
            weak_undef,
            &[("d.cpp", "#include \"w.h\"\nnamespace acme { int w() { return 1; } }\n")],
            &["m.cpp", "d.cpp"],
        ),
        (
            "weak_def",
            weak_def,
            &[("d.cpp", "namespace acme { int w() { return 1; } }\n")],
            &["m.cpp", "d.cpp", "e.cpp"],
        ),
        (
            "comdat_split",
            comdat,
            &[(
                "b.cpp",
                "namespace acme { inline int& c() { static int n = 0; return n; } }\nint bump() { return ++acme::c(); }\n",
            )],
            &["m.cpp", "b.cpp"],
        ),
        (
            "count_fold",
            fold,
            &[
                (
                    "m.cpp",
                    "namespace acme { int a(); }\nnamespace legacy { int b(); }\nint use() { return acme::a() + acme::a() + legacy::b(); }\n",
                ),
                ("d.cpp", "namespace acme { int b() { return 2; } }\n"),
            ],
            &["m.cpp", "d.cpp"],
        ),
    ];
    for pair in wrong {
        let (got, ..) = link_pair(&root, pair);
        assert!(matches!(got, Link::Rejected(_)), "{}: a wrong image linked: {got:?}", pair.0);
    }
    // The correct images: every translation unit moved (`count_fold`'s own pre
    // image folds once moved whole, so it has none).
    let all = |files: &[(&str, &str)]| -> Vec<(String, String)> {
        files.iter().map(|(r, t)| ((*r).to_owned(), t.replace("legacy", "acme"))).collect()
    };
    for (tag, files, mains) in [
        ("weak_undef_ok", weak_undef, &["m.cpp", "d.cpp"][..]),
        ("weak_def_ok", weak_def, &["m.cpp", "d.cpp", "e.cpp"][..]),
        ("comdat_split_ok", comdat, &["m.cpp", "b.cpp"][..]),
    ] {
        let post = all(files);
        let post: Vec<(&str, &str)> = post.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
        let (got, a, b) = link_pair(&root, &(tag, files, &post, mains));
        assert_eq!((got, a), (Link::Linked, b), "{tag}: a correct image");
    }
}

/// WP-249 FR2, SF-2 (re-check 1: the `mfe1_*_two_tus` cases were "link not
/// judged"): observers that are separate programs (each defines `u()` and
/// `legacy::w()`, so the pre image does not link as one object) are linked one at
/// a time, each judged by [`mapped_check`]. A wrong image in one of them (its
/// definition moved away from a weak declaration it still calls) is rejected; the
/// correct image (both moved) links.
#[test]
fn rq_link_oracle_separate_programs() {
    let root = test_root("rq_link_oracle_sep");
    let tu = "namespace legacy { __attribute__((weak)) int w(); }\nnamespace legacy { int w() { return 1; } }\nint u() { return (&legacy::w ? legacy::w() : 9) - 1; }\n";
    let moved_def = "namespace legacy { __attribute__((weak)) int w(); }\nnamespace acme { int w() { return 1; } }\nint u() { return (&legacy::w ? legacy::w() : 9) - 1; }\n";
    let pre: &[(&str, &str)] = &[("a.cpp", tu), ("b.cpp", tu)];
    let (got, ..) =
        link_pair(&root, &("sep_wrong", pre, &[("b.cpp", moved_def)], &["a.cpp", "b.cpp"]));
    assert!(matches!(got, Link::Rejected(_)), "a wrong image of one program linked: {got:?}");
    let moved = tu.replace("legacy", "acme");
    let post: &[(&str, &str)] = &[("a.cpp", &moved), ("b.cpp", &moved)];
    let (got, ..) = link_pair(&root, &("sep_ok", pre, post, &["a.cpp", "b.cpp"]));
    assert_eq!(got, Link::Linked, "the correct image");
}

/// A case of [`rq_link_oracle_rebinding_to_an_existing_definition`]: tag, pre image,
/// `m.cpp`'s post text, observers, policy, whether the image is wrong, and the pre
/// and post exits.
type RebindCase<'a> = (
    &'a str,
    &'a [(&'a str, &'a str)],
    &'a str,
    &'a [&'a str],
    &'a str,
    bool,
    (Option<i32>, Option<i32>),
);

/// WP-249 FR3 (re-check 2 SF-1, class "every reference still binds to the same
/// definition"): three wrong images whose reference is moved to another definition
/// that already exists, which FR2's oracle (one symbol set for the whole link, every
/// `legacy::` name mapped, mangled names counted) ended `Linked`; verify rejects each.
/// - `l1_rebind_def`: `stay legacy::d`, a dependency's `acme::d` defined in `n.cpp`,
///   and the moved `use()` calls an unqualified `d()`, now `acme::d` (exit 0 → 1);
/// - `l2_rebind_dep_undef`: a dependency declares `legacy::x` and another `acme::x`,
///   neither defined (the loose link; no `main`, so nothing else judges it), and the
///   moved `use()` calls `acme::x`;
/// - `l3_rebind_undemangled`: `l1` with a requires-clause's lambda in both roots'
///   `rf`, whose clang 19 names `llvm-nm-19` does not demangle (exit 0 → 4).
///
/// Each correct twin (the moved `use()` names `legacy::` explicitly) links and exits
/// as its pre image. The per-object check finds each: the moved reference is an
/// undefined symbol in an object that had none of that name (l1, l3), or a name no
/// pre object defines is not mapped (l2). Two more pairs pin the policy: a moving
/// function whose parameter type stays keeps `legacy::` in its own symbol
/// (`acme::use(legacy::T)`), which is accepted; and the `stay` target `legacy::T`
/// moved with it (`acme::use(acme::T)`, every reference alike) is rejected: a `stay`
/// target's name is never mapped.
#[test]
fn rq_link_oracle_rebinding_to_an_existing_definition() {
    let root = test_root("rq_link_oracle_rebind");
    let n_h = "#pragma once\nnamespace acme { int d(); }\n";
    let n_cpp = "#include \"n.h\"\nnamespace acme { int d() { return 2; } }\n";
    let l1_pre = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } int use() { return d(); } }\nint main() { return legacy::use() - 1; }\n";
    let l1_ok = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return legacy::d(); } }\nint main() { return acme::use() - 1; }\n";
    let l1_bad = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return d(); } }\nint main() { return acme::use() - 1; }\n";
    let l1: &[(&str, &str)] = &[("dep/n.h", n_h), ("n.cpp", n_cpp), ("m.cpp", l1_pre)];
    let old_h = "#pragma once\nnamespace legacy { int x(); }\n";
    let new_h = "#pragma once\nnamespace acme { int x(); }\n";
    let l2_pre =
        "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return x(); } }\n";
    let l2_ok = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return legacy::x(); } }\n";
    let l2_bad =
        "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return x(); } }\n";
    let l2: &[(&str, &str)] = &[("dep/old.h", old_h), ("dep/new.h", new_h), ("m.cpp", l2_pre)];
    let acme_rf = "#pragma once\nnamespace acme { template <class T> requires ([] { return true; }()) int rf(T) { return 7; } }\n";
    let l3_pre = "#include \"acme.h\"\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T) { return 3; } int use() { return rf(1); } }\nint other() { return acme::rf(2L); }\nint main() { return legacy::use() - 3; }\n";
    let l3_ok = "#include \"acme.h\"\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T) { return 3; } }\nnamespace acme { int use() { return legacy::rf(1); } }\nint other() { return acme::rf(2L); }\nint main() { return acme::use() - 3; }\n";
    let l3_bad = "#include \"acme.h\"\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T) { return 3; } }\nnamespace acme { int use() { return rf(1); } }\nint other() { return acme::rf(2L); }\nint main() { return acme::use() - 3; }\n";
    let l3: &[(&str, &str)] = &[("dep/acme.h", acme_rf), ("m.cpp", l3_pre)];
    let p_pre = "namespace legacy { struct T { int v = 1; }; int use(T t) { return t.v; } }\nint main() { return legacy::use({}) - 1; }\n";
    let p_ok = "namespace legacy { struct T { int v = 1; }; }\nnamespace acme { int use(legacy::T t) { return t.v; } }\nint main() { return acme::use({}) - 1; }\n";
    let p_all = p_pre.replace("legacy", "acme");
    let p: &[(&str, &str)] = &[("m.cpp", p_pre)];
    let m_n: &[&str] = &["m.cpp", "n.cpp"];
    let m: &[&str] = &["m.cpp"];
    // (tag, pre, post, mains, policy, wrong, (pre exit, post exit))
    let cases: &[RebindCase<'_>] = &[
        ("l1_rebind_def_bad", l1, l1_bad, m_n, "stay legacy::d\n", true, (Some(0), Some(1))),
        ("l1_rebind_def_ok", l1, l1_ok, m_n, "stay legacy::d\n", false, (Some(0), Some(0))),
        ("l2_rebind_dep_undef_bad", l2, l2_bad, m, "", true, (None, None)),
        ("l2_rebind_dep_undef_ok", l2, l2_ok, m, "", false, (None, None)),
        ("l3_rebind_undemangled_bad", l3, l3_bad, m, "stay legacy::rf\n", true, (Some(0), Some(4))),
        ("l3_rebind_undemangled_ok", l3, l3_ok, m, "stay legacy::rf\n", false, (Some(0), Some(0))),
        ("stay_moved_whole", p, &p_all, m, "stay legacy::T\n", true, (Some(0), Some(0))),
        ("param_type_stays_ok", p, p_ok, m, "stay legacy::T\n", false, (Some(0), Some(0))),
    ];
    let mut bad = Vec::new();
    for &(tag, pre, post, mains, policy, wrong, exits) in cases {
        let (got, a, b) = link_pair_policy(&root, &(tag, pre, &[("m.cpp", post)], mains), policy);
        let judged = if wrong { matches!(got, Link::Rejected(_)) } else { got == Link::Linked };
        if !judged || (a, b) != exits {
            bad.push(format!("{tag}: {got:?} exit pre={a:?} post={b:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// WP-249 FR3 (re-check 2 SF-1): with `-fclang-abi-compat=17` ([`OBJECT_FLAGS`]),
/// `llvm-nm-19 -C` demangles the names of a template constrained by a
/// requires-clause's lambda, so the correct image that moves it, from two
/// translation units, maps one for one and links; FR2 left those names mangled and
/// counted them. A name still left mangled is never mapped ([`mapped_check`]), so an
/// image that renames one fails closed.
#[test]
fn rq_link_oracle_constrained_template_moves_by_name() {
    let root = test_root("rq_link_oracle_constrained");
    let h = "#pragma once\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T) { return 3; } }\n";
    let pre: &[(&str, &str)] = &[
        ("rf.h", h),
        ("a.cpp", "#include \"rf.h\"\nint a() { return legacy::rf(1); }\n"),
        ("m.cpp", "#include \"rf.h\"\nint a();\nint main() { return legacy::rf(2) + a() - 6; }\n"),
    ];
    let post: Vec<(String, String)> =
        pre.iter().map(|(r, t)| ((*r).to_owned(), t.replace("legacy", "acme"))).collect();
    let post: Vec<(&str, &str)> = post.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
    let (got, a, b) = link_pair(&root, &("moved", pre, &post, &["m.cpp", "a.cpp"]));
    assert_eq!((got, a, b), (Link::Linked, Some(0), Some(0)), "the correct image");
    let objs: Vec<PathBuf> =
        ["o0.o", "o1.o"].iter().map(|o| root.join("moved_v").join(o)).collect();
    let names: Vec<String> = nm_objects(&objs).into_iter().flat_map(BTreeMap::into_keys).collect();
    assert!(names.iter().any(|n| n.contains("acme::rf<int>")), "{names:?}");
    assert!(names.iter().all(|n| !n.starts_with("_Z")), "a name left mangled: {names:?}");
    // A name left mangled (none above) is not mapped: renaming it is rejected.
    let syms = |names: &[(&str, char)]| -> Vec<Symbols> {
        vec![names.iter().map(|(n, t)| ((*n).to_owned(), *t)).collect()]
    };
    let mangled = syms(&[("_ZN6legacy2rfIiQclLNS_3$_0EEEEEiT_", 'W'), ("caller()", 'T')]);
    let renamed = syms(&[("_ZN4acme2rfIiQclLNS_3$_0EEEEEiT_", 'W'), ("caller()", 'T')]);
    let none = OraclePolicy::default();
    assert_eq!(mapped_check(&mangled, &mangled, LA, &none), None);
    assert!(mapped_check(&mangled, &renamed, LA, &none).is_some());
}

/// `verify`'s outcome on a hand-made pair written by [`link_pair_policy`] (verify
/// target only; `None` elsewhere): the pre image `root/<tag>_pre` against the post
/// image `root/<tag>_post`, every observer a `main` with no words.
fn pair_verify(
    root: &Path,
    tag: &str,
    mains: &[&str],
    policy: &str,
) -> Option<verify_cli::Outcome> {
    if !verify_target() {
        return None;
    }
    let (pd, qd) = (root.join(format!("{tag}_pre")), root.join(format!("{tag}_post")));
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let stays = policy_stays(policy);
    let img = verify_cli::Image {
        pre: &pd,
        post: &qd,
        observers: &obs,
        declared: "relocate legacy => :: acme\n",
        kept_keys: &[],
        stays: &stays,
        std: "c++20",
    };
    let work = root.join(format!("{tag}_vf"));
    Some(
        verify_cli::try_verify(&verify_cli::slip_bin(), &work, &img)
            .unwrap_or_else(|e| verify_cli::Outcome::Failed(format!("the run failed: {e}"))),
    )
}

/// WP-249 fix round 4 (re-check 3 SF-1): what the link oracle CANNOT see, as named
/// limits. [`mapped_check`] compares each object's symbol table, which lists names,
/// not the references to them nor whose definition a symbol is. Seven wrong images,
/// each with its correct twin, that the oracle ends `Linked` (blind) and `slip
/// verify` rejects (the judge, J0); each twin links and verifies:
/// - `p1_overlap` / `p1n_overlap` (with and without a `main`): re-check 2's `l1`
///   (the moved `use()` calls an unqualified `d()`, now the dependency's `acme::d`)
///   in an object that already calls `acme::d()` elsewhere: its symbol table is the
///   same before and after;
/// - `p6_clinkage_overlap`: `cf(1)` found `legacy`'s `extern "C" cf(int)` and now
///   finds a dependency's `acme::cf(long)`; the object references both elsewhere;
/// - `p2_inline_dep` / `p2n_inline_dep`: a dependency's `inline legacy::h` and
///   `inline acme::h`; the moved `use()` calls `h()`, now `acme::h`. The inline
///   (COMDAT) definition is emitted in the owned object, so it counts as defined
///   there and is mapped;
/// - `p4_type_rebind` / `p4m_type_rebind`: the moved `use(DepT)` now names the
///   dependency's `acme::DepT`: a type has no symbol, and `legacy::` inside a
///   defined name is read as the rule applied.
///
/// The oracle stays what it is (no relocations, no debug information): a wrong image
/// it links here is verify's to reject, as it does. A test that fails because the
/// oracle starts rejecting one of these has closed a named limit: say so in the WP.
#[test]
#[allow(
    clippy::similar_names,
    reason = "each shape's pre, ok and bad images, and its `n`/`m` twin"
)]
fn rq_link_oracle_blind_to_rebinding_verify_rejects() {
    let root = test_root("rq_link_oracle_blind");
    let n_h = "#pragma once\nnamespace acme { int d(); }\n";
    let n_cpp = "#include \"n.h\"\nnamespace acme { int d() { return 2; } }\n";
    let p1_main = "int main() { return legacy::use() - 1; }\n";
    let p1_body = |q: &str, ns: &str, main: &str| {
        let use_ns = if ns == "legacy" { "" } else { " }\nnamespace acme {" };
        let main = if main.is_empty() { String::new() } else { main.replace("legacy", ns) };
        format!(
            "#include \"n.h\"\nnamespace legacy {{ int d() {{ return 1; }}{use_ns} int use() {{ return {q}d(); }} }}\nint other() {{ return acme::d(); }}\n{main}"
        )
    };
    let (p1_pre, p1_ok, p1_bad) = (
        p1_body("", "legacy", p1_main),
        p1_body("legacy::", "acme", p1_main),
        p1_body("", "acme", p1_main),
    );
    let (p1n_pre, p1n_ok, p1n_bad) =
        (p1_body("", "legacy", ""), p1_body("legacy::", "acme", ""), p1_body("", "acme", ""));
    let p1: &[(&str, &str)] = &[("dep/n.h", n_h), ("n.cpp", n_cpp), ("m.cpp", &p1_pre)];
    let p1n: &[(&str, &str)] = &[("dep/n.h", n_h), ("n.cpp", n_cpp), ("m.cpp", &p1n_pre)];
    let old_h = "#pragma once\nnamespace legacy { inline int h() { return 1; } }\n";
    let new_h = "#pragma once\nnamespace acme { inline int h() { return 2; } }\n";
    let inc = "#include \"old.h\"\n#include \"new.h\"\n";
    let p2_text = |ns: &str, q: &str, main: bool| {
        let main = if main {
            format!("int main() {{ return {ns}::use() - 1; }}\n")
        } else {
            String::new()
        };
        format!("{inc}namespace {ns} {{ int use() {{ return {q}h(); }} }}\n{main}")
    };
    let (p2_pre, p2_ok, p2_bad) =
        (p2_text("legacy", "", true), p2_text("acme", "legacy::", true), p2_text("acme", "", true));
    let (p2n_pre, p2n_ok, p2n_bad) = (
        p2_text("legacy", "", false),
        p2_text("acme", "legacy::", false),
        p2_text("acme", "", false),
    );
    let p2: &[(&str, &str)] = &[("dep/old.h", old_h), ("dep/new.h", new_h), ("m.cpp", &p2_pre)];
    let p2n: &[(&str, &str)] = &[("dep/old.h", old_h), ("dep/new.h", new_h), ("m.cpp", &p2n_pre)];
    let old_ty = "#pragma once\nnamespace legacy { struct DepT { int v = 1; }; }\n";
    let new_ty = "#pragma once\nnamespace acme { struct DepT { int v = 2; }; }\n";
    let p4_text = |ns: &str, q: &str, main: bool| {
        let main = if main {
            format!("int main() {{ return {ns}::use({{}}) - 1; }}\n")
        } else {
            String::new()
        };
        format!("{inc}namespace {ns} {{ int use({q}DepT t) {{ return t.v; }} }}\n{main}")
    };
    let (p4_pre, p4_ok, p4_bad) = (
        p4_text("legacy", "", false),
        p4_text("acme", "legacy::", false),
        p4_text("acme", "", false),
    );
    let (p4m_pre, p4m_ok, p4m_bad) =
        (p4_text("legacy", "", true), p4_text("acme", "legacy::", true), p4_text("acme", "", true));
    let p4: &[(&str, &str)] = &[("dep/old.h", old_ty), ("dep/new.h", new_ty), ("m.cpp", &p4_pre)];
    let p4m: &[(&str, &str)] = &[("dep/old.h", old_ty), ("dep/new.h", new_ty), ("m.cpp", &p4m_pre)];
    let c_old = "#pragma once\nnamespace legacy { extern \"C\" int cf(int); }\n";
    let c_new = "#pragma once\nnamespace acme { int cf(long); }\n";
    let c_cpp = "#include \"old.h\"\n#include \"new.h\"\nextern \"C\" int cf(int) { return 1; }\nnamespace acme { int cf(long) { return 2; } }\n";
    let p6_text = |ns: &str, q: &str| {
        format!(
            "{inc}namespace {ns} {{ int use() {{ return {q}cf(1); }} }}\nint other() {{ return legacy::cf(1) + acme::cf(1L); }}\n"
        )
    };
    let (p6_pre, p6_ok, p6_bad) =
        (p6_text("legacy", ""), p6_text("acme", "legacy::"), p6_text("acme", ""));
    let p6: &[(&str, &str)] =
        &[("dep/old.h", c_old), ("dep/new.h", c_new), ("c.cpp", c_cpp), ("m.cpp", &p6_pre)];
    let (mn, m, mc): (&[&str], &[&str], &[&str]) =
        (&["m.cpp", "n.cpp"], &["m.cpp"], &["m.cpp", "c.cpp"]);
    let (run, no) = ((Some(0), Some(1)), (None, None));
    // (tag, pre, m.cpp's post, mains, policy, wrong, (pre exit, post exit))
    let cases: &[RebindCase<'_>] = &[
        ("p1_overlap_bad", p1, &p1_bad, mn, "stay legacy::d\n", true, run),
        ("p1_overlap_ok", p1, &p1_ok, mn, "stay legacy::d\n", false, (Some(0), Some(0))),
        ("p1n_overlap_bad", p1n, &p1n_bad, mn, "stay legacy::d\n", true, no),
        ("p1n_overlap_ok", p1n, &p1n_ok, mn, "stay legacy::d\n", false, no),
        ("p6_clinkage_overlap_bad", p6, &p6_bad, mc, "", true, no),
        ("p6_clinkage_overlap_ok", p6, &p6_ok, mc, "", false, no),
        ("p2_inline_dep_bad", p2, &p2_bad, m, "", true, run),
        ("p2_inline_dep_ok", p2, &p2_ok, m, "", false, (Some(0), Some(0))),
        ("p2n_inline_dep_bad", p2n, &p2n_bad, m, "", true, no),
        ("p2n_inline_dep_ok", p2n, &p2n_ok, m, "", false, no),
        ("p4_type_rebind_bad", p4, &p4_bad, m, "", true, no),
        ("p4_type_rebind_ok", p4, &p4_ok, m, "", false, no),
        ("p4m_type_rebind_bad", p4m, &p4m_bad, m, "", true, run),
        ("p4m_type_rebind_ok", p4m, &p4m_ok, m, "", false, (Some(0), Some(0))),
    ];
    let mut bad = Vec::new();
    for &(tag, pre, post, mains, policy, wrong, exits) in cases {
        let (got, a, b) = link_pair_policy(&root, &(tag, pre, &[("m.cpp", post)], mains), policy);
        if got != Link::Linked || (a, b) != exits {
            bad.push(format!(
                "{tag}: oracle {got:?} (named limit: Linked) exit pre={a:?} post={b:?}"
            ));
        }
        let judged = match pair_verify(&root, tag, mains, policy) {
            None => true,
            Some(verify_cli::Outcome::Verified) => !wrong,
            Some(verify_cli::Outcome::Rejected(r)) => {
                wrong && r.lines.last().map(String::as_str) == Some("verdict not_verified")
            }
            Some(verify_cli::Outcome::Failed(_)) => false,
        };
        if !judged {
            let o = pair_verify(&root, tag, mains, policy);
            bad.push(format!("{tag}: wrong={wrong} verify {o:?}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// WP-249 fix round 4 (re-check 3 N-2): a `stay` target given by unit id
/// (`@<hex>`) keeps its names out of the oracle's mapping as a named target does
/// ([`OraclePolicy::of`]). With `stay @<legacy::T>`, the engine's image (`use`
/// moves, `T` stays) links (`use` takes no `T`, which would keep it with `T`,
/// WP-346); the image that moves `T` with every reference to it is
/// rejected, as `stay_moved_whole` is under `stay legacy::T`.
#[test]
fn rq_link_oracle_unit_id_stay() {
    // Two openings: a block holding a stayer and a mover is `Mixed` (K6a, unwired).
    let pre = "namespace legacy { struct T { int v = 1; }; }\nnamespace legacy { int use() { T t; return t.v; } }\nint main() { return legacy::use() - 1; }\n";
    let files = [("m.cpp", pre)];
    let named = converge("rq_unit_id_stay_named", &files, &one("m.cpp"), "stay legacy::T\n");
    let key = named.fx.key("legacy::T");
    let done = converge("rq_unit_id_stay", &files, &one("m.cpp"), &format!("stay @{key}\n"));
    assert!(done.stays("legacy::T") && !done.stays("legacy::use"), "{}", done.summary());
    let policy = OraclePolicy::of(&done.out, &done.fx);
    assert_eq!((policy.stays.as_slice(), policy.moves.len()), (&["legacy::T".to_owned()][..], 0));
    let e = engine(&done);
    assert!(e.accepted && e.clang_ok, "{:?}\n{}", e.refusals, engine_text(&done, "m.cpp"));
    assert!(engine_text(&done, "m.cpp").contains("acme::use("), "{}", engine_text(&done, "m.cpp"));
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    let root = test_root("rq_link_oracle_unit_id");
    let whole = pre.replace("legacy", "acme");
    let pre_files: &[(&str, &str)] = &[("m.cpp", pre)];
    let (got, ..) = link_pair_with(
        &root,
        &("moved_whole", pre_files, &[("m.cpp", &whole)], &["m.cpp"]),
        &policy,
    );
    assert!(matches!(got, Link::Rejected(_)), "a unit-id stay target moved: {got:?}");
    let (got, ..) = link_pair_with(
        &root,
        &("moved_whole_none", pre_files, &[("m.cpp", &whole)], &["m.cpp"]),
        &OraclePolicy::default(),
    );
    assert_eq!(got, Link::Linked, "without the stay, the whole move maps");
}

/// WP-249 fix round 4 (re-check 3 FU-1, own mutant `own_no_pattern`): a mapped name
/// keeps its pattern, its objects and types. A definition moved from `d.cpp` to
/// `m.cpp` and renamed links (strictly too) and its name maps, but its object
/// changed, so the oracle rejects it (`d.cpp`'s object loses its definition).
#[test]
fn rq_link_oracle_mapped_name_changes_object() {
    let root = test_root("rq_link_oracle_pattern");
    let pre: &[(&str, &str)] = &[
        ("d.cpp", "namespace legacy { int x() { return 1; } }\n"),
        ("m.cpp", "namespace legacy { int x(); }\nint main() { return legacy::x() - 1; }\n"),
    ];
    let post: &[(&str, &str)] = &[
        ("d.cpp", "static int unrelated() { return 0; }\n"),
        (
            "m.cpp",
            "namespace acme { int x() { return 1; } }\nint main() { return acme::x() - 1; }\n",
        ),
    ];
    let (got, a, b) = link_pair(&root, &("moved_object", pre, post, &["m.cpp", "d.cpp"]));
    assert!(matches!(got, Link::Rejected(_)), "a definition moved to another object: {got:?}");
    assert_eq!((a, b), (Some(0), Some(0)), "the program alone does not tell");
}

/// Kiln WP-4464 (named limit, asked, not landed): clang uniques structurally equal
/// dependent types in a translation unit, and the first spelling wins the mangling,
/// so requalifying one function template's spelling (`body2`'s `Y::g` written
/// `legacy::Y::g`, the same function) changes ANOTHER template's symbol (`sig2`'s)
/// in that translation unit only. Slip does not emulate the mangler: until Kiln says
/// which spelling the mangler used per dependent operand, the link oracle fails
/// closed on the shape. Each image below is the pre image with `a.cpp`'s spelling
/// requalified, and none is `Linked`:
/// - `explicit`: `a.cpp` instantiates `sig2<int>` explicitly, `m.cpp` declares it
///   `extern`: `m.cpp`'s reference no longer resolves (no object defines it);
/// - `implicit`: both instantiate it: two copies, one per spelling (a split);
/// - `both_tus`: `body2` comes first in both (its header): `sig2`'s symbol changes
///   alike in both, and the image is right, but the change is not the rule's
///   mapping, so the oracle rejects it (fails closed) until WP-4464 lets it map.
#[test]
fn rq_link_oracle_wp4464_first_spelling_fails_closed() {
    let root = test_root("rq_link_oracle_wp4464");
    let y = "#pragma once\nnamespace legacy { namespace Y { constexpr bool g(int) { return true; } constexpr bool g(long) { return true; } } }\n";
    let h = "#pragma once\n#include \"y.h\"\nnamespace legacy { template <class T> int sig2(decltype(Y::g(T{}))) { return 0; } }\n";
    let body = |q: &str| {
        format!(
            "namespace legacy {{ template <class T> bool body2() {{ using R = decltype({q}Y::g(T{{}})); return R{{}}; }} }}\n"
        )
    };
    let explicit = |q: &str| {
        format!(
            "#include \"y.h\"\n{}#include \"h.h\"\ntemplate bool legacy::body2<int>();\ntemplate int legacy::sig2<int>(bool);\n",
            body(q)
        )
    };
    let explicit_m = "#include \"h.h\"\nextern template int legacy::sig2<int>(bool);\nint main() { return legacy::sig2<int>(true); }\n";
    let implicit = |q: &str| {
        format!(
            "#include \"y.h\"\n{}#include \"h.h\"\nint a() {{ return legacy::sig2<int>(true) + (legacy::body2<int>() ? 0 : 0); }}\n",
            body(q)
        )
    };
    let implicit_m =
        "#include \"h.h\"\nint a();\nint main() { return legacy::sig2<int>(true) + a(); }\n";
    let b_h = |q: &str| format!("#pragma once\n#include \"y.h\"\n{}", body(q));
    let both_a = "#include \"b.h\"\n#include \"h.h\"\nint a() { return legacy::sig2<int>(true) + (legacy::body2<int>() ? 0 : 0); }\n";
    let both_m = "#include \"b.h\"\n#include \"h.h\"\nint a();\nint main() { return legacy::sig2<int>(true) + a(); }\n";
    let (e0, e1, i0, i1, b0, b1) = (
        explicit(""),
        explicit("legacy::"),
        implicit(""),
        implicit("legacy::"),
        b_h(""),
        b_h("legacy::"),
    );
    let pairs: &[LinkPair<'_>] = &[
        (
            "explicit",
            &[("y.h", y), ("h.h", h), ("a.cpp", &e0), ("m.cpp", explicit_m)],
            &[("a.cpp", &e1)],
            &["m.cpp", "a.cpp"],
        ),
        (
            "implicit",
            &[("y.h", y), ("h.h", h), ("a.cpp", &i0), ("m.cpp", implicit_m)],
            &[("a.cpp", &i1)],
            &["m.cpp", "a.cpp"],
        ),
        (
            "both_tus",
            &[("y.h", y), ("h.h", h), ("b.h", &b0), ("a.cpp", both_a), ("m.cpp", both_m)],
            &[("b.h", &b1)],
            &["m.cpp", "a.cpp"],
        ),
    ];
    for pair in pairs {
        let (got, a, _) = link_pair(&root, pair);
        assert_eq!(a, Some(0), "{}: the pre image runs", pair.0);
        assert!(matches!(got, Link::Rejected(_)), "{}: WP-4464's shape linked: {got:?}", pair.0);
    }
}

/// Kiln WP-4464 through the product (WP-249 fix round 4, re-check 3 SF-2; named
/// limit, `spec/migrate.md` §11.4): `a.cpp`'s `body2` writes `Y::g(T{})` before
/// `h.h`'s `sig2` writes the structurally equal `decltype(Y::g(T{}))`, so a
/// requalified `Y::g` in `body2` would change `sig2<int>`'s mangling in `a.cpp` only
/// (clang uniques the dependent types per translation unit; the first spelling
/// wins), and `sig2`'s static local would split between `a.cpp` and `m.cpp` (exit
/// 0 → 1). verify judges bindings, not manglings. The engine refuses the `Y::g`
/// site today (`spell_rejected`) only because Kiln records no found entity for the
/// unresolved call; pinned so that the day it records one, this test says so:
/// - `static_split`: `Y::g` an overload set;
/// - `tmpl_g`: `Y::g` a single function template.
///
/// Removal: Kiln WP-4464 (the spelling the mangler used per dependent operand).
#[test]
fn rq_wp4464_dependent_operand_refused() {
    let h = "#pragma once\n#include \"y.h\"\nnamespace legacy { template <class T> int& sig2(decltype(Y::g(T{}))) { static int n = 0; return n; } }\n";
    let a = "#include \"y.h\"\nnamespace legacy { template <class T> bool body2() { using R = decltype(Y::g(T{})); return R{}; } }\n#include \"h.h\"\nint a() { ++legacy::sig2<int>(true); return legacy::body2<int>() ? 0 : 0; }\n";
    let m = "#include \"h.h\"\nint a();\nint main() { a(); return legacy::sig2<int>(true) - 1; }\n";
    let overloads = "#pragma once\nnamespace legacy { namespace Y { constexpr bool g(int) { return true; } constexpr bool g(long) { return true; } } }\n";
    let template = "#pragma once\nnamespace legacy { namespace Y { template <class U> constexpr bool g(U) { return true; } } }\n";
    for (tag, y) in [("rq_wp4464_static_split", overloads), ("rq_wp4464_tmpl_g", template)] {
        let files = [("dep/y.h", y), ("dep/h.h", h), ("a.cpp", a), ("m.cpp", m)];
        let done = rq_case(tag, &files, &["m.cpp", "a.cpp"]);
        let e = engine(&done);
        assert!(!e.accepted, "{tag}: the engine wrote the shape:\n{}", engine_text(&done, "a.cpp"));
        assert_eq!(e.refusals, ["spell_rejected a.cpp+87..91"], "{tag}: refused at `Y::g`");
        assert_eq!(e.refusal_codes, ["anchor_unnamed"], "{tag}: WP-404 code");
        assert_eq!(&a[87..91], "Y::g", "{tag}: the refusal's site");
        assert_eq!(case_exits(&done, &["m.cpp", "a.cpp"]), (Some(0), Some(0)), "{tag}: exits");
    }
}

/// A case of [`wp196_arrival_into_an_existing_name_fails_closed`]: tag, files,
/// observers.
type ArrivalCase<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str]);

/// WP-249 FR3 (re-check 2 N1): the arrival class of design 227r §0.4 P4 (spec S5,
/// "pending WP-196"), pinned to WP-196 until its planner change lands. A name the
/// image moves into `acme`, where a dependency already has one of that name: the
/// engine accepts the edits, and the image fails closed (the oracle rejects it, and
/// verify does not accept it). `adl_hold_rv_p6` (`wp234_holds`) is the ADL arrival
/// of the same class.
/// - `e4_odr_other_tu`: a dependency's `inline acme::f` in another translation unit:
///   two inline definitions of one name, one program (the link keeps one; the
///   mapped check rejects the fold);
/// - `e4b_odr_same_tu`: the same in one translation unit: clang reports a
///   redefinition;
/// - `e4c_strong_collision`: a dependency's strong `acme::g` in its own
///   translation unit: a duplicate symbol at link.
///
/// When WP-196 lands, each is refused or keeps its name: flip these.
#[test]
fn wp196_arrival_into_an_existing_name_fails_closed() {
    let e4_acme = "#pragma once\nnamespace acme { inline int f() { return 2; } }\n";
    let e4: &[(&str, &str)] = &[
        ("dep/acme.h", e4_acme),
        (
            "m.cpp",
            "namespace legacy { inline int f() { return 1; } }\nint other();\nint main() { return legacy::f() + other() * 10 - 21; }\n",
        ),
        ("o.cpp", "#include \"acme.h\"\nint other() { return acme::f(); }\n"),
    ];
    let e4b: &[(&str, &str)] = &[
        ("dep/acme.h", e4_acme),
        (
            "m.cpp",
            "#include \"acme.h\"\nnamespace legacy { inline int f() { return 1; } }\nint main() { return legacy::f() + acme::f() * 10 - 21; }\n",
        ),
    ];
    let e4c: &[(&str, &str)] = &[
        ("dep/acme.h", "#pragma once\nnamespace acme { int g(); }\n"),
        ("dep/acme.cpp", "#include \"acme.h\"\nint acme::g() { return 2; }\n"),
        (
            "m.cpp",
            "namespace legacy { int g() { return 1; } }\nint other();\nint main() { return legacy::g() + other() * 10 - 21; }\n",
        ),
        ("o.cpp", "#include \"acme.h\"\nint other() { return acme::g(); }\n"),
    ];
    let cases: &[ArrivalCase<'_>] = &[
        ("wp196_e4_odr_other_tu", e4, &["m.cpp", "o.cpp"]),
        ("wp196_e4b_odr_same_tu", e4b, &["m.cpp"]),
        ("wp196_e4c_strong_collision", e4c, &["m.cpp", "o.cpp", "dep/acme.cpp"]),
    ];
    for &(tag, files, mains) in cases {
        let done = rq_case(tag, files, mains);
        let e = engine(&done);
        assert!(e.accepted, "{tag}: the engine refuses now (WP-196?): {:?}", e.refusals);
        assert!(
            !e.clang_ok,
            "{tag}: the oracle accepts the arrival:\n{}",
            engine_text(&done, "m.cpp")
        );
        if verify_target() {
            assert_eq!(e.verified, Some(false), "{tag}: verify's verdict");
        }
    }
}

/// WP-249 FR2, SF-1 variant probes (the class: a symbol of the rule's that does not
/// correspond after the move): a weak alias, a strong `__attribute__((alias))`, a
/// TLS variable, a template's static data member and an `inline` variable each in
/// two observers, the vtable and typeinfo of a moved class, and a `static`
/// function of one name in both namespaces. Each has a correct image (every
/// translation unit moved: it links and exits as the pre image) and, but for the
/// internal-linkage one (two `static` functions are two entities by the
/// language's own rule, out of the link oracle's reach; the compile and the exit
/// judge it), a wrong one (one translation unit moved, another still reading
/// `legacy`), which the oracle rejects. One line per pair on stderr.
#[test]
fn rq_link_oracle_variants() {
    // (tag, pre, the file a wrong image moves alone and its text, mains)
    type Variant<'a> =
        (&'a str, &'a [(&'a str, &'a str)], Option<(&'a str, &'a str)>, &'a [&'a str]);
    let root = test_root("rq_link_oracle_v");
    let walias: &[(&str, &str)] = &[
        (
            "d.cpp",
            "namespace legacy { int impl() { return 1; } int w() __attribute__((weak, alias(\"_ZN6legacy4implEv\"))); }\n",
        ),
        (
            "m.cpp",
            "namespace legacy { __attribute__((weak)) int w(); }\nint main() { return (&legacy::w ? legacy::w() : 9) - 1; }\n",
        ),
    ];
    let walias_moved = "namespace acme { int impl() { return 1; } int w() __attribute__((weak, alias(\"_ZN4acme4implEv\"))); }\n";
    let salias: &[(&str, &str)] = &[
        (
            "d.cpp",
            "namespace legacy { int impl() { return 1; } int a() __attribute__((alias(\"_ZN6legacy4implEv\"))); }\n",
        ),
        ("m.cpp", "namespace legacy { int a(); }\nint main() { return legacy::a() - 1; }\n"),
    ];
    let salias_moved = "namespace acme { int impl() { return 1; } int a() __attribute__((alias(\"_ZN4acme4implEv\"))); }\n";
    let tls: &[(&str, &str)] = &[
        ("t.h", "#pragma once\nnamespace legacy { int seed(); extern thread_local int t; }\n"),
        (
            "d.cpp",
            "#include \"t.h\"\nnamespace legacy { int seed() { return 1; } thread_local int t = seed(); }\n",
        ),
        ("m.cpp", "#include \"t.h\"\nint main() { return legacy::t - 1; }\n"),
    ];
    let tls_moved = "namespace acme { int seed(); extern thread_local int t; }\nnamespace acme { int seed() { return 1; } thread_local int t = seed(); }\n";
    let tsm_h = "#pragma once\nnamespace legacy { template <class T> struct S { static int n; }; template <class T> int S<T>::n = 0; }\n";
    let tsm: &[(&str, &str)] = &[
        ("s.h", tsm_h),
        ("b.cpp", "#include \"s.h\"\nint bump() { return ++legacy::S<int>::n; }\n"),
        (
            "m.cpp",
            "#include \"s.h\"\nint bump();\nint main() { bump(); return legacy::S<int>::n - 1; }\n",
        ),
    ];
    let tsm_moved = "namespace acme { template <class T> struct S { static int n; }; template <class T> int S<T>::n = 0; }\nint bump() { return ++acme::S<int>::n; }\n";
    let iv: &[(&str, &str)] = &[
        ("v.h", "#pragma once\nnamespace legacy { inline int iv = 0; }\n"),
        ("b.cpp", "#include \"v.h\"\nint bump() { return ++legacy::iv; }\n"),
        ("m.cpp", "#include \"v.h\"\nint bump();\nint main() { bump(); return legacy::iv - 1; }\n"),
    ];
    let iv_moved = "namespace acme { inline int iv = 0; }\nint bump() { return ++acme::iv; }\n";
    let vt: &[(&str, &str)] = &[
        (
            "k.h",
            "#pragma once\nnamespace legacy { struct K { virtual int f(); virtual ~K(); }; }\n",
        ),
        ("k.cpp", "#include \"k.h\"\nnamespace legacy { int K::f() { return 1; } K::~K() {} }\n"),
        (
            "m.cpp",
            "#include \"k.h\"\n#include <typeinfo>\nint main() { legacy::K k; legacy::K& r = k; return r.f() + (typeid(r) == typeid(legacy::K) ? 0 : 5) - 1; }\n",
        ),
    ];
    let vt_moved = "namespace acme { struct K { virtual int f(); virtual ~K(); }; }\nnamespace acme { int K::f() { return 1; } K::~K() {} }\n";
    let st: &[(&str, &str)] = &[
        (
            "a.cpp",
            "namespace legacy { static int s() { return 1; } }\nint ua() { return legacy::s(); }\n",
        ),
        (
            "b.cpp",
            "namespace acme { static int s() { return 2; } }\nint ub() { return acme::s(); }\n",
        ),
        ("m.cpp", "int ua();\nint ub();\nint main() { return ua() + ub() - 3; }\n"),
    ];
    let cases: &[Variant<'_>] = &[
        ("weak_alias", walias, Some(("d.cpp", walias_moved)), &["m.cpp", "d.cpp"]),
        ("strong_alias", salias, Some(("d.cpp", salias_moved)), &["m.cpp", "d.cpp"]),
        ("tls_variable", tls, Some(("d.cpp", tls_moved)), &["m.cpp", "d.cpp"]),
        ("template_static_member", tsm, Some(("b.cpp", tsm_moved)), &["m.cpp", "b.cpp"]),
        ("inline_variable", iv, Some(("b.cpp", iv_moved)), &["m.cpp", "b.cpp"]),
        ("vtable_typeinfo", vt, Some(("k.cpp", vt_moved)), &["m.cpp", "k.cpp"]),
        ("static_same_name", st, None, &["m.cpp", "a.cpp", "b.cpp"]),
    ];
    let mut bad = Vec::new();
    for &(tag, pre, wrong, mains) in cases {
        let moved: Vec<(String, String)> = pre
            .iter()
            .map(|(r, t)| {
                let t = t.replace("_ZN6legacy", "_ZN4acme").replace("legacy", "acme");
                // `static_same_name`: `legacy::s` and `acme::s` are both `acme::s`
                // once moved, each its own translation unit's.
                ((*r).to_owned(), t)
            })
            .collect();
        let moved: Vec<(&str, &str)> =
            moved.iter().map(|(r, t)| (r.as_str(), t.as_str())).collect();
        let ok_tag = format!("{tag}_ok");
        let (got, a, b) = link_pair(&root, &(&ok_tag, pre, &moved, mains));
        if (&got, a) != (&Link::Linked, b) || a != Some(0) {
            bad.push(format!("{ok_tag}: {got:?} exit pre={a:?} post={b:?}"));
        }
        if let Some(w) = wrong {
            let wrong_tag = format!("{tag}_wrong");
            let (got, ..) = link_pair(&root, &(&wrong_tag, pre, &[w], mains));
            if !matches!(got, Link::Rejected(_)) {
                bad.push(format!("{wrong_tag}: a wrong image linked: {got:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// WP-249 FR1, MF-1: R4 when the route moves with the root. The review's repros
/// (`zz249_r4_alias_moves`, `zz249_r4_directive_abs_moves`) kept the written name
/// while its alias or directive moved: clang accepted the image and the exit status
/// changed (0 → 1). Now the engine refuses (`inline_view`, pins in
/// `relocate_requalify`'s `rq_r4_route_moves_refuses_inline_view`); the controls
/// without `inline` are spelled, exit as the pre image and, in the verify target,
/// verify. The directive's refusal finds only namespaces to pin, so the engine
/// stops with the named map error `route_pins_empty` (WP-300 fix 3; its text is
/// checked there): no image.
#[test]
fn rq_r4_route_moves_refuses_controls_verify() {
    let alias = "namespace other { inline namespace v1 { inline int f() { return 1; } } }\nnamespace third { inline int f() { return 2; } }\nnamespace AL = ::third;\nnamespace legacy { namespace AL = ::other; }\nnamespace legacy { inline int g() { return AL::f(); } }\nint main() { return legacy::g() - 1; }\n";
    let directive = "namespace legacy { namespace p { inline namespace v1 { inline int f() { return 1; } } } }\ninline int f() { return 2; }\nnamespace legacy { using namespace ::legacy::p; }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return legacy::g() - 1; }\n";
    let noinline = |t: &str| {
        t.replace(
            "inline namespace v1 { inline int f() { return 1; } }",
            "inline int f() { return 1; }",
        )
    };
    let cases = [
        ("rq_r4_alias_moves", alias.to_owned(), "stay legacy::g\n", None),
        ("rq_r4c_alias_moves_noinline", noinline(alias), "stay legacy::g\n", Some("::other::f()")),
        (
            "rq_r4_directive_abs_moves",
            directive.to_owned(),
            "stay legacy::g\nstay legacy::p::v1::f\n",
            None,
        ),
        (
            "rq_r4c_directive_abs_moves_noinline",
            noinline(directive),
            "stay legacy::g\nstay legacy::p::f\n",
            Some("return ::legacy::p::f();"),
        ),
    ];
    for (tag, text, policy, spelled) in cases {
        let done = converge(tag, &[("m.cpp", &text)], &one("m.cpp"), policy);
        if tag == "rq_r4_directive_abs_moves" {
            assert!(done.engine.is_none(), "{tag}: route_pins_empty gives no image");
            continue;
        }
        let e = engine(&done);
        match spelled {
            None => {
                assert!(
                    !e.accepted,
                    "{tag}: the engine kept or spelled:\n{}",
                    engine_text(&done, "m.cpp")
                );
                assert!(
                    e.refusals.iter().any(|r| r.starts_with("inline_view ")),
                    "{tag}: {:?}",
                    e.refusals
                );
            }
            Some(want) => {
                assert!(e.accepted && e.clang_ok, "{tag}: {:?}", e.refusals);
                assert!(
                    engine_text(&done, "m.cpp").contains(want),
                    "{tag}:\n{}",
                    engine_text(&done, "m.cpp")
                );
                assert_eq!(rq_same_exit(tag, &done, &["m.cpp"]), Some(0));
                if verify_target() {
                    assert_eq!(e.verified, Some(true), "{tag}: verify rejects the control");
                }
            }
        }
    }
}

/// WP-249 FR1 variant probes for MF-1's class (R4 decided by side flags while the
/// route moves): an inline namespace reached through a moving alias, a moving
/// directive, a moving using-declaration and an ADL route, each with the name's
/// holder moving (mover) and staying (stayer). None may keep a name whose binding
/// changes: each is refused, or its image is rejected by clang (listed, never
/// silent), or it compiles and exits as the pre image (and, in the verify target,
/// nothing verify accepts differs: `engine_oracle` and `engine_exits` assert that
/// on every case). One line per case on stderr. `rq_r4v_directive_stayer` finds
/// only namespaces to pin: the engine stops with `route_pins_empty` (WP-300 fix 3),
/// no image.
#[test]
fn rq_r4_route_variants() {
    let alias = "namespace other { inline namespace v1 { inline int f() { return 1; } } }\nnamespace third { inline int f() { return 2; } }\nnamespace AL = ::third;\nnamespace legacy { namespace AL = ::other; }\nnamespace legacy { inline int g() { return AL::f(); } }\nint main() { return legacy::g() - 1; }\n";
    let directive = "namespace legacy { namespace p { inline namespace v1 { inline int f() { return 1; } } } }\ninline int f() { return 2; }\nnamespace legacy { using namespace p; }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return legacy::g() - 1; }\n";
    let using_out = "namespace other { inline namespace v1 { inline int f(int) { return 1; } } }\ninline int f(long) { return 2; }\nnamespace legacy { using ::other::f; }\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g() - 1; }\n";
    let using_in = "namespace legacy { namespace p { inline namespace v1 { inline int f(int) { return 1; } } } }\ninline int f(long) { return 2; }\nnamespace legacy { using p::f; }\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g() - 1; }\n";
    let adl = "namespace legacy { inline namespace v1 { struct S {}; inline int f(S) { return 1; } } }\ntemplate <class T> int f(T) { return 2; }\nnamespace legacy { inline int g() { S s; return f(s); } }\nint main() { return legacy::g() - 1; }\n";
    let adl_out = "namespace legacy { inline namespace v1 { struct S {}; inline int f(S) { return 1; } } }\ntemplate <class T> int f(T) { return 2; }\nnamespace z { inline int g() { legacy::S s; return f(s); } }\nint main() { return z::g() - 1; }\n";
    let cases: &[(&str, &str, &str)] = &[
        ("rq_r4v_alias_stayer", alias, "stay legacy::g\n"),
        ("rq_r4v_alias_mover", alias, ""),
        ("rq_r4v_directive_stayer", directive, "stay legacy::g\nstay legacy::p::v1::f\n"),
        ("rq_r4v_directive_mover", directive, "stay legacy::p::v1::f\n"),
        ("rq_r4v_using_out_stayer", using_out, "stay legacy::g\n"),
        ("rq_r4v_using_out_mover", using_out, ""),
        ("rq_r4v_using_in_stayer", using_in, "stay legacy::g\nstay legacy::p::v1::f\n"),
        ("rq_r4v_using_in_mover", using_in, "stay legacy::p::v1::f\n"),
        ("rq_r4v_adl_stayer", adl, "stay legacy::g\n"),
        ("rq_r4v_adl_mover", adl, "stay legacy::v1::S\nstay legacy::v1::f\n"),
        ("rq_r4v_adl_out_moves", adl_out, "stay legacy::v1::f\n"),
        ("rq_r4v_adl_out_stays", adl_out, "stay legacy::v1::S\n"),
    ];
    let mut bad = Vec::new();
    for &(tag, text, policy) in cases {
        let done = converge(tag, &[("m.cpp", text)], &one("m.cpp"), policy);
        if tag == "rq_r4v_directive_stayer" {
            assert!(done.engine.is_none(), "{tag}: route_pins_empty gives no image");
            continue;
        }
        let e = engine(&done);
        let (pre, post) = case_exits(&done, &["m.cpp"]);
        let post = post.filter(|_| e.accepted);
        let got = if e.accepted {
            format!(
                "accepted clang_ok={} verified={:?} exit pre={pre:?} post={post:?}",
                e.clang_ok, e.verified
            )
        } else {
            format!("refused {:?}", e.refusals)
        };
        eprintln!("variant {tag}: {got}\n{}", engine_text(&done, "m.cpp"));
        if e.accepted && e.clang_ok && post != pre {
            bad.push(format!("{tag}: {got}\n{}", engine_text(&done, "m.cpp")));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// WP-249 FR1 variant probes for SF-3's class (an image that compiles and does not
/// link): a definition split from its declaration across files, an inline function,
/// a static data member and an explicit instantiation moved away from their uses.
/// Each case is converged and planned; `engine_oracle` links every image (a link
/// failure is clang rejecting it) and asserts verify never accepts one that does not
/// link. Here: the engine's image is refused, or rejected (a compile or link error,
/// listed, never silent), or it compiles, links and exits as the pre image. One line
/// per case on stderr.
#[test]
fn rq_link_variants() {
    // (tag, files, observers, policy)
    type LinkCase<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [&'a str], &'a str);
    let split_def: &[(&str, &str)] = &[
        ("d.h", "#pragma once\nnamespace legacy { int h(); }\n"),
        ("d.cpp", "#include \"d.h\"\nnamespace legacy { int h() { return 3; } }\n"),
        ("m.cpp", "#include \"d.h\"\nint main() { return legacy::h() - 3; }\n"),
    ];
    let split_def_stay: &[(&str, &str)] = split_def;
    let inline_fn: &[(&str, &str)] = &[
        ("i.h", "#pragma once\nnamespace legacy { inline int k() { return 4; } }\n"),
        ("u.cpp", "#include \"i.h\"\nint uk() { return legacy::k(); }\n"),
        ("m.cpp", "#include \"i.h\"\nint uk();\nint main() { return legacy::k() + uk() - 8; }\n"),
    ];
    let static_member: &[(&str, &str)] = &[
        ("s.h", "#pragma once\nnamespace legacy { struct C { static int v; }; }\n"),
        ("s.cpp", "#include \"s.h\"\nnamespace legacy { int C::v = 5; }\n"),
        ("m.cpp", "#include \"s.h\"\nint main() { return legacy::C::v - 5; }\n"),
    ];
    let explicit_inst: &[(&str, &str)] = &[
        (
            "t.h",
            "#pragma once\nnamespace legacy { template <class T> struct X { int m(); }; extern template struct X<int>; }\n",
        ),
        (
            "t.cpp",
            "#include \"t.h\"\nnamespace legacy { template <class T> int X<T>::m() { return 6; } template struct X<int>; }\n",
        ),
        ("m.cpp", "#include \"t.h\"\nint main() { return legacy::X<int>{}.m() - 6; }\n"),
    ];
    let cases: &[LinkCase<'_>] = &[
        ("rq_lv_split_definition", split_def, &["m.cpp", "d.cpp"], ""),
        (
            "rq_lv_split_definition_def_stays",
            split_def_stay,
            &["m.cpp", "d.cpp"],
            "stay legacy::h\n",
        ),
        ("rq_lv_inline_function", inline_fn, &["m.cpp", "u.cpp"], ""),
        ("rq_lv_static_member", static_member, &["m.cpp", "s.cpp"], ""),
        ("rq_lv_static_member_stays", static_member, &["m.cpp", "s.cpp"], "stay legacy::C\n"),
        ("rq_lv_explicit_instantiation", explicit_inst, &["m.cpp", "t.cpp"], ""),
    ];
    let mut bad = Vec::new();
    for &(tag, files, mains, policy) in cases {
        let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
        let done = converge(tag, files, &obs, policy);
        let Some(e) = done.engine.as_ref() else {
            eprintln!("variant {tag}: plan error (listed by the oracle)");
            continue;
        };
        let (pre, post) = case_exits(&done, mains);
        let post = post.filter(|_| e.accepted);
        let got = if e.accepted {
            format!(
                "accepted clang_ok={} verified={:?} exit pre={pre:?} post={post:?}",
                e.clang_ok, e.verified
            )
        } else {
            format!("refused {:?}", e.refusals)
        };
        eprintln!("variant {tag}: {got}");
        if e.accepted && e.clang_ok && post != pre {
            let mut img = String::new();
            for (rel, _) in files {
                let _ = write!(img, "--- {rel}\n{}", engine_text(&done, rel));
            }
            bad.push(format!("{tag}: {got}\n{img}"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// What a variant case of [`rq_variants`] must give.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// Accepted, compiles, and exits as the pre image.
    Same,
    /// The engine refuses (the round is not applied).
    Refused,
    /// Accepted and compiles, or refused; never an image that compiles and exits
    /// otherwise (the judge's case is listed as K3, not here).
    NoSilent,
}

/// One variant probe: its tag, its files, its policy and what clang must see.
type VariantCase = (&'static str, &'static [(&'static str, &'static str)], &'static str, Want);

/// WP-249's variant probes, per bug class of the brief (rung choice, inline and
/// unnamed views, `ViewSplit`, the X arm, partial-name claims), each judged by clang
/// 19 (compile and exit status) on the engine's image. One line per case on stderr.
#[test]
fn rq_variants() {
    let cases: &[VariantCase] = &[
        // Rung choice.
        (
            "rq_v_rung_global_written",
            &[(
                "m.cpp",
                "namespace legacy { namespace x { inline int f() { return 1; } } }\nint main() { return ::legacy::x::f() - 1; }\n",
            )],
            "",
            Want::Same,
        ),
        (
            "rq_v_rung_relative_component",
            &[(
                "m.cpp",
                "namespace legacy { namespace x { inline int f() { return 1; } } }\nnamespace legacy { inline int g() { return x::f() - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
            Want::Same,
        ),
        (
            "rq_v_rung_unqualified_mover",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nnamespace legacy { inline int g() { return f() - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
            Want::Same,
        ),
        // A directive's or alias's target is WP-245's (195-Ka §3.1): clang rejects.
        (
            "rq_v_rung_directive_at_file_scope",
            &[(
                "m.cpp",
                "namespace legacy { inline int f() { return 1; } }\nusing namespace legacy;\nint main() { return f() - 1; }\n",
            )],
            "",
            Want::NoSilent,
        ),
        (
            "rq_v_rung_alias_at_file_scope",
            &[(
                "m.cpp",
                "namespace legacy { namespace x { inline int f() { return 1; } } }\nnamespace L = legacy::x;\nint main() { return L::f() - 1; }\n",
            )],
            "",
            Want::NoSilent,
        ),
        // Inline and unnamed views.
        (
            "rq_v_inline_view_unwritten",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nnamespace legacy { inline int g() { return f() - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
            Want::Refused,
        ),
        (
            "rq_v_inline_view_written",
            &[(
                "m.cpp",
                "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nint main() { return legacy::v1::f() - 1; }\n",
            )],
            "",
            Want::Same,
        ),
        (
            "rq_v_inline_only_overload",
            &[(
                "m.cpp",
                "namespace legacy { namespace a { inline int f(int) { return 1; } inline namespace v1 { inline int f(long) { return 2; } inline int k() { return f(1); } } } }\nnamespace legacy { inline int g() { return a::v1::k(); } }\nint main() { return legacy::g() - 2; }\n",
            )],
            "stay legacy::g\n",
            Want::NoSilent,
        ),
        (
            "rq_v_unnamed_view",
            &[(
                "m.cpp",
                "namespace legacy { namespace { inline int h() { return 3; } } }\nnamespace legacy { inline int g() { return h() - 3; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
            Want::Refused,
        ),
        // Two directives nominate `p` and `q`, both holding an `f`; the call is not
        // dependent, so Kiln's answer is the selected overload and P0 spells it
        // (ViewSplit fires only for a dependent set: `relocate_requalify`'s
        // `rq_view_split_claim_refuses_dependent_set`).
        (
            "rq_v_two_directive_views_call_selects_one",
            &[(
                "m.cpp",
                "namespace legacy { namespace p { inline int f(int) { return 1; } } namespace q { inline int f(long) { return 2; } } }\nnamespace legacy { using namespace p; using namespace q; inline int g() { return f(1) - 1; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
            Want::NoSilent,
        ),
        // The X arm.
        (
            "rq_v_x_crossing",
            &[(
                "m.cpp",
                "#define NS legacy\nnamespace legacy { inline int f() { return 1; } }\nint main() { return NS::f() - 1; }\n",
            )],
            "",
            Want::Refused,
        ),
        // The same with the call choosing `q::f(long)`.
        (
            "rq_v_two_directive_views_call_selects_one_long",
            &[(
                "m.cpp",
                "namespace legacy { namespace p { inline int f(int) { return 1; } } namespace q { inline int f(long) { return 2; } } }\nnamespace legacy { using namespace p; using namespace q; inline int g() { return f(1L) - 2; } }\nint main() { return legacy::g(); }\n",
            )],
            "stay legacy::g\n",
            Want::NoSilent,
        ),
        // A relative qualifier below the root, found on the other side (two views).
        (
            "rq_v_rung_relative_detail_dep",
            &[
                (
                    "dep/d.h",
                    "namespace legacy { namespace detail { inline int dep() { return 3; } } }\n",
                ),
                (
                    "m.cpp",
                    "#include \"d.h\"\nnamespace legacy { inline int g() { return detail::dep() - 3; } }\nint main() { return legacy::g(); }\n",
                ),
            ],
            "",
            Want::NoSilent,
        ),
        // A name written in a macro argument is a tier-1 claim site (WP-366,
        // `spec/migrate.md` §11.8, `spec/landed/migrate/WP-366.md`): respelled
        // where it is written.
        (
            "rq_v_x_macro_arg_is_file_text",
            &[(
                "m.cpp",
                "#define CALL(e) (e)\nnamespace legacy { inline int f() { return 1; } }\nint main() { return CALL(legacy::f()) - 1; }\n",
            )],
            "",
            Want::Same,
        ),
        // Partial-name claims: template arguments and members after the anchor.
        (
            "rq_v_partial_template_args",
            &[(
                "m.cpp",
                "namespace legacy { struct Y { int v = 2; }; template <class T> struct X { T t; }; }\nint main() { legacy::X<legacy::Y> x; return x.t.v - 2; }\n",
            )],
            "",
            Want::Same,
        ),
        (
            "rq_v_partial_static_member",
            &[(
                "m.cpp",
                "namespace legacy { struct S { static constexpr int v = 4; }; }\nint main() { return legacy::S::v - 4; }\n",
            )],
            "",
            Want::Same,
        ),
        (
            "rq_v_partial_nested_type",
            &[(
                "m.cpp",
                "namespace legacy { struct S { struct N { int k = 5; }; }; }\nint main() { legacy::S::N n; return n.k - 5; }\n",
            )],
            "",
            Want::Same,
        ),
    ];
    let mut bad = Vec::new();
    for &(tag, files, policy, want) in cases {
        let done = converge(tag, files, &one("m.cpp"), policy);
        let e = engine(&done);
        let (pre, post) = case_exits(&done, &["m.cpp"]);
        let post = post.filter(|_| e.accepted);
        let got = if e.accepted {
            format!("accepted clang_ok={} exit pre={pre:?} post={post:?}", e.clang_ok)
        } else {
            format!("refused {:?}", e.refusals)
        };
        eprintln!("variant {tag}: {got}\n{}", engine_text(&done, "m.cpp"));
        let ok = match want {
            Want::Same => e.accepted && e.clang_ok && post == pre,
            Want::Refused => !e.accepted,
            Want::NoSilent => !e.accepted || !e.clang_ok || post == pre,
        };
        if !ok {
            bad.push(format!("{tag} (want {want:?}): {got}\n{}", engine_text(&done, "m.cpp")));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// WP-291: a sibling rename preserves the value of the variable-template
/// specialization and access from the qualified friend.
#[test]
fn wp291_render_inline_sibling_template_qualifiers() {
    const PRE: &str =
        include_str!("../../slip_cli/tests/verify_wrong_images/wp291_inline_sibling.cpp");
    let expected =
        PRE.replace("inline namespace I {", "inline namespace J {").replace("I::", "J::");
    let tag = "wp291-render-inline-sibling";
    let rule = MigrateRule::parse("N::I", "N::J").unwrap();
    let obs = one("m.cpp");
    let done = converge_fx(tag, Fixture::build_rule(tag, &rule, &[("m.cpp", PRE)], &obs), "");
    let image = engine(&done);
    assert!(image.accepted && image.edited && image.clang_ok, "{}", done.summary());
    assert_eq!(std::fs::read_to_string(image.dir.join("m.cpp")).unwrap(), expected);
    assert_eq!(engine_exit(oracle::oracle(), &done), Some(0));
    if verify_target() {
        assert_eq!(image.verified, Some(true), "{}", done.summary());
    }
}

/// WP-291: Kiln WP-4290 resolves the injected member of the anonymous union.
/// The writer keeps that qualifier. Verify must reject the image with the
/// same missing-namespace diagnostic as Clang.
#[test]
fn wp291_render_qualified_anonymous_union_member_is_not_parsed() {
    const PRE: &str =
        include_str!("../../slip_cli/tests/verify_wrong_images/wp291_anonymous_union.cpp");
    let expected = PRE.replace("namespace legacy", "namespace acme");
    let done = converge("wp291-render-anonymous-union", &[("m.cpp", PRE)], &one("m.cpp"), "");
    let image = engine(&done);
    assert!(image.accepted && image.edited && !image.clang_ok, "{}", done.summary());
    assert_eq!(std::fs::read_to_string(image.dir.join("m.cpp")).unwrap(), expected);
    let shared = image.shared.as_ref().unwrap();
    let [(false, diagnostic)] = shared.compiles.as_slice() else {
        panic!("expected one Clang rejection: {:?}", shared.compiles);
    };
    assert!(
        diagnostic.contains("m.cpp:3:18: error: use of undeclared identifier 'legacy'"),
        "{diagnostic}"
    );
    if verify_target() {
        let Some((verify_cli::Outcome::Rejected(rejection), work)) = &shared.outcome else {
            panic!("expected one verify rejection: {:?}", shared.outcome);
        };
        assert_eq!(rejection.lines, ["observers not_parsed=1", "verdict not_verified"]);
        let report =
            slip_model::json::parse(&std::fs::read(work.join("rep.json")).unwrap()).unwrap();
        let [row] = report.get("not_verified").and_then(slip_model::json::Value::as_array).unwrap()
        else {
            panic!("expected one observer rejection: {report:?}");
        };
        assert_eq!(
            row.get("message").and_then(slip_model::json::Value::as_str),
            Some("m.cpp:3:18: use of undeclared identifier 'legacy'")
        );
    }
}

/// The ordinary definition set includes the scalar overloads and the enum
/// template, even though ADL is still available when the caller instantiates.
#[test]
fn wp316_dependent_lookup_keeps_all_ordinary_candidates() {
    let src = "namespace legacy { namespace sys {
enum class Code { A };
constexpr int flip(int v) { return v + 1; }
constexpr long flip(long v) { return v + 2; }
template<class T> constexpr auto flip(T v) -> decltype(T::A) { return v; }
template<class T> constexpr T swap(T v) { return flip(v); }
int unrelated() { return 42; }
} }
static_assert($(legacy::sys::swap)(1) == 2);
static_assert($(legacy::sys::swap)(1L) == 3);
static_assert($(legacy::sys::swap)($(legacy::sys::Code)::A) == $(legacy::sys::Code)::A);
";
    let files = [("t.cpp", src)];
    let observers = [("t.cpp", &[][..])];
    for (tag, policy) in
        [("wp316_swap_split", "stay legacy::sys::swap"), ("wp316_swap_all_movers", "")]
    {
        let got = run(tag, &files, &observers, policy);
        let stayed = !policy.is_empty();
        for name in ["legacy::sys::flip(int)", "legacy::sys::flip(long)"] {
            assert_eq!(got.reasons(name), if stayed { vec![StayReason::S6Pin] } else { vec![] });
        }
        assert_eq!(got.stays("legacy::sys::swap"), stayed, "{}", got.summary());
        assert!(!got.stays("legacy::sys::unrelated"), "{}", got.summary());
    }
}

/// The variable-template instantiation has no text of its own. Its
/// written pattern is in the stayer segment and supplies its placement.
#[test]
fn wp316_wrapped_variable_template_places_its_implicit_instance() {
    let src = "namespace legacy {
namespace detail { template<class T> static constexpr bool trait = true; }
int other() { return 7; }
}
static_assert(legacy::detail::trait<int>);
";
    let got = run(
        "wp316_wrapped_variable_template",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::detail::trait",
    );
    assert!(engine(&got).accepted && engine(&got).clang_ok, "{}", got.summary());
    assert!(!got.stays("legacy::other()"), "{}", got.summary());
    assert!(post_of(&got, "t.cpp").contains("static_assert(legacy::detail::trait<int>);"));
    if verify_target() {
        let verdict = engine(&got)
            .shared
            .as_ref()
            .and_then(|outcome| outcome.outcome.as_ref())
            .map(|(verdict, _)| verdict);
        assert!(matches!(verdict, Some(verify_cli::Outcome::Verified)), "{verdict:?}");
    }
}

/// A dependent template-id without function arguments still has ordinary
/// lookup. A pin propagates in either direction through both callers.
#[test]
fn wp316_single_ordinary_candidate_propagates_stays_to_fixed_point() {
    let src = "namespace legacy { namespace numbers {
template<class T> constexpr int width() { return sizeof(T); }
template<class T> constexpr int rounded() { return width<T>(); }
template<class T> constexpr int adjusted() { return rounded<T>(); }
int unrelated() { return 42; }
} }
static_assert($(legacy::numbers::adjusted)<char>() == 1);
";
    for (tag, pinned, peer) in [
        ("wp316_width_from_holder", "adjusted", "width"),
        ("wp316_width_from_candidate", "width", "adjusted"),
    ] {
        let got = run(
            tag,
            &[("t.cpp", src)],
            &[("t.cpp", &[])],
            &format!("stay legacy::numbers::{pinned}"),
        );
        for name in [peer, "rounded"] {
            assert_eq!(
                got.reasons(&format!("legacy::numbers::{name}")),
                [StayReason::S6Pin],
                "{}",
                got.summary(),
            );
        }
        assert!(!got.stays("legacy::numbers::unrelated"), "{}", got.summary());
    }
}

/// The dependent call is in a local initializer. Its holder is the owning
/// function. Both definition-time function-template candidates follow it.
#[test]
fn wp316_endian_read_local_initializer_preserves_both_candidates() {
    let got = run(
        "wp316_endian_read",
        &[(
            "t.cpp",
            "namespace legacy { namespace endian {
template<class T, unsigned Align> constexpr T read(int *p) { return *p + Align; }
template<class T, unsigned Align> constexpr T read(long *p) { return *p - Align; }
template<class T, unsigned Align, class P> constexpr T readNext(P p) {
    auto result = read<T, Align>(p);
    return result;
}
int unrelated() { return 42; }
} }
constexpr bool check() {
    int x = 4;
    long y = 4;
    return $(legacy::endian::readNext)<int, 1>(&x) == 5
        && $(legacy::endian::readNext)<int, 1>(&y) == 3;
}
static_assert(check());
",
        )],
        &[("t.cpp", &[])],
        "stay legacy::endian::readNext",
    );
    assert_eq!(got.reasons("legacy::endian::readNext"), [StayReason::S3Policy]);
    assert_eq!(
        got.out.stay_set.entries.iter().filter(|e| e.reasons == [StayReason::S6Pin]).count(),
        2,
        "{}",
        got.summary(),
    );
    assert!(!got.stays("legacy::endian::unrelated"), "{}", got.summary());
}

#[test]
fn wp316_bitmask_keeps_ordinary_helper_with_its_staying_template() {
    let got = run(
        "wp316_bitmask",
        &[(
            "t.cpp",
            "namespace legacy {
constexpr unsigned nextPowerOfTwo(unsigned n) { return n * 2; }
template<class E> struct Largest { static constexpr unsigned value = E::limit; };
namespace detail {
template<class E> constexpr unsigned mask() {
    return nextPowerOfTwo(Largest<E>::value) - 1;
}
}
enum Bits { limit = 4 };
int unrelated() { return 42; }
}
static_assert($(legacy::detail::mask)<$(legacy::Bits)>() == 7);
",
        )],
        &[("t.cpp", &[])],
        "stay legacy::detail::mask\nstay legacy::Largest",
    );
    assert_eq!(
        got.reasons("legacy::nextPowerOfTwo(unsigned int)"),
        [StayReason::S6Pin],
        "{}",
        got.summary()
    );
    assert!(!got.stays("legacy::unrelated"), "{}", got.summary());
}

/// WP-346 (`spec/migrate.md` §2.2, kind 35): a staying class template finds
/// its helper through a block-scope using-directive in a member function. No
/// observer instantiates it, and the arguments are built-in, so ADL cannot find
/// the helper at instantiation. The helper and the template stay together,
/// whichever end is pinned.
#[test]
fn wp346_block_scope_directive_keeps_definition_candidate_with_template() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
template<class T> struct Map {
    static constexpr int grow() { using namespace impl; return distribute(T::size); }
};
int unrelated() { return 42; }
}
";
    for (tag, pinned, peer) in [
        ("wp346_directive_from_template", "legacy::Map", "legacy::impl::distribute(int)"),
        ("wp346_directive_from_candidate", "legacy::impl::distribute", "legacy::Map"),
    ] {
        let got = run(tag, &[("t.cpp", src)], &[("t.cpp", &[])], &format!("stay {pinned}"));
        assert_eq!(got.reasons(peer), [StayReason::S6Pin], "{}", got.summary());
        assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    }
    let got = run("wp346_directive_all_movers", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    assert!(!got.stays("legacy::Map"), "{}", got.summary());
    assert!(!got.stays("legacy::impl::distribute(int)"), "{}", got.summary());
}

/// WP-346: the directive is at namespace scope under `--from`, so it is
/// content-keyed and stays. The candidate it makes visible to the staying
/// template's definition and the template stay with it (kind 7's `ord_udir`).
#[test]
fn wp346_namespace_scope_directive_keeps_candidate_and_holder() {
    let src =
        "namespace legacy { namespace impl { constexpr int distribute(int n) { return n + 1; } } }
namespace legacy { namespace detail {
using namespace impl;
template<class T> constexpr int grow() { return distribute(T::size); }
} }
namespace legacy { int unrelated() { return 42; } }
";
    let got = run("wp346_namespace_directive", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    assert_eq!(got.reasons("legacy::impl::distribute(int)"), [StayReason::S4Adl]);
    assert_eq!(got.reasons("legacy::detail::grow"), [StayReason::S4Adl], "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    assert!(got.rounds.iter().all(Vec::is_empty), "{}", got.summary());
}

/// WP-346, as WP-406 (`spec/landed/migrate/WP-406.md`) changes it: a template
/// outside `--from` finds the candidate through a file-scope directive, which U1
/// pairs or retargets. The route reaches the candidate on either side, so the
/// candidate is not tied to the template (it was an S6 seed before) and moves.
#[test]
fn wp346_file_scope_directive_leaves_candidate_to_u1_for_outside_template() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
int unrelated() { return 42; }
}
using namespace legacy::impl;
template<class T> constexpr int grow() { return distribute(T::size); }
";
    let got = converge("wp346_file_directive", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    assert!(!got.stays("legacy::impl::distribute(int)"), "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    let e = engine(&got);
    assert!(e.accepted && e.clang_ok, "{:?}\n{}", e.refusals, got.summary());
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", engine_text(&got, "t.cpp"));
    }
}

/// WP-346 (`spec/migrate.md` §2.2, kind 7): client code that compares two
/// `Object`s finds `operator!=` by argument-dependent lookup in the class's
/// namespace alone, and no observer here uses it. The operator stays with its
/// staying class, and both move together otherwise. A staying operator no
/// longer holds its class: that reach is forward-only and reported lost (WP-407).
#[test]
fn wp346_non_member_operator_stays_with_its_associated_class() {
    let src = "namespace legacy { namespace json {
struct Object { int v; };
inline bool operator!=(const $(legacy::json::Object) &l, const $(legacy::json::Object) &r) { return l.v != r.v; }
enum class Bits { a = 1 };
constexpr Bits operator|(Bits l, Bits r) { return Bits(int(l) | int(r)); }
int unrelated() { return 42; }
} }
";
    let op = "legacy::json::operator!=";
    let or = "legacy::json::operator|";
    let got = run(
        "wp346_operator_class_stays",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::Object\nstay legacy::json::Bits",
    );
    assert_eq!(got.reasons(op), [StayReason::S4Adl], "{}", got.summary());
    assert_eq!(got.reasons(or), [StayReason::S4Adl], "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
    let got =
        run("wp346_operator_stays", &[("t.cpp", src)], &[("t.cpp", &[])], &format!("stay {op}"));
    assert!(!got.stays("legacy::json::Object"), "{}", got.summary());
    assert!(got.out.adl_reach_lost.iter().any(|r| r.from_name == "legacy::json::Object"));
    assert!(!got.stays("legacy::json::Bits"), "{}", got.summary());
    let got = run("wp346_operator_all_movers", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    for name in [op, or, "legacy::json::Object", "legacy::json::Bits"] {
        assert!(!got.stays(name), "{name}: {}", got.summary());
    }
}

/// WP-346: only the classes of the operator's own namespace bring it. A
/// stream class in the enclosing namespace does not hold the operator; the
/// value class does. A friend declaration in the class already ties a
/// friend-first operator, and a hidden friend is the class's own text.
#[test]
fn wp346_operator_is_held_by_the_bringers_of_its_own_namespace() {
    let src = "namespace legacy {
struct Stream { int n; };
namespace json {
struct Value { int v; };
inline $(legacy::Stream) &operator<<($(legacy::Stream) &s, const Value &v) { s.n += v.v; return s; }
struct Array { int n; friend bool operator==(const Array &l, const Array &r) { return l.n == r.n; } };
int unrelated() { return 42; }
} }
";
    let op = "legacy::json::operator<<";
    let got =
        run("wp346_operator_stream", &[("t.cpp", src)], &[("t.cpp", &[])], "stay legacy::Stream");
    assert!(!got.stays(op), "{}", got.summary());
    let got = run(
        "wp346_operator_value",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::Value",
    );
    assert_eq!(got.reasons(op), [StayReason::S4Adl], "{}", got.summary());
    assert!(!got.stays("legacy::Stream"), "{}", got.summary());
    assert!(!got.stays("legacy::json::Array"), "{}", got.summary());
}

/// WP-346, on Kiln's record since WP-356: a parameter written as a template-id
/// of a class template of the operator's namespace names a class of that
/// namespace in every specialisation, and Kiln's associated set of the
/// dependent type gives the class template as its bringer (`spec/ast.md` §29.2,
/// Kiln WP-4808). The class template brings the operator: the two stay
/// together, or move together; a staying operator no longer holds it (WP-407).
/// A concrete parameter of the operator's namespace still holds it.
#[test]
fn wp346_operator_template_of_a_class_template_is_held_by_it() {
    let src = "namespace legacy {
template<class T> struct Box { T v; };
template<class T> bool operator!=(const $(legacy::Box)<T> &l, const $(legacy::Box)<T> &r) {
    return l.v != r.v;
}
struct Tag {};
template<class T> bool operator==(const $(legacy::Box)<T> &l, Tag) { return true; }
int unrelated() { return 42; }
}
";
    let got = run(
        "wp346_operator_template",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::Box\nstay legacy::Tag",
    );
    assert_eq!(got.reasons("legacy::operator!="), [StayReason::S4Adl], "{}", got.summary());
    assert_eq!(got.reasons("legacy::operator=="), [StayReason::S4Adl], "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    let got = run(
        "wp346_operator_template_stays",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::operator!=",
    );
    assert!(!got.stays("legacy::Box"), "{}", got.summary());
    assert!(!got.stays("legacy::Tag"), "{}", got.summary());
    let got = run("wp346_operator_template_all_movers", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    for name in ["legacy::operator!=", "legacy::operator==", "legacy::Box", "legacy::Tag"] {
        assert!(!got.stays(name), "{name}: {}", got.summary());
    }
}

/// WP-356 (review 84r2 F5, second part; Kiln WP-4808, `spec/ast.md` §29.2): a
/// dependent template-id's own arguments are associated in every specialisation
/// ([basic.lookup.argdep]/3.2), so `Box<T>` as the argument of a class template of
/// another namespace brings the operator template, which stays with its staying
/// class template. It was a known limit of WP-346.
#[test]
fn wp356_class_template_in_a_template_argument_is_a_bringer() {
    let src = "namespace other { template<class T> struct W { T v; }; }
namespace legacy {
template<class T> struct Box { T v; };
template<class T> bool operator<(const other::W<$(legacy::Box)<T>> &l, int) { return true; }
int unrelated() { return 42; }
}
";
    let got = run(
        "wp346_operator_template_arg",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::Box",
    );
    assert_eq!(got.reasons("legacy::operator<"), [StayReason::S4Adl], "{}", got.summary());
}

/// WP-346: a parenthesized call has no argument-dependent lookup, and its route
/// through the template's block-scope `using namespace impl;` to a candidate in
/// editable text is held like any other: the candidate stays with the staying
/// template (kind 7 `h_ent`). The engine's image of the plan compiles.
#[test]
fn wp346_requalifiable_directive_call_is_held() {
    let src = "namespace legacy {
namespace impl { constexpr int distribute(int n) { return n + 1; } }
template<class T> struct Map {
    static constexpr int grow() { using namespace impl; return (distribute)(T::size); }
};
int unrelated() { return 42; }
}
";
    let got = converge(
        "wp346_requalifiable_directive_call",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::Map",
    );
    assert_eq!(
        got.reasons("legacy::impl::distribute(int)"),
        [StayReason::S4Adl],
        "{}",
        got.summary()
    );
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    let e = engine(&got);
    assert!(e.clang_ok, "{}", got.summary());
    assert_ne!(e.verified, Some(false), "{}", got.summary());
}

/// WP-346: the same parenthesized call over an overload set is dependent, so it
/// is a definition lookup (kind 35) whose route passes through the block-scope
/// directive in the template's own text: both candidates stay with the staying
/// template, and the engine's image compiles.
#[test]
fn wp346_requalifiable_dependent_directive_call_is_held() {
    let src = "namespace legacy {
namespace impl {
constexpr int distribute(int n) { return n + 1; }
constexpr int distribute(long n) { return int(n) + 2; }
}
template<class T> struct Map {
    static constexpr int grow() { using namespace impl; return (distribute)(T::size); }
};
int unrelated() { return 42; }
}
";
    let got = converge(
        "wp346_requalifiable_dependent_directive_call",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::Map",
    );
    for name in ["legacy::impl::distribute(int)", "legacy::impl::distribute(long)"] {
        assert_eq!(got.reasons(name), [StayReason::S6Pin], "{name}: {}", got.summary());
    }
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    let e = engine(&got);
    assert!(e.clang_ok, "{}", got.summary());
    assert_ne!(e.verified, Some(false), "{}", got.summary());
}

/// WP-346: a dependent range-for keeps the `!=` that ordinary lookup found at the
/// template's definition, with no written token. Kiln records the statement's
/// implicit calls as token-less pattern rows with complete routes (`spec/ast.md`
/// §18.15, Kiln WP-4786), which kind 7 reads like any other: a staying class whose
/// constructor template iterates a range keeps `operator!=` with it. The
/// operator no longer keeps its class, whose reach is forward-only (WP-407).
/// Moving the operator alone changes the constructor's lookup, which verify
/// reports as `changed`.
#[test]
fn wp346_range_for_definition_operator_stays_with_its_template() {
    let src = "namespace legacy { namespace json {
struct Object { int v; };
inline bool operator!=(const $(legacy::json::Object) &l, const $(legacy::json::Object) &r) { return l.v != r.v; }
struct Array {
    int n = 0;
    template<class C> explicit Array(const C &c) { for (const auto &x : c) n += x; }
};
int unrelated() { return 42; }
} }
";
    let op = "legacy::json::operator!=";
    let got = run(
        "wp346_range_for_template_stays",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        "stay legacy::json::Array",
    );
    assert_eq!(got.reasons(op), [StayReason::S4Adl], "{}", got.summary());
    assert!(!got.stays("legacy::json::Object"), "{}", got.summary());
    assert!(!got.stays("legacy::json::unrelated()"), "{}", got.summary());
    let got = run(
        "wp346_range_for_operator_stays",
        &[("t.cpp", src)],
        &[("t.cpp", &[])],
        &format!("stay {op}"),
    );
    assert_eq!(got.reasons("legacy::json::Array"), [StayReason::S4Adl], "{}", got.summary());
    let got = run("wp346_range_for_all_movers", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    for name in [op, "legacy::json::Object", "legacy::json::Array"] {
        assert!(!got.stays(name), "{name}: {}", got.summary());
    }
}

/// WP-346: a range-for candidate found through a using-directive is held by
/// Kiln's route for it (token-less pattern rows, `spec/ast.md` §18.15) when the
/// directive is a namespace-scope one under `--from` before a template under
/// `--from`, which stays with its candidate. WP-406
/// (`spec/landed/migrate/WP-406.md`): a file-scope `using namespace` before a
/// template outside `--from` (as `<mutex>` included after `using namespace
/// llvm;`) is U1's to pair or retarget, so the route is alive on both sides and
/// the candidate moves (it was an S4 stayer).
#[test]
fn wp346_range_for_candidate_through_a_directive_stays_or_is_paired() {
    let lib = "namespace legacy { namespace impl {
struct It { int v; };
inline bool operator!=($(legacy::impl::It) l, $(legacy::impl::It) r) { return l.v != r.v; }
} int unrelated() { return 42; } }
";
    let op = "legacy::impl::operator!=";
    let outside = format!(
        "{lib}using namespace legacy::impl;
template<class C> int sum(const C &c) {{ int n = 0; for (const auto &x : c) n += x; return n; }}
"
    );
    let got =
        converge("wp346_range_for_file_directive", &[("t.cpp", &outside)], &[("t.cpp", &[])], "");
    assert!(!got.stays(op), "{}", got.summary());
    assert!(!got.stays("legacy::unrelated()"), "{}", got.summary());
    let e = engine(&got);
    assert!(e.accepted && e.clang_ok, "{:?}\n{}", e.refusals, got.summary());
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", engine_text(&got, "t.cpp"));
    }
    let under = format!(
        "{lib}namespace legacy {{ namespace user {{
using namespace impl;
template<class C> int sum(const C &c) {{ int n = 0; for (const auto &x : c) n += x; return n; }}
}} }}
"
    );
    let got = converge("wp346_range_for_ns_directive", &[("t.cpp", &under)], &[("t.cpp", &[])], "");
    assert_eq!(got.reasons(op), [StayReason::S4Adl], "{}", got.summary());
    assert_eq!(got.reasons("legacy::user::sum"), [StayReason::S4Adl], "{}", got.summary());
}

/// WP-346: the specialisation that a use in `legacy` instantiates is no
/// definition, so an operator visible at that use neither refuses nor stays.
#[test]
fn wp346_range_for_of_an_instantiation_is_not_a_definition() {
    let src = "namespace other {
template<class L> int sum(L (&a)[2]) { int n = 0; for (auto &x : a) n += x.v; return n; }
}
namespace legacy {
struct A { int v; };
inline A operator*(A l, unsigned) { return l; }
int use() { A a[2]{}; return other::sum(a); }
}
";
    let got = run("wp346_range_for_instantiation", &[("t.cpp", src)], &[("t.cpp", &[])], "");
    for name in ["legacy::operator*", "legacy::A", "legacy::use()"] {
        assert!(!got.stays(name), "{name}: {}", got.summary());
    }
}

fn wp319_assert_directive_visibility_refused(done: &Done, source: &str) {
    let lo = source.find("using namespace ").unwrap();
    let e = engine(done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    assert_eq!(
        e.refusals,
        [format!("directive_visibility_unknown use.cpp+{lo}..{}", lo + "using".len())],
        "{}",
        done.summary()
    );
    let cc = oracle::oracle();
    let pre = done.fx.tree.root().join("zz_epre");
    for (main, flags) in &done.fx.observers {
        let flags: Vec<_> = flags.iter().map(String::as_str).collect();
        let (ok, stderr) = clang(cc, &pre, main, &flags);
        assert!(ok, "{main}: {stderr}");
    }
}

/// `DeltaAlgorithm`: the other observer's nested stayer cannot witness this
/// directive's old view. WP-255: Kiln's exact witnesses show that the one
/// lookup through it found `task`, which moves, so it is retargeted (it was
/// refused before Kiln's witnesses).
#[test]
fn wp319_directive_with_a_nested_stayer_in_another_observer_retargets() {
    let source = "#include \"shared.h\"\nusing namespace legacy;\nstatic_assert(task() == 7);\n";
    let files = [
        ("shared.h", "#pragma once\nnamespace legacy { constexpr int task() { return 7; } }\n"),
        ("use.cpp", source),
        ("other.cpp", "namespace legacy::other { int stays() { return 8; } }\n"),
    ];
    let done = converge(
        "wp319_unseen_stayer",
        &files,
        &[("use.cpp", &[]), ("other.cpp", &[])],
        "stay legacy::other::stays",
    );
    assert!(done.stays("legacy::other::stays"));
    assert!(!done.stays("legacy::task()"));
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "use.cpp");
    assert!(image.contains("\nusing namespace acme;\n"), "{image}");
    assert!(!image.contains("using namespace legacy;"), "{image}");
}

/// WP-255 (`KnownBitsTest.cpp:20`): the samples cannot show the stayers' view
/// before a translation-unit directive (the nested stayer is another observer's),
/// but Kiln's exact witnesses show that every lookup through it, the overloaded
/// operator's and the calls' included, found a declaration that moves: it is
/// retargeted, and the image compiles and runs as the pre-image does.
#[test]
fn wp255_known_bits_directive_retargets_on_exact_moving_witnesses() {
    let kb = "#pragma once
namespace legacy {
struct KnownBits { int v; };
constexpr KnownBits operator&(KnownBits a, KnownBits b) { return {a.v & b.v}; }
constexpr int width(KnownBits k) { return k.v; }
}
";
    let header = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy;
template <typename F> constexpr int forEach(F f) { return f(KnownBits{3}); }
}
";
    let source = "#include \"kbtest.h\"
using namespace legacy;
static_assert((KnownBits{6} & KnownBits{3}).v == 2);
static_assert(forEach([](KnownBits k) { return width(k); }) == 3);
int main() { return (KnownBits{6} & KnownBits{3}).v - 2; }
";
    let files = [
        ("kb.h", kb),
        ("kbtest.h", header),
        ("use.cpp", source),
        ("other.cpp", "namespace legacy::other { int stays() { return 8; } }\n"),
    ];
    let done = converge(
        "wp255_known_bits",
        &files,
        &[("use.cpp", &[]), ("other.cpp", &[])],
        "stay legacy::other::stays",
    );
    assert!(done.stays("legacy::other::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::KnownBits"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "use.cpp");
    assert!(image.contains("\nusing namespace ::acme;\n"), "{image}");
    assert!(!image.contains("using namespace legacy;"), "{image}");
    assert_eq!(case_exits(&done, &["use.cpp"]), (Some(0), Some(0)));
}

/// WP-255 review attack: a candidate the call did not select, a stayer declared
/// after the directive, is found through it. The directive cannot name the movers'
/// part alone, and the samples cannot show the stayers' view before it: refused.
#[test]
fn wp255_an_unselected_staying_candidate_keeps_the_refusal() {
    let source = "namespace legacy { constexpr int f(int) { return 7; } }
using namespace legacy;
namespace legacy { constexpr int f(long) { return 8; } }
static_assert(f(1) == 7);
";
    let files = [
        ("use.cpp", source),
        ("other.cpp", "namespace legacy::other { int stays() { return 8; } }\n"),
    ];
    let done = converge(
        "wp255_unselected_stayer",
        &files,
        &[("use.cpp", &[]), ("other.cpp", &[])],
        "stay legacy::other::stays\nstay legacy::f(long)\n",
    );
    assert!(done.stays("legacy::f(long)"), "{}", done.summary());
    assert!(!done.stays("legacy::f(int)"), "{}", done.summary());
    wp319_assert_directive_visibility_refused(&done, source);
}

/// WP-255 review finding: a lookup through the directive finds a namespace alias
/// declared under `--from` (`ls`). The movers' view precedes the directive (`g`),
/// and the samples cannot show the stayers' view before it (the nested stayer is
/// another observer's), so Kiln's witnesses decide. The exact witness is the alias,
/// which has no unit key (`spec/migrate.md` kind 21, `unkeyed`): the witnesses
/// cannot show that every lookup through the directive moves, and it is refused.
#[test]
fn wp255_a_witness_alias_keeps_the_refusal() {
    let source = "namespace legacy {
constexpr int g() { return 1; }
namespace sub { constexpr int f() { return 7; } }
namespace ls = legacy::sub;
}
using namespace legacy;
static_assert(ls::f() == 7);
";
    let files = [
        ("use.cpp", source),
        ("other.cpp", "namespace legacy::other { int stays() { return 8; } }\n"),
    ];
    let done = converge(
        "wp255_witness_alias",
        &files,
        &[("use.cpp", &[]), ("other.cpp", &[])],
        "stay legacy::other::stays",
    );
    assert!(done.stays("legacy::other::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::sub::f()"), "{}", done.summary());
    wp319_assert_directive_visibility_refused(&done, source);
}

/// WP-266 (`Atomic.cpp`): the nominee's only opening before the directive holds a
/// nested namespace, so no direct member gives the movers' view; the moving member
/// below it declared before the directive does. Kiln's exact witnesses show that
/// every lookup through it (the definitions' `sys::` qualifiers, the call) found a
/// declaration that moves: retargeted, and the image compiles and runs as the
/// pre-image does (it was refused before).
#[test]
fn wp266_a_nested_movers_view_retargets_on_exact_moving_witnesses() {
    let header = "#pragma once
namespace legacy { namespace sys { constexpr int cas(int v) { return v; } int fence(); } }
";
    let source = "#include \"atomic.h\"
using namespace legacy;
int sys::fence() { return sys::cas(3) - 3; }
int main() { return sys::fence(); }
";
    let files = [
        ("atomic.h", header),
        ("use.cpp", source),
        ("other.cpp", "namespace legacy::other { int stays() { return 8; } }\n"),
    ];
    let done = converge(
        "wp266_nested_view",
        &files,
        &[("use.cpp", &[]), ("other.cpp", &[])],
        "stay legacy::other::stays",
    );
    assert!(done.stays("legacy::other::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::sys::fence()"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "use.cpp");
    assert!(image.contains("\nusing namespace acme;\n"), "{image}");
    assert!(!image.contains("using namespace legacy;"), "{image}");
    assert_eq!(case_exits(&done, &["use.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{image}\n{}", done.summary());
    }
}

/// WP-266 review attack: in one observer a member below the nominee that stays is
/// declared before the shared directive, so the old nomination still names a part
/// that stays there; the other observer has only the nested mover before it. The
/// nested movers' view needs every observer, so the directive stays refused: with
/// the stayer in the namespace the lookups use (`sys`, which Kiln's witnesses also
/// show does not wholly move) and in a sibling they do not use (`other`, where the
/// witnesses all move and the nested sample alone decides).
#[test]
fn wp266_a_nested_stayer_before_the_directive_keeps_the_refusal() {
    let atomic = "#pragma once\nnamespace legacy { namespace sys { constexpr int cas(int v) { return v; } } }\n";
    let dir = "#pragma once
#include \"atomic.h\"
using namespace legacy;
constexpr int twice(int v) { return sys::cas(v) * 2; }
";
    for ns in ["sys", "other"] {
        let keep = format!(
            "#pragma once\nnamespace legacy {{ namespace {ns} {{ constexpr int keep() {{ return 0; }} }} }}\n"
        );
        let a = format!(
            "#include \"keep.h\"\n#include \"dir.h\"\nint main() {{ return twice(0) + legacy::{ns}::keep(); }}\n"
        );
        let files = [
            ("atomic.h", atomic),
            ("keep.h", keep.as_str()),
            ("dir.h", dir),
            ("a.cpp", a.as_str()),
            ("b.cpp", "#include \"dir.h\"\nint main() { return twice(0); }\n"),
        ];
        let stayer = format!("legacy::{ns}::keep()");
        let done = converge(
            &format!("wp266_nested_stayer_{ns}"),
            &files,
            &[("a.cpp", &[]), ("b.cpp", &[])],
            &format!("stay {stayer}"),
        );
        assert!(done.stays(&stayer), "{}", done.summary());
        let e = engine(&done);
        let lo = dir.find("using namespace").unwrap();
        assert!(!e.accepted && !e.edited, "{ns}: {}", done.summary());
        assert_eq!(
            e.refusals,
            [format!("directive_visibility_unknown dir.h+{lo}..{}", lo + "using".len())],
            "{ns}: {}",
            done.summary()
        );
    }
}

/// `AMDGPUMetadata`: finding a unit below the nominated parent does not say
/// which openings the observer reaches before the directive. WP-266: the mover
/// below it declared before the directive does (its opening of the nominee
/// precedes it), and Kiln's exact witnesses show that every lookup through both
/// directives found a declaration that moves: retargeted (it was refused before).
#[test]
fn wp319_an_unproved_parent_view_retargets_on_a_nested_movers_view() {
    let source = "namespace legacy::Parent::Child {
constexpr int mover() { return 7; }
}
using namespace legacy::Parent;
using namespace legacy::Parent::Child;
static_assert(Child::mover() == 7);
static_assert(mover() == 7);
";
    let done = converge("wp319_nested_mover", &[("use.cpp", source)], &[("use.cpp", &[])], "");
    assert!(!done.stays("legacy::Parent::Child::mover()"));
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok && e.refusals.is_empty(), "{}", done.summary());
    let image = engine_text(&done, "use.cpp");
    assert!(image.contains("\nusing namespace acme::Parent;\n"), "{image}");
    assert!(!image.contains("legacy"), "{image}");
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{image}\n{}", done.summary());
    }
}

/// WP-319 review: the observer's own earlier nested stayer opens `legacy`
/// even though its directive only finds a unit that moves. WP-343
/// (`spec/landed/migrate/WP-343.md`): the directive is paired behind its guard,
/// so the use through it is kept and verify sees both nominations.
#[test]
fn wp320_directive_uses_an_earlier_nested_stayer_in_its_observer() {
    let source = "namespace legacy::sys { int stays(); }
namespace legacy::sys2 { constexpr int mover() { return 7; } }
using namespace legacy;
static_assert(sys2::mover() == 7);
int main() { return sys2::mover() == 7 ? 0 : 1; }
";
    let done = converge(
        "wp320_earlier_nested_stayer",
        &[("use.cpp", source)],
        &one("use.cpp"),
        "stay legacy::sys::stays",
    );
    assert!(done.stays("legacy::sys::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::sys2::mover()"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "use.cpp");
    assert!(
        image.contains("using namespace legacy; namespace acme { } using namespace ::acme;\n"),
        "{image}"
    );
    assert!(image.contains("static_assert(sys2::mover() == 7);"), "{image}");
    assert_eq!(case_exits(&done, &["use.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|shared| shared.outcome.as_ref());
        assert!(matches!(outcome, Some((verify_cli::Outcome::Verified, _))), "{outcome:?}");
    }
}

/// The stayer declared after the directive cannot witness its old view. WP-266:
/// the nested mover before it is the movers' view, and Kiln's exact witnesses show
/// that the one lookup through it found a namespace that moves, but the translation
/// unit declares a stayers' part of `legacy` after it (`legacy::sys`): retargeted,
/// it would name only the movers' part, a dropped nomination verify reports. It is
/// refused and its movers pinned, as before the nested movers' view.
#[test]
fn wp320_a_nested_stayer_declared_later_keeps_the_refusal() {
    let source = "namespace legacy::sys2 { constexpr int mover() { return 7; } }
using namespace legacy;
namespace legacy::sys { int stays(); }
static_assert(sys2::mover() == 7);
";
    let done = converge(
        "wp320_late_nested_stayer",
        &[("use.cpp", source)],
        &one("use.cpp"),
        "stay legacy::sys::stays",
    );
    assert!(done.stays("legacy::sys::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::sys2::mover()"), "{}", done.summary());
    wp319_assert_directive_visibility_refused(&done, source);
}

/// WP-266 (`KnownBitsTest.h`, qualified uses only): a directive in an unnamed
/// namespace reaches only movers, and the movers' view is before it, so U1 would
/// retarget it. The translation unit then reopens `legacy` in a read-only header that
/// stays: the retargeted directive would name only the movers' part, a dropped
/// nomination verify reports. WP-266 refused it at the directive, pinning the movers.
/// WP-267 pairs it behind an old-root stub Kiln certifies (`pair_stubbed`): the
/// image keeps `using namespace legacy;`, adds `using namespace ::acme;`, and
/// declares `legacy` before the unnamed namespace, so it moves, clang accepts it,
/// and it exits as its pre image.
#[test]
fn wp266_a_later_staying_opening_pairs_the_directive_behind_a_stub() {
    let kb = "#pragma once
namespace legacy {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
}
";
    let header = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"dep/late.h\"
int main() { return f(legacy::APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files = [
        ("kb.h", kb),
        ("kbtest.h", header),
        ("dep/late.h", "#pragma once\nnamespace legacy { constexpr int stays() { return 2; } }\n"),
        ("use.cpp", source),
    ];
    let done = converge("wp266_late_opening", &files, &[("use.cpp", &[])], "");
    assert!(!done.stays("legacy::APInt"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{:?}\n{}", e.refusals, t1_images(&done));
    assert!(e.refusals.is_empty() && e.pins.is_empty(), "{:?} {:?}", e.refusals, e.pins);
    let post = engine_text(&done, "kbtest.h");
    let stubbed = "namespace legacy { } namespace {\n\
                   using namespace legacy; using namespace ::acme;\n";
    assert!(post.contains(stubbed), "{post}");
    let (pre, post) = case_exits(&done, &["use.cpp"]);
    assert!(pre.is_some() && pre == post, "exit pre={pre:?} post={post:?}");
}

/// WP-266 (`relocate_requalify`'s `rq_step_after_namespace_outside_root_read_from_out`):
/// `using namespace ::legacy;` in `x` follows only a nested namespace of `legacy`,
/// whose member moves, and everything moves. The nested movers' view retargets it
/// (it was refused): `x::a::gm` keeps its meaning through the image directive, the
/// image runs as the pre-image does, and verify accepts it.
#[test]
fn wp266_a_whole_move_nested_view_retargets_a_namespace_scope_directive() {
    let source = "namespace legacy { namespace a { inline int gm() { return 1; } } }
namespace x { using namespace ::legacy; }
namespace legacy { inline int h() { return x::a::gm(); } }
int main() { return legacy::h(); }
";
    let done = converge("wp266_whole_nested", &[("a.cpp", source)], &[("a.cpp", &[])], "");
    wp266_assert_whole_move(&done, "a.cpp", "using namespace ::acme;", (Some(1), Some(1)));
}

/// WP-266 (`relocate_requalify`'s `rq_unqualified_udir_hold_gap_counted`): a
/// translation-unit `using namespace legacy;` follows only `legacy::det` and
/// `legacy`'s own `using namespace det;`, and everything moves. The nested movers'
/// view retargets it, so the unqualified `g()` keeps its meaning through the image
/// directive and `acme`'s moved `using namespace det;`; verify accepts the image.
#[test]
fn wp266_a_whole_move_nested_view_retargets_a_directive_with_a_nested_route() {
    let source =
        "namespace legacy { namespace det { inline int g() { return 1; } } using namespace det; }
using namespace legacy;
int u() { return g(); }
namespace legacy { inline int k() { return g(); } }
int main() { return u() + legacy::k() - 2; }
";
    let done = converge("wp266_whole_route", &[("a.cpp", source)], &[("a.cpp", &[])], "");
    wp266_assert_whole_move(&done, "a.cpp", "\nusing namespace acme;\n", (Some(0), Some(0)));
}

/// A whole move whose directive the nested movers' view retargets: edited, clang
/// accepts, no refusal, `rel` holds `directive` and no `legacy`, the exits are
/// `exits`, and verify accepts it.
fn wp266_assert_whole_move(
    done: &Done,
    rel: &str,
    directive: &str,
    exits: (Option<i32>, Option<i32>),
) {
    let e = engine(done);
    assert!(e.accepted && e.edited && e.clang_ok && e.refusals.is_empty(), "{}", done.summary());
    let image = engine_text(done, rel);
    assert!(image.contains(directive) && !image.contains("legacy"), "{image}");
    assert_eq!(case_exits(done, &[rel]), exits, "{image}");
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{image}");
    }
}

/// The image of a directive the nested movers' view retargets (WP-266): edited,
/// clang accepts it, no refusal, `use.cpp` nominates `acme` and never `legacy`, and
/// verify accepts it.
fn wp266_assert_retargeted(done: &Done) {
    let e = engine(done);
    assert!(e.accepted && e.edited && e.clang_ok && e.refusals.is_empty(), "{}", done.summary());
    let image = engine_text(done, "use.cpp");
    assert!(image.contains("\nusing namespace acme;\n"), "{image}");
    assert!(!image.contains("using namespace legacy;"), "{image}");
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{image}");
    }
}

/// WP-266 F2, Kiln request (directive witnesses, `UnresolvedName`; the survey test
/// `wp266_kiln_gap_lambda_capture_anchor_row_is_an_unresolved_name` pins the record):
/// the fixture of `wp319_directive_with_a_nested_stayer_in_another_observer_retargets`,
/// which retargets on Kiln's exact witnesses, with one more header before the
/// directive. `fn.h` copies a `fn<int()>` (a partial specialization's instance) into
/// a lambda capture, and Kiln reads that token-less `lambda-capture` anchor row,
/// which runs no lookup, as an unresolved name that the directive may serve. The
/// witnesses are `Unknown`, so the directive keeps its refusal until Kiln clears such
/// rows (the shape of `AMDGPUMetadata.cpp` and of every unit that includes
/// `StringRef.h`).
#[test]
fn wp266_kiln_gap_an_anchor_row_before_the_directive_keeps_the_refusal() {
    let fn_h = "#pragma once
template <class F> struct fn;
template <class R> struct fn<R()> { int v = 0; };
inline int capture(fn<int()> f) { return [f] { return f.v; }(); }
";
    let source = "#include \"fn.h\"
#include \"shared.h\"
using namespace legacy;
static_assert(task() == 7);
";
    let files = [
        ("fn.h", fn_h),
        ("shared.h", "#pragma once\nnamespace legacy { constexpr int task() { return 7; } }\n"),
        ("use.cpp", source),
        ("other.cpp", "namespace legacy::other { int stays() { return 8; } }\n"),
    ];
    let done = converge(
        "wp266_gap_anchor_row",
        &files,
        &[("use.cpp", &[]), ("other.cpp", &[])],
        "stay legacy::other::stays",
    );
    assert!(done.stays("legacy::other::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::task()"), "{}", done.summary());
    wp319_assert_directive_visibility_refused(&done, source);
}

/// WP-266 F2, Kiln request (directive witnesses, `NoRouteEvidence`; the survey test
/// `wp266_kiln_gap_out_of_line_member_parameter_has_no_route_evidence` pins the
/// record): the parameter type of a member defined outside its class after the
/// directive is found in `legacy` without the directive, but Kiln cannot show it, so
/// the witnesses are `Unknown` and the directive keeps its refusal (the shape of
/// `raw_ostream &BranchProbability::print(raw_ostream &OS) const`). The control, an
/// `int` parameter, has Kiln's exact answer (the qualifier `P` moves) and is
/// retargeted.
#[test]
fn wp266_kiln_gap_an_out_of_line_member_parameter_keeps_the_refusal() {
    let shared = |param: &str| {
        format!(
            "#pragma once
namespace legacy {{
struct Out {{ int n; }};
struct P {{ int print({param} o) const; }};
}}
"
        )
    };
    let run_one = |tag: &str, param: &str, source: &str| {
        let shared = shared(param);
        let files = [
            ("shared.h", shared.as_str()),
            ("use.cpp", source),
            ("other.cpp", "namespace legacy::other { int stays() { return 8; } }\n"),
        ];
        converge(tag, &files, &[("use.cpp", &[]), ("other.cpp", &[])], "stay legacy::other::stays")
    };
    let source = "#include \"shared.h\"
using namespace legacy;
int P::print(Out &o) const { return o.n; }
";
    let done = run_one("wp266_gap_out_of_line", "Out &", source);
    assert!(done.stays("legacy::other::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::P"), "{}", done.summary());
    wp319_assert_directive_visibility_refused(&done, source);
    let control = "#include \"shared.h\"
using namespace legacy;
int P::print(int o) const { return o; }
";
    let done = run_one("wp266_gap_out_of_line_control", "int", control);
    assert!(!done.stays("legacy::P"), "{}", done.summary());
    wp266_assert_retargeted(&done);
}

#[test]
fn wp320_directive_cannot_use_a_stayer_beyond_the_nested_sample() {
    use std::fmt::Write as _;

    let mut source = String::from("namespace legacy::sys2 {\n");
    for i in 0..8 {
        writeln!(source, "constexpr int mover{i}() {{ return {i}; }}").unwrap();
    }
    source.push_str(
        "}\nnamespace legacy::sys { int stays(); }\nusing namespace legacy;\n\
         static_assert(sys2::mover7() == 7);\n",
    );
    let done = converge(
        "wp320_nested_sample_limit",
        &[("use.cpp", &source)],
        &one("use.cpp"),
        "stay legacy::sys::stays",
    );
    assert!(done.stays("legacy::sys::stays"), "{}", done.summary());
    assert!(!done.stays("legacy::sys2::mover7()"), "{}", done.summary());
    wp319_assert_directive_visibility_refused(&done, &source);
}

/// Nine earlier nested movers fill the sample without witnessing an old
/// opening. The direct mover is declared after the directive. WP-266: no stayer
/// is declared below the nominee anywhere, so the truncated sample hides none; the
/// nested movers before it are the movers' view, and Kiln's exact witnesses show
/// the lookup through it found `f`, which moves: retargeted (it was refused before).
#[test]
fn wp320_truncated_nested_view_retargets_without_a_stayer_below() {
    let source = "namespace legacy::sys2 {
constexpr int mover0() { return 0; }
constexpr int mover1() { return 1; }
constexpr int mover2() { return 2; }
constexpr int mover3() { return 3; }
constexpr int mover4() { return 4; }
constexpr int mover5() { return 5; }
constexpr int mover6() { return 6; }
constexpr int mover7() { return 7; }
constexpr int mover8() { return 8; }
}
using namespace legacy;
namespace legacy { constexpr int f() { return 7; } }
int main() { return f() == 7 && legacy::sys2::mover8() == 8 ? 0 : 1; }
";
    let done = converge("wp320_truncated_nested_view", &[("use.cpp", source)], &one("use.cpp"), "");
    wp266_assert_retargeted(&done);
    assert_eq!(case_exits(&done, &["use.cpp"]), (Some(0), Some(0)));
}

#[test]
fn wp320_block_directive_keeps_the_earlier_nested_stayer() {
    let source = "namespace legacy::sys { int stays(); }
namespace legacy::sys2 { constexpr int mover() { return 7; } }
int main() { using namespace legacy; return sys2::mover() - 7; }
";
    let done = converge(
        "wp320_block_nested_stayer",
        &[("use.cpp", source)],
        &one("use.cpp"),
        "stay legacy::sys::stays",
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "use.cpp");
    assert!(image.contains("using namespace legacy;"), "{image}");
    assert!(image.contains("::acme::sys2::mover()"), "{image}");
    assert_eq!(case_exits(&done, &["use.cpp"]), (Some(0), Some(0)));
}

/// The observer sees the opening before the macro invocation, even though the
/// replacement list was defined before either namespace declaration.
#[test]
fn wp320_macro_directive_uses_expansion_order_for_the_stayer() {
    let source = "#define USE_ROOT using namespace legacy
namespace legacy::sys { int stays(); }
namespace legacy::sys2 { constexpr int mover() { return 7; } }
USE_ROOT;
int main() { return sys2::mover() - 7; }
";
    let done = converge(
        "wp320_macro_nested_stayer",
        &[("use.cpp", source)],
        &one("use.cpp"),
        "stay legacy::sys::stays",
    );
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{}", done.summary());
    let image = engine_text(&done, "use.cpp");
    assert!(image.contains("#define USE_ROOT using namespace legacy"), "{image}");
    assert!(image.contains("::acme::sys2::mover()"), "{image}");
    assert_eq!(case_exits(&done, &["use.cpp"]), (Some(0), Some(0)));
}

/// ADL selects Box's function in the instance. The ordinary shadow in the
/// pattern still comes from the using-declaration in the retained namespace.
#[test]
fn wp319_definition_time_using_shadow_stays_even_when_not_selected() {
    let source = r"
#include <iterator>
#include <utility>
namespace legacy {
namespace adl_detail {
using std::size;
template <typename R> constexpr auto size_impl(R &&r) -> decltype(size(std::forward<R>(r))) { return size(std::forward<R>(r)); }
}
template <typename R> constexpr auto adl_size(R &&r) -> decltype(adl_detail::size_impl(std::forward<R>(r))) { return adl_detail::size_impl(std::forward<R>(r)); }
struct Box {};
inline int size(const Box &) { return 7; }
inline int unrelated() { return 0; }
}
int main() { return legacy::adl_size(legacy::Box{}) == 7 ? legacy::unrelated() : 1; }
";
    let done = converge(
        "wp319_size_impl_shadow",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::adl_detail::size_impl\nstay legacy::adl_size",
    );
    assert_eq!(done.reasons("legacy::adl_detail::size"), [StayReason::S6Pin], "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{:?}\n{}", e.refusals, done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() && e.verified != Some(true) {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref());
        let Some((verify_cli::Outcome::Rejected(rejection), _)) = outcome else {
            panic!("{outcome:?}");
        };
        assert!(
            rejection.lines.ends_with(&[
                "observers mismatch=1 indeterminate_only=1".to_owned(),
                "verdict not_verified".to_owned(),
            ]),
            "{rejection:?}"
        );
    }
}

#[test]
fn wp319_definition_time_shadow_with_local_library_verifies() {
    let source = r"
namespace library { inline int size(int) { return -1; } }
namespace legacy {
namespace adl_detail {
using library::size;
template<class T> constexpr int size_impl(T x) { return size(x); }
}
struct Box {};
inline int size(Box) { return 7; }
inline int unrelated() { return 0; }
}
int main() { return legacy::adl_detail::size_impl(legacy::Box{}) == 7 ? legacy::unrelated() : 1; }
";
    let done = converge(
        "wp319_shadow_owner",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::adl_detail::size_impl",
    );
    assert_eq!(done.reasons("legacy::adl_detail::size"), [StayReason::S6Pin], "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{:?}\n{}", e.refusals, done.summary());
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
}

/// WP-316 M2: an actual non-dependent selected declaration must not seed
/// the definition-time Ordinary set.
#[test]
fn wp319_nondependent_call_does_not_propagate() {
    let source = r"
namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
inline int g() { return f(1); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g() == 1 ? legacy::unrelated() : 1; }
";
    let done = converge(
        "wp319_nondependent_call",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::f(int)",
    );
    assert!(!done.stays("legacy::g"), "{}", done.summary());
    assert!(!done.stays("legacy::f(long)"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{:?}\n{}", e.refusals, done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(e.verified, Some(true), "{}", done.summary());
    }
}

/// WP-316 M4: qualification leaves the split to the existing `found_split`
/// decision.
#[test]
fn wp319_qualified_dependent_call_does_not_propagate() {
    let source = r"
namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
template<class T> int k(T t) { return legacy::f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::k(1) == 1 ? legacy::unrelated() : 1; }
";
    let done = converge(
        "wp319_qualified_dependent_call",
        &[("m.cpp", source)],
        &one("m.cpp"),
        "stay legacy::f(long)",
    );
    assert!(!done.stays("legacy::k"), "{}", done.summary());
    assert!(!done.stays("legacy::f(int)"), "{}", done.summary());
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    let name = "legacy::f(t)";
    let lo = source.find(name).unwrap();
    assert_eq!(e.refusals, [format!("found_split m.cpp+{lo}..{}", lo + "legacy::f".len())]);
}

const WP319_UDIR_LIBRARY: &str = "namespace legacy {
namespace impl { inline int f(int) { return 1; } }
using namespace impl;
}
";
const WP319_UDIR_CALLS: &str = "namespace legacy {
inline int f(long) { return 2; }
template<class T> int g(T t) { return f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? legacy::unrelated() : 1; }
";

/// WP-346 supersedes the WP-319 rows here: `g` finds `impl::f` through the
/// directive at its definition, so it stays with it, and `f(long)` stays with
/// `g` (kind 35). Before WP-346 `g` moved alone and verify reported its
/// changed lookup.
#[test]
fn wp319_definition_time_directive_candidate_in_owned_namespace_keeps_its_template() {
    let library = WP319_UDIR_LIBRARY.strip_suffix("}\n").unwrap();
    let calls = WP319_UDIR_CALLS.strip_prefix("namespace legacy {\n").unwrap();
    let source = format!("{library}{calls}");
    let done = converge(
        "wp319_owned_directive_candidate",
        &[("m.cpp", &source)],
        &one("m.cpp"),
        "stay legacy::impl::f",
    );
    assert_eq!(done.reasons("legacy::g"), [StayReason::S4Adl], "{}", done.summary());
    assert_eq!(done.reasons("legacy::f(long)"), [StayReason::S6Pin], "{}", done.summary());
    // The directive is content-keyed in the root opening: its unkeyed entry pins
    // the opening's movers, as kind 7 does for a written directive.
    assert_eq!(done.reasons("legacy::unrelated()"), [StayReason::S6Pin], "{}", done.summary());
    let e = engine(&done);
    assert!(!e.edited, "{}", done.summary());
}

#[test]
fn wp319_definition_time_directive_candidate_in_dependency_keeps_its_template() {
    let source = format!("#include \"dep/old.h\"\n{WP319_UDIR_CALLS}");
    let done = converge(
        "wp319_dependency_directive_candidate",
        &[("m.cpp", &source), ("dep/old.h", WP319_UDIR_LIBRARY)],
        &one("m.cpp"),
        "",
    );
    assert_eq!(done.reasons("legacy::impl::f(int)"), [StayReason::S1Dependency]);
    assert_eq!(done.reasons("legacy::g"), [StayReason::S4Adl], "{}", done.summary());
    assert_eq!(done.reasons("legacy::f(long)"), [StayReason::S6Pin], "{}", done.summary());
    assert!(!done.stays("legacy::unrelated()"), "{}", done.summary());
    let e = engine(&done);
    assert!(e.accepted && e.edited && e.refusals.is_empty(), "{}", done.summary());
    assert_eq!(case_exits(&done, &["m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref());
        assert!(matches!(outcome, Some((verify_cli::Outcome::Verified, _))), "{outcome:?}");
    }
}

// ===================================================================================
// WP-366 (macro-sites design §6 A1): names written in a macro argument (tier
// 1), `spec/migrate.md` §11.8, `spec/landed/migrate/WP-366.md`. Each case is
// judged by clang 19 and, in the verify target, by `slip verify` when the
// engine writes an image.

/// Google Test's assertion macros as LLVM 19.1.7 vendors them (WP-365's fixture).
const GTEST_LLVM19: &str = include_str!("../../slip_cli/tests/gstr/gtest_llvm19.h");

/// A definition of the one gtest member template the fixture leaves undefined, so
/// that an image's instantiations are defined where they are used (the link check
/// maps only names a pre object defines).
const GTEST_COMPARE: &str = "namespace testing { namespace internal {\ntemplate <typename T1, typename T2>\nAssertionResult EqHelper::Compare(const char *, const char *, const T1 &lhs, const T2 &rhs) { return AssertionResult(lhs == rhs); }\n} }\n";

/// An `m4.rq.*` counter of the engine's run, summed over observers.
fn t1_count(done: &Done, name: &str) -> u64 {
    engine(done).counters.get(name).copied().unwrap_or(0)
}

/// The engine's image of every source of the case, for a failure's message.
fn t1_images(done: &Done) -> String {
    let mut out = String::new();
    for (rel, _, _) in &done.fx.sources {
        let _ = write!(out, "--- {rel}\n{}", engine_text(done, rel));
    }
    out
}

/// The engine's image is accepted and edited; clang 19 accepts it, it exits as
/// its pre image (when the case has a `main`, linked from `mains`), and `slip
/// verify` accepts it in the verify target.
fn assert_t1_verified(tag: &str, done: &Done, mains: &[&str]) {
    let e = engine(done);
    let img = t1_images(done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: {:?}\n{img}", e.refusals);
    if done.fx.sources.iter().any(|(_, pre, _)| pre.contains("int main(")) {
        let (pre, post) = case_exits(done, mains);
        assert!(pre.is_some() && pre == post, "{tag}: exit pre={pre:?} post={post:?}\n{img}");
    }
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref());
        assert_eq!(e.verified, Some(true), "{tag}: verify {outcome:?}\n{img}");
    }
}

/// As [`assert_t1_verified`], for an image that changes a stringized copy:
/// G-str (`spec/digest.md` §9) reads the overlay's spans and spelled
/// obligations, and this harness verifies two trees, where a changed string is
/// always `changed`. The same image is verified by overlay in `slip_cli`'s
/// `migrate_run` (`wp366_t1_*_overlay_verified`); here the tree verdict is
/// pinned to that one finding kind on the stringizing function.
fn assert_t1_verified_by_overlay(tag: &str, done: &Done, function: &str) {
    let e = engine(done);
    let img = t1_images(done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: {:?}\n{img}", e.refusals);
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| o);
        let want = format!("finding changed 1 {function}");
        assert!(
            matches!(outcome, Some(verify_cli::Outcome::Rejected(r))
                if r.lines.contains(&want)
                    && r.lines.iter().filter(|l| l.starts_with("finding ")).count() == 1),
            "{tag}: {outcome:?}\n{img}"
        );
    }
}

/// The engine refuses `site` (`<file>+<lo>..<hi>`) with `reason`, pinned by
/// the subject `pin` (§11.9), and leaves `file` as written: a refusal from
/// Kiln's fates (WP-374, design macro-sites §1.2 (C), (P)), counted
/// `m4.rq.t1.<cause>` once. The pre image is clang's (the case's `main`).
fn assert_t1_fates_refused(tag: &str, done: &Done, reason: &str, cause: &str, pin: &str) {
    let e = engine(done);
    let img = t1_images(done);
    let mine: Vec<(&String, &String)> = e
        .refusals
        .iter()
        .zip(&e.refusal_subjects)
        .filter(|(r, _)| r.split(' ').next() == Some(reason))
        .collect();
    assert!(!e.accepted && !mine.is_empty(), "{tag}: {:?}\n{img}", e.refusals);
    assert!(
        mine.iter().any(|(_, s)| s.as_str() == pin),
        "{tag}: want `{pin}` pinned: {:?} {:?}\n{img}",
        e.refusals,
        e.refusal_subjects
    );
    assert_eq!(t1_count(done, &format!("m4.rq.t1.{cause}")), 1, "{tag}\n{img}");
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(done, rel), pre, "{tag}: {rel} written");
    }
    let (pre, _) = case_exits(done, &["m.cpp"]);
    assert!(pre.is_some(), "{tag}: the pre image compiles and runs");
}

/// The engine refuses the round, with a refusal of `reason` (a site's reason, or
/// reduce's cause).
fn assert_t1_refused(tag: &str, done: &Done, reason: &str) {
    let e = engine(done);
    assert!(
        !e.accepted && e.refusals.iter().any(|r| r.split(' ').next() == Some(reason)),
        "{tag}: want a `{reason}` refusal, got {:?}\n{}",
        e.refusals,
        t1_images(done)
    );
}

/// The engine's image is accepted and edited, and `slip verify` does not accept
/// it (never `wrong`): a case the map does not see (design macro-sites §4, §8:
/// an observer where the argument is only stringized). Clang's verdict is
/// recorded, not judged.
fn assert_t1_verify_rejects(tag: &str, done: &Done) {
    let e = engine(done);
    assert!(e.accepted && e.edited, "{tag}: {:?}\n{}", e.refusals, t1_images(done));
    if verify_target() {
        assert_eq!(e.verified, Some(false), "{tag}: verify\n{}", t1_images(done));
    }
}

/// Design A1, A2 and A5 shapes of the sample: `ASSERT_EQ` / `EXPECT_EQ` over
/// gtest's real chain, the argument forwarded through two or three invocations
/// and stringized by `GTEST_PRED_FORMAT2_` (`#v1`, `#v2`). Each name is respelled
/// where it is written; G-str (WP-365) proves the stringized copy.
#[test]
fn rq_t1_gtest_eq_respelled() {
    let src = format!(
        "#include \"gtest_llvm19.h\"\n{GTEST_COMPARE}namespace legacy {{ namespace fs {{ inline int current_path(int x) {{ return x; }} enum perms {{ all_all = 0777 }}; }} inline unsigned long long xxHash64(int x) {{ return x; }} }}\nvoid check(int x, int p) {{\n  ASSERT_EQ(legacy::fs::current_path(x), 0);\n  ASSERT_EQ(legacy::fs::perms::all_all, p);\n  EXPECT_EQ(0xef46db3751d8e999U, legacy::xxHash64(x));\n}}\n"
    );
    let files = [("gtest_llvm19.h", GTEST_LLVM19), ("m.cpp", src.as_str())];
    let done = converge("rq_t1_gtest_eq", &files, &one("m.cpp"), "");
    assert_t1_verified_by_overlay("rq_t1_gtest_eq", &done, "check(int, int)");
    let text = engine_text(&done, "m.cpp");
    for want in [
        "ASSERT_EQ(acme::fs::current_path(x), 0);",
        "ASSERT_EQ(acme::fs::perms::all_all, p);",
        "EXPECT_EQ(0xef46db3751d8e999U, acme::xxHash64(x));",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 3);
    assert_eq!(t1_count(&done, "m4.rq.t1.stringized"), 3);
}

/// Design A3 shape (`EXPECT_TRUE(isa<vfs::P>(x))`): names in a template argument
/// inside a stringized argument, each its own tier-1 site.
#[test]
fn rq_t1_expect_true_template_arg() {
    let src = "#include \"gtest_llvm19.h\"\nnamespace legacy { namespace vfs { struct ProxyFileSystem {}; } template <class T> bool isa(int x) { return x > 0; } }\nvoid check(int x) { EXPECT_TRUE(legacy::isa<legacy::vfs::ProxyFileSystem>(x)); }\n";
    let files = [("gtest_llvm19.h", GTEST_LLVM19), ("m.cpp", src)];
    let done = converge("rq_t1_expect_true_targ", &files, &one("m.cpp"), "");
    assert_t1_verified_by_overlay("rq_t1_expect_true_targ", &done, "check(int)");
    let text = engine_text(&done, "m.cpp");
    assert!(text.contains("EXPECT_TRUE(acme::isa<acme::vfs::ProxyFileSystem>(x));"), "{text}");
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 2);
}

/// Design A4: an operator row in an argument (`a == b` calling a moved
/// `legacy::operator==`) is class O, which takes no claim, as at tier 0; the
/// image is verified with the argument text unchanged.
#[test]
fn rq_t1_operator_row_is_class_o() {
    let src = "#include \"gtest_llvm19.h\"\nnamespace legacy { struct V { int v; }; inline bool operator==(V a, V b) { return a.v == b.v; } }\nvoid check(legacy::V a, legacy::V b) { EXPECT_TRUE(a == b); }\n";
    let files = [("gtest_llvm19.h", GTEST_LLVM19), ("m.cpp", src)];
    let done = converge("rq_t1_operator_o", &files, &one("m.cpp"), "");
    assert_t1_verified("rq_t1_operator_o", &done, &["m.cpp"]);
    let text = engine_text(&done, "m.cpp");
    assert!(text.contains("void check(acme::V a, acme::V b) { EXPECT_TRUE(a == b); }"), "{text}");
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 0);
}

/// The `LLVM_UNLIKELY(!isASCII(C))` shape in a header two observers include: one
/// site, one claim in each observer, joined by reduce into one live edit.
#[test]
fn rq_t1_header_site_two_observers_one_claim() {
    let h = "#pragma once\n#define LLVM_UNLIKELY(EXPR) __builtin_expect((bool)(EXPR), false)\nnamespace legacy { inline bool isASCII(char C) { return C >= 0; } }\ninline int count(char C) { if (LLVM_UNLIKELY(!legacy::isASCII(C))) return 1; return 0; }\n";
    let files = [
        ("h.h", h),
        ("a.cpp", "#include \"h.h\"\nint a() { return count('a'); }\n"),
        ("b.cpp", "#include \"h.h\"\nint main() { return count('b'); }\n"),
    ];
    let obs = [("a.cpp", &[][..]), ("b.cpp", &[][..])];
    let done = converge("rq_t1_header_two_obs", &files, &obs, "");
    assert_t1_verified("rq_t1_header_two_obs", &done, &["a.cpp", "b.cpp"]);
    let text = engine_text(&done, "h.h");
    assert!(text.contains("if (LLVM_UNLIKELY(!acme::isASCII(C)))"), "{text}");
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 2);
}

/// The `Endian.h` shape: a parenthesised argument holding a template-id with a
/// comma (`LLVM_ASSUME_ALIGNED(p, (detail::PickAlignment<T, A>::value))`).
#[test]
fn rq_t1_assume_aligned_parenthesised_arg() {
    let src = "#define LLVM_ASSUME_ALIGNED(p, a) __builtin_assume_aligned(p, a)\nnamespace legacy { namespace detail { template <class T, int A> struct PickAlignment { static constexpr int value = A; }; } }\ninline int read(const int *memory) {\n  const int *p = (const int *)LLVM_ASSUME_ALIGNED(memory, (legacy::detail::PickAlignment<int, 4>::value));\n  return *p;\n}\nint main() { int v = 0; return read(&v); }\n";
    let done = converge("rq_t1_assume_aligned", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_assume_aligned", &done, &["m.cpp"]);
    let text = engine_text(&done, "m.cpp");
    assert!(text.contains("(acme::detail::PickAlignment<int, 4>::value)"), "{text}");
}

/// §11.8 rule 2: an argument substituted twice with one meaning is one claim
/// whose votes are its two landings (`relocate_requalify`'s
/// `rq_t1_claim_votes_and_notes` reads the claim).
#[test]
fn rq_t1_arg_twice_same_meaning_votes_2() {
    let src = "#define TWICE(e) ((e) + (e))\nnamespace legacy { inline int f() { return 1; } }\nint main() { return TWICE(legacy::f()) - 2; }\n";
    let done = converge("rq_t1_twice_same", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_twice_same", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("TWICE(acme::f())"));
    assert_eq!((t1_count(&done, "m4.rq.t1.landings"), t1_count(&done, "m4.rq.t1.sites")), (2, 1));
}

/// Proof `a1`: one written argument, two landings naming two entities (the
/// second through `other::legacy`, an alias of `::legacy::inner`). No single
/// text is right: `refuse(uses_disagree)`, its pins the union over the landings
/// (`rq_t1_claim_two_meanings_pins_union`).
#[test]
fn rq_t1_arg_twice_two_meanings_refuses() {
    let src = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\n#define BOTH(x) inline int f1() { return x; } namespace other { inline int f2() { return x; } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 12 ? 0 : 1; }\n";
    let done = converge("rq_t1_twice_two", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t1_twice_two", &done, "uses_disagree");
}

/// The mutant of `rq_t1_arg_twice_two_meanings_refuses` that takes the first
/// landing's edit (`BOTH(acme::v)`) for the site: clang accepts it and its exit
/// status changes; `slip verify` rejects it.
#[test]
fn rq_t1_mutant_first_landing_wins_verify_rejects() {
    let root = test_root("rq_t1_mutant_first");
    let pre = "namespace legacy { inline int v = 1; }\nnamespace other { namespace legacy { inline int v = 2; } }\n#define BOTH(x) inline int f1() { return x; } namespace other { inline int f2() { return x; } }\nBOTH(legacy::v)\nint main() { return f1() * 10 + other::f2() == 12 ? 0 : 1; }\n";
    let post = pre
        .replace("namespace legacy { inline int v = 1; }", "namespace acme { inline int v = 1; }")
        .replace("BOTH(legacy::v)", "BOTH(acme::v)");
    let pair =
        ("first_wins", &[("m.cpp", pre)][..], &[("m.cpp", post.as_str())][..], &["m.cpp"][..]);
    let (_, a, b) = link_pair_policy(&root, &pair, "");
    assert_eq!((a, b), (Some(0), Some(1)), "the mutant changes the value");
    if let Some(o) = pair_verify(&root, "first_wins", &["m.cpp"], "") {
        assert!(
            matches!(&o, verify_cli::Outcome::Rejected(r)
                if r.lines.last().map(String::as_str) == Some("verdict not_verified")),
            "{o:?}"
        );
    }
    // The engine refuses this site (`uses_disagree`): its landings disagree.
    let done = converge("rq_t1_mutant_engine", &[("m.cpp", pre)], &one("m.cpp"), "");
    assert_t1_refused("rq_t1_mutant_engine", &done, "uses_disagree");
}

/// Clang accepts the image and its exit status is the pre image's; `slip
/// verify` reports exactly the alias `other::legacy` as changed: its target
/// `::legacy` lost `x`. That holds at tier 0 as well
/// (`rq_t1_rung3_tier0_twin`), so it is the alias's verdict, not the tier-1
/// edit's.
fn assert_alias_target_changed(tag: &str, done: &Done) {
    let e = engine(done);
    let img = t1_images(done);
    assert!(e.accepted && e.edited && e.clang_ok, "{tag}: {:?}\n{img}", e.refusals);
    let (pre, post) = case_exits(done, &["m.cpp"]);
    assert!(pre.is_some() && pre == post, "{tag}: exit pre={pre:?} post={post:?}\n{img}");
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| o);
        assert!(
            matches!(outcome, Some(verify_cli::Outcome::Rejected(r))
                if r.lines.iter().filter(|l| l.starts_with("finding ")).collect::<Vec<_>>()
                    == ["finding changed 1 other::legacy"]),
            "{tag}: {outcome:?}\n{img}"
        );
    }
}

/// The tier-0 twin of `rq_t1_arg_twice_unifies_at_rung_3`: the same two
/// spellings written out of any macro, `acme::x::f()` and `::acme::x::f()`.
#[test]
fn rq_t1_rung3_tier0_twin() {
    let src = "namespace legacy { namespace x { inline int f() { return 1; } } inline int k() { return 0; } }\nnamespace other { namespace legacy = ::legacy; }\ninline int g1() { return legacy::x::f(); } namespace other { inline int g2() { return legacy::x::f(); } }\nint main() { return g1() + other::g2() + legacy::k() - 2; }\n";
    let done = converge("rq_t1_rung3_t0", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    assert_alias_target_changed("rq_t1_rung3_t0", &done);
    let text = engine_text(&done, "m.cpp");
    assert!(
        text.contains("return acme::x::f();") && text.contains("return ::acme::x::f();"),
        "{text}"
    );
}

/// §11.8 rule 3: two landings of `legacy::x::f()` (one at file scope, one
/// spelled through `other::legacy`, an alias of `::legacy`, which stays with
/// `legacy::k`) differ at their own rungs and agree rooted: one rung-3
/// `replace`, `::acme::x::f()`.
#[test]
fn rq_t1_arg_twice_unifies_at_rung_3() {
    let src = "namespace legacy { namespace x { inline int f() { return 1; } } inline int k() { return 0; } }\nnamespace other { namespace legacy = ::legacy; }\n#define TWO(e) inline int g1() { return e; } namespace other { inline int g2() { return e; } }\nTWO(legacy::x::f())\nint main() { return g1() + other::g2() + legacy::k() - 2; }\n";
    let done = converge("rq_t1_rung3", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    assert_alias_target_changed("rq_t1_rung3", &done);
    assert!(engine_text(&done, "m.cpp").contains("TWO(::acme::x::f())"));
    assert_eq!(t1_count(&done, "m4.rq.t1.rung3"), 1);
}

/// §11.8 rule 1: a class A landing (`f(s)`, found by argument-dependent lookup,
/// for which P0 alone would spell `::acme::f`) beside a landing that keeps
/// (`f(1)`, the file-scope `::f(int)`) keeps the site: a rooted spelling would
/// switch ADL off and bind both to one function.
#[test]
fn rq_t1_adl_landing_blocks_rooting() {
    let src = "namespace legacy { struct S {}; inline int f(S) { return 2; } }\ninline int f(int) { return 1; }\n#define TWO(fn) (fn(s) + fn(1))\ninline int g() { legacy::S s; return TWO(f); }\nint main() { return g() - 3; }\n";
    let done = converge("rq_t1_adl", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_adl", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("return TWO(f);"));
    assert_eq!(t1_count(&done, "m4.rq.t1.rung3"), 0);
}

/// Design §1.5 (Shape C), the `LLVM_YAML_STRONG_TYPEDEF` argument: six type
/// landings of `legacy::Ref`, one `replace` voted six times.
#[test]
fn rq_t1_typedef_macro_six_type_landings() {
    let src = "namespace legacy { struct Ref { int v = 0; bool operator==(const Ref &o) const { return v == o.v; } bool operator<(const Ref &o) const { return v < o.v; } }; }\n#define LLVM_YAML_STRONG_TYPEDEF(_base, _type) \\\n  struct _type { \\\n    _type() = default; \\\n    _type(const _base v) : value(v) {} \\\n    _type(const _type &v) = default; \\\n    _type &operator=(const _type &rhs) = default; \\\n    _type &operator=(const _base &rhs) { value = rhs; return *this; } \\\n    operator const _base &() const { return value; } \\\n    bool operator==(const _type &rhs) const { return value == rhs.value; } \\\n    bool operator==(const _base &rhs) const { return value == rhs; } \\\n    bool operator<(const _type &rhs) const { return value < rhs.value; } \\\n    _base value; \\\n    using BaseType = _base; \\\n  };\nLLVM_YAML_STRONG_TYPEDEF(legacy::Ref, MyString)\nint main() { MyString s; return s.value.v; }\n";
    let done = converge("rq_t1_strong_typedef", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_strong_typedef", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("LLVM_YAML_STRONG_TYPEDEF(acme::Ref, MyString)"));
}

/// A name only stringized (`NAME_OF(legacy::f)`) has no row: this observer makes
/// no claim, and the string keeps its text.
#[test]
fn rq_t1_stringized_only_makes_no_claim() {
    let src = "#define NAME_OF(x) #x\nnamespace legacy { inline int f() { return 1; } }\ninline const char *name() { return NAME_OF(legacy::f); }\nint main() { return legacy::f() - 1 + (name()[0] == 'l' ? 0 : 1); }\n";
    let done = converge("rq_t1_stringized_only", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_stringized_only", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("NAME_OF(legacy::f)"));
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 0);
    // Design macro-sites §6 A3: one run of owned argument text only stringized.
    assert_eq!(t1_count(&done, "m4.rq.t1.stringize_only_runs"), 1);
}

/// Design macro-sites §6 A3 (`spec/landed/migrate/WP-374.md` §3): a
/// stringize-only run that an invocation written inside the argument repeats
/// (`ID_M(legacy::f)` inside `STRX(..)`: the same bytes are a run of `STRX`'s
/// argument and of `ID_M`'s) is counted once (review round 1).
#[test]
fn rq_t1_stringize_only_nested_run_counted_once() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define STR(x) #x\n#define STRX(x) STR(x)\n#define ID_M(x) x\nint main() { return sizeof(STRX(ID_M(legacy::f))) == 10 ? 0 : 1; }\n";
    let done = converge("rq_t1_str_nested", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_eq!(t1_count(&done, "m4.rq.t1.stringize_only_runs"), 1);
}

/// Proof `a3` edge: the argument's last token is a `##` operand in the body
/// (`e##v`): Kiln's fates list `k` as `Pasted`, so the site refuses `pasted`,
/// cause `paste_edge` (the pasted `legacy::kv` is X, `crossing`).
#[test]
fn rq_t1_paste_edge_refuses_pasted() {
    let src = "#define PV(e) ((e) + e##v)\nnamespace legacy { inline int k = 1; inline int kv = 2; }\nint main() { return PV(legacy::k) - 3; }\n";
    let done = converge("rq_t1_paste_edge", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t1_paste_edge", &done, "pasted");
    assert_eq!(t1_count(&done, "m4.rq.t1.paste_edge"), 1);
}

/// Proof `a3` interior (WP-374): the name is inside the argument, away from the
/// pasted edge (`TAIL(a + legacy::v)` with `k_##x`). Kiln's fates list only `a`
/// as `Pasted` (its F3); `legacy` and `v` are delivered, each a row of the name,
/// so the site is respelled where A1 refused it `pasted` for the paste hop.
#[test]
fn rq_t1_paste_interior_edited() {
    let src = "namespace legacy { inline int v = 1; }\nint k_a = 5;\n#define TAIL(x) (k_##x)\nint a = 0;\nint main() { return TAIL(a + legacy::v) - 6; }\n";
    let done = converge("rq_t1_paste_interior", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_paste_interior", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("TAIL(a + acme::v)"));
    assert_eq!(t1_count(&done, "m4.rq.t1.paste_edge"), 0);
}

/// An argument forwarded through two invocations (`OUT(e)` → `IN(e)`): Kiln's
/// range of the written name is the outer argument's bytes.
#[test]
fn rq_t1_forwarded_two_levels() {
    let src = "#define IN(e) (e)\n#define OUT(e) IN(e)\nnamespace legacy { inline int f() { return 1; } }\nint main() { return OUT(legacy::f()) - 1; }\n";
    let done = converge("rq_t1_forwarded", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_forwarded", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("OUT(acme::f())"));
}

/// A name inside an invocation nested in the argument
/// (`EXPECT_TRUE(LLVM_LIKELY(legacy::x))`): `#condition` stringizes
/// `LLVM_LIKELY`'s expansion, which holds the copy (WP-365's
/// `vr_gstr_invocation_nested_in_arg`).
#[test]
fn rq_t1_invocation_nested_in_arg() {
    let src = "#include \"gtest_llvm19.h\"\nnamespace legacy { inline bool x = true; }\nvoid check() { EXPECT_TRUE(LLVM_LIKELY(legacy::x)); }\n";
    let files = [("gtest_llvm19.h", GTEST_LLVM19), ("m.cpp", src)];
    let done = converge("rq_t1_nested_in_arg", &files, &one("m.cpp"), "");
    assert_t1_verified_by_overlay("rq_t1_nested_in_arg", &done, "check()");
    assert!(engine_text(&done, "m.cpp").contains("EXPECT_TRUE(LLVM_LIKELY(acme::x));"));
    assert_eq!(t1_count(&done, "m4.rq.t1.stringized"), 1);
}

/// `ID(legacy::x)`: the name is the whole expansion, and Kiln's range of it
/// (KM-2, WP-369) is the argument at tier 1, so it is respelled there and
/// verified (it was `refuse(not_plain)` at the invocation before KM-2).
#[test]
fn rq_t1_whole_expansion_is_the_argument() {
    let src = "#define ID(e) e\nnamespace legacy { inline int x = 1; }\nint main() { return ID(legacy::x) - 1; }\n";
    let done = converge("rq_t1_whole_expansion", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_whole_expansion", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("return ID(acme::x) - 1;"));
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 1);
}

/// WP-365's strict shape: a name that is the whole expansion of an invocation
/// nested in a stringized argument (`EXPECT_TRUE(F(legacy::f)())` with
/// `#define F(x) x`). Kiln's range of the name (KM-2, WP-369) is the argument
/// `legacy::f` of `F`, at tier 1, so it is respelled there like
/// [`rq_t1_invocation_nested_in_arg`]: the stringized copy changes, and the
/// image is verified by overlay (it was `spell_rejected` at the invocation
/// before KM-2).
#[test]
fn rq_t1_whole_expansion_nested_in_stringized_arg() {
    let src = "#include \"gtest_llvm19.h\"\n#define F(x) x\nnamespace legacy { inline bool f() { return true; } }\nvoid check() { EXPECT_TRUE(F(legacy::f)()); }\n";
    let files = [("gtest_llvm19.h", GTEST_LLVM19), ("m.cpp", src)];
    let done = converge("rq_t1_nested_whole", &files, &one("m.cpp"), "");
    assert_t1_verified_by_overlay("rq_t1_nested_whole", &done, "check()");
    assert!(engine_text(&done, "m.cpp").contains("EXPECT_TRUE(F(acme::f)());"));
    assert_eq!(t1_count(&done, "m4.rq.t1.stringized"), 1);
}

/// A macro `#undef`ed and defined again: two invocations, two independent sites.
#[test]
fn rq_t1_macro_redefined_between_invocations() {
    let src = "namespace legacy { inline int f() { return 1; } inline int h() { return 2; } }\n#define M(e) (e)\nint a() { return M(legacy::f()); }\n#undef M\n#define M(e) (e + 1)\nint b() { return M(legacy::h()); }\nint main() { return a() + b() - 4; }\n";
    let done = converge("rq_t1_redefined", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_redefined", &done, &["m.cpp"]);
    let text = engine_text(&done, "m.cpp");
    assert!(text.contains("M(acme::f())") && text.contains("M(acme::h())"), "{text}");
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 2);
}

/// The `assert` shape: an argument dropped under `NDEBUG` in one observer and
/// substituted in the other. Only the second claims; the first parses the same
/// unit either way, so the edit is verified.
#[test]
fn rq_t1_dropped_in_one_tu_edited_by_the_other() {
    let h = "#pragma once\n#ifdef NDEBUG\n#define CHECK(x) ((void)0)\n#else\n#define CHECK(x) ((void)(x))\n#endif\nnamespace legacy { inline int f() { return 1; } }\nstatic void use() { CHECK(legacy::f()); }\n";
    let files = [
        ("h.h", h),
        ("a.cpp", "#include \"h.h\"\nvoid a() { use(); }\n"),
        ("b.cpp", "#include \"h.h\"\nint main() { use(); return 0; }\n"),
    ];
    let obs = [("a.cpp", &[][..]), ("b.cpp", &["-DNDEBUG"][..])];
    let done = converge("rq_t1_dropped", &files, &obs, "");
    assert_t1_verified("rq_t1_dropped", &done, &["a.cpp", "b.cpp"]);
    assert!(engine_text(&done, "h.h").contains("CHECK(acme::f());"));
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 1);
}

/// One header site read two ways: in `a.cpp` the argument names `legacy::f`
/// (respelled), in `b.cpp` a block-scope alias `legacy = ::other` makes it name
/// `other::f` (kept). Reduce makes the site `contested` and pins the `replace`'s
/// subject.
#[test]
fn rq_t1_two_tus_two_spellings_contested_pins() {
    let files = [
        (
            "d.h",
            "#pragma once\nnamespace legacy { inline int f() { return 1; } }\nnamespace other { inline int f() { return 7; } }\n",
        ),
        ("h.h", "static int use() { return CALL(legacy::f()); }\n"),
        (
            "a.cpp",
            "#include \"d.h\"\n#define CALL(e) (e)\n#include \"h.h\"\nint a() { return use(); }\n",
        ),
        (
            "b.cpp",
            "#include \"d.h\"\n#define CALL(e) ([] { namespace legacy = ::other; return e; }())\n#include \"h.h\"\nint main() { return use() - 7; }\n",
        ),
    ];
    let obs = [("a.cpp", &[][..]), ("b.cpp", &[][..])];
    let done = converge("rq_t1_contested", &files, &obs, "");
    assert_t1_refused("rq_t1_contested", &done, "contested");
    let e = engine(&done);
    let pinned: Vec<&String> = e
        .refusals
        .iter()
        .zip(&e.refusal_subjects)
        .filter(|(r, _)| r.starts_with("contested h.h"))
        .map(|(_, s)| s)
        .collect();
    assert!(
        pinned.iter().any(|s| s.as_str() == "legacy::f()"),
        "{:?} {:?}",
        e.refusals,
        e.refusal_subjects
    );
}

/// An observer in which the argument is only stringized (a conditional
/// definition, `-DSTR_ONLY`) makes no claim; the other observer's edit changes
/// its string with nothing that names anything there to prove it: `slip verify`
/// rejects the image (proof `a4`; never `wrong`).
#[test]
fn rq_t1_stringize_only_tu_fails_verify() {
    let h = "#pragma once\n#ifdef STR_ONLY\n#define CHECK(x) #x\n#else\n#define CHECK(x) (x)\n#endif\nnamespace legacy { inline int f() { return 1; } }\nstatic auto use() { return CHECK(legacy::f()); }\n";
    let files = [
        ("h.h", h),
        ("a.cpp", "#include \"h.h\"\nint a() { return use(); }\n"),
        ("b.cpp", "#include \"h.h\"\nconst char *b() { return use(); }\n"),
    ];
    let obs = [("a.cpp", &[][..]), ("b.cpp", &["-DSTR_ONLY"][..])];
    let done = converge("rq_t1_stringize_only_tu", &files, &obs, "");
    assert_t1_verify_rejects("rq_t1_stringize_only_tu", &done);
    assert!(engine_text(&done, "h.h").contains("CHECK(acme::f())"));
    // The run the follow-up (a `keep` vote on those bytes) would need,
    // counted in `b.cpp` only (design macro-sites §6 A3).
    assert_eq!(t1_count(&done, "m4.rq.t1.stringize_only_runs"), 1);
}

/// A declaring landing (the argument `v` is also the name a lambda declares)
/// is no row. A1 did not see it: the reference landing's rung-3 edit made the
/// declaration `int ::acme::v` and verify rejected the image. Kiln's fates
/// list that copy as delivered, and no landing is there (§1.2 (C)): the site
/// refuses `crossing`, cause `use_unrecorded`, pinned by the moving `v`.
#[test]
fn rq_t1_declaring_landing_refuses_use_unrecorded() {
    let src = "namespace legacy { inline int v = 1; }\n#define DU(n) (n + [] { [[maybe_unused]] int n = 0; return 0; }())\nnamespace legacy { inline int g() { return DU(v); } }\nint main() { return legacy::g() - 1; }\n";
    let done = converge("rq_t1_declaring", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::g\n");
    assert_t1_fates_refused("rq_t1_declaring", &done, "crossing", "use_unrecorded", "legacy::v");
}

/// An argument token that one landing invokes as a function-like macro on
/// rescan (`CALL(M)` puts `(` after `M`): that copy is no row. A1 did not see
/// it: the other landing's rung-3 edit wrote `::acme::M(1)`, which expands to
/// a broken qualifier, and verify rejected the image. Kiln's fates list it
/// `Invoked` (§1.2 (P)): the site refuses `crossing`, cause `invoked`.
#[test]
fn rq_t1_arg_invoked_on_rescan_refuses_invoked() {
    let src = "namespace legacy { inline int M(int n) { return n; } }\n#define M(n) (n + 100)\n#define CALL(f) (f(1) + (f)(2))\nnamespace legacy { inline int g() { return CALL(M); } }\nint main() { return legacy::g() - 103; }\n";
    let done = converge("rq_t1_invoked", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::g\n");
    assert_t1_fates_refused("rq_t1_invoked", &done, "crossing", "invoked", "legacy::M(int)");
}

/// One copy of the argument is a component of another written name: the body
/// writes `other::x`, so `Q(legacy::f)` delivers `legacy::f` once as its own
/// name and once inside `other::legacy::f`, a name written in two places
/// (class X, no landing). Respelling the argument would make the second
/// `other::acme::f` (ill-formed). That copy is no row of this site (§1.2
/// (C)): `crossing`, cause `use_unrecorded`.
#[test]
fn rq_t1_copy_in_another_name_refuses_use_unrecorded() {
    let src = "namespace legacy { inline int f() { return 1; } }\nnamespace other { namespace legacy { inline int f() { return 2; } } }\n#define Q(x) (x() + other::x())\nint main() { return Q(legacy::f) - 3; }\n";
    let done = converge("rq_t1_copy_other", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_fates_refused("rq_t1_copy_other", &done, "crossing", "use_unrecorded", "legacy::f()");
}

/// The `LLVM_DEBUG` shape: a statement forwarded as `__VA_ARGS__` into
/// `DEBUG_WITH_TYPE`.
#[test]
fn rq_t1_va_args_forwarded() {
    let src = "namespace dbg { inline bool DebugFlag = true; inline bool isCurrentDebugType(const char *) { return true; } }\n#define DEBUG_WITH_TYPE(TYPE, ...) do { if (::dbg::DebugFlag && ::dbg::isCurrentDebugType(TYPE)) { __VA_ARGS__; } } while (false)\n#define LLVM_DEBUG(...) DEBUG_WITH_TYPE(\"t\", __VA_ARGS__)\nnamespace legacy { inline int f() { return 1; } }\nint main() { int r = 1; LLVM_DEBUG(r -= legacy::f()); return r; }\n";
    let done = converge("rq_t1_va_args", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_va_args", &done, &["m.cpp"]);
    assert!(engine_text(&done, "m.cpp").contains("LLVM_DEBUG(r -= acme::f());"));
}

/// A parameter used inside `__VA_OPT__`: `refuse(crossing)`, cause `va_opt`.
#[test]
fn rq_t1_va_opt_refuses() {
    let src = "#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\nnamespace legacy { inline int f() { return 1; } }\nint main() { return V(legacy::f()) - 1; }\n";
    let done = converge("rq_t1_va_opt", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t1_va_opt", &done, "crossing");
    assert_eq!(t1_count(&done, "m4.rq.t1.va_opt"), 1);
}

/// An X-macro `.def` file included twice under two definitions of `NAME`: each
/// written name is one site whose landings are in both inclusions; they agree, so
/// one claim each, two votes.
#[test]
fn rq_t1_def_file_included_with_two_definitions() {
    let files = [
        ("names.def", "NAME(legacy::f)\nNAME(legacy::h)\n"),
        (
            "m.cpp",
            "namespace legacy { inline int f() { return 1; } inline int h() { return 2; } }\n#define NAME(e) + e()\ninline int sum() { return 0\n#include \"names.def\"\n; }\n#undef NAME\n#define NAME(e) + (e() * 2)\ninline int twice() { return 0\n#include \"names.def\"\n; }\nint main() { return sum() + twice() - 9; }\n",
        ),
    ];
    let done = converge("rq_t1_def_file", &files, &one("m.cpp"), "");
    assert_t1_verified("rq_t1_def_file", &done, &["m.cpp"]);
    assert_eq!(engine_text(&done, "names.def"), "NAME(acme::f)\nNAME(acme::h)\n");
    assert_eq!((t1_count(&done, "m4.rq.t1.landings"), t1_count(&done, "m4.rq.t1.sites")), (4, 2));
}

// WP-375 (`spec/migrate.md` §11.8): an X-macro file read in one observer
// once under a macro (tier 1) and once as code (tier 0). Every reading of the
// site's bytes is a landing of it; `relocate_requalify`'s
// `rq_t1_claim_tier0_and_tier1_*` read the claims.

/// `NAME(legacy::f)` read at tier 1 (`NAME` a macro) and at tier 0 (`NAME` a
/// function), both respelled `acme::f`: one `replace` at tiers 0 and 1, judged
/// by clang and `slip verify`.
#[test]
fn rq_t1_tier0_and_tier1_same_text_unified() {
    let files = [
        ("names.def", "NAME(legacy::f)\n"),
        (
            "m.cpp",
            "namespace legacy { inline int f() { return 1; } }\n#define NAME(e) + e()\ninline int a() { return 0\n#include \"names.def\"\n; }\n#undef NAME\ninline int NAME(int (*p)()) { return p(); }\ninline int b() { return 0 +\n#include \"names.def\"\n; }\nint main() { return a() + b() - 2; }\n",
        ),
    ];
    let done = converge("rq_t1_t0_t1_unified", &files, &one("m.cpp"), "");
    assert_t1_verified("rq_t1_t0_t1_unified", &done, &["m.cpp"]);
    assert_eq!(engine_text(&done, "names.def"), "NAME(acme::f)\n");
    assert_eq!(t1_count(&done, "m4.rq.t1.tier_unified"), 1);
}

/// `m.cpp` of an X-macro case whose two readings bind two entities: at tier 1
/// inside `namespace other`, where the alias `other::legacy` makes
/// `legacy::v` name `legacy::inner::v` (2), and at tier 0 at file scope,
/// where it names `legacy::v` (1).
const T0_T1_TWO_ENTITIES: &str = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\nnamespace other {\n#define NAME(e) inline int f1() { return e; }\n#include \"names.def\"\n#undef NAME\n}\ninline int NAME(int x) { return x; }\ninline int f2() { return 0 +\n#include \"names.def\"\n; }\nint main() { return other::f1() * 10 + f2() == 21 ? 0 : 1; }\n";

/// The readings of [`T0_T1_TWO_ENTITIES`] need two texts: the site refuses
/// `uses_disagree` and `names.def` is unchanged.
#[test]
fn rq_t1_tier0_and_tier1_two_entities_refuses() {
    let files = [("names.def", "NAME(legacy::v)\n"), ("m.cpp", T0_T1_TWO_ENTITIES)];
    let done = converge("rq_t1_t0_t1_two", &files, &one("m.cpp"), "");
    assert_t1_refused("rq_t1_t0_t1_two", &done, "uses_disagree");
    assert_eq!(engine_text(&done, "names.def"), "NAME(legacy::v)\n");
}

/// [`T0_T1_TWO_ENTITIES`] with `legacy::inner::v` staying: the tier-1 reading
/// keeps, the tier-0 reading would write `acme::v`. Before WP-375 the `replace`
/// won over the `keep`; now the site refuses `uses_disagree`.
#[test]
fn rq_t1_tier0_replace_beside_tier1_keep_refuses() {
    let files = [("names.def", "NAME(legacy::v)\n"), ("m.cpp", T0_T1_TWO_ENTITIES)];
    let policy = "stay legacy::inner::v\n";
    let done = converge("rq_t1_t0_t1_keep", &files, &one("m.cpp"), policy);
    assert_t1_refused("rq_t1_t0_t1_keep", &done, "uses_disagree");
    assert_eq!(engine_text(&done, "names.def"), "NAME(legacy::v)\n");
}

/// The mutant of `rq_t1_tier0_and_tier1_two_entities_refuses` that writes the
/// tier-0 reading's text for the site (first claim wins, `NAME(acme::v)`):
/// clang accepts it and its exit status changes (the tier-1 reading now names
/// `acme::v`, 1, not `acme::inner::v`, 2); `slip verify` rejects it.
#[test]
fn rq_t1_tier_clash_mutant_first_claim_wins_verify_rejects() {
    let root = test_root("rq_t1_tier_clash_mutant");
    let pre = [("names.def", "NAME(legacy::v)\n"), ("m.cpp", T0_T1_TWO_ENTITIES)];
    let post_m = T0_T1_TWO_ENTITIES
        .replace("namespace legacy { inline int v", "namespace acme { inline int v")
        .replace("namespace legacy = ::legacy::inner;", "namespace legacy = ::acme::inner;");
    let post = [("names.def", "NAME(acme::v)\n"), ("m.cpp", post_m.as_str())];
    let pair = ("first_wins", &pre[..], &post[..], &["m.cpp"][..]);
    let (_, a, b) = link_pair_policy(&root, &pair, "");
    assert_eq!((a, b), (Some(0), Some(1)), "the mutant changes the value");
    if let Some(o) = pair_verify(&root, "first_wins", &["m.cpp"], "") {
        assert!(
            matches!(&o, verify_cli::Outcome::Rejected(r)
                if r.lines.last().map(String::as_str) == Some("verdict not_verified")),
            "{o:?}"
        );
    }
}

/// §11.8 rule 1 across tiers (WP-375): `NAME(dep)` read at tier 1 in the moving
/// `legacy::mover` (spelled `legacy::dep`, which stays) and at tier 0 in `k2`,
/// where `dep` is a local. The local is never edited: the site refuses
/// `uses_disagree` and `names.def` is unchanged.
#[test]
fn rq_t1_tier0_local_beside_tier1_edit_refuses() {
    let files = [
        ("names.def", "NAME(dep)\n"),
        (
            "m.cpp",
            "namespace legacy {\nint dep();\n}\nnamespace legacy {\ninline int mover() { return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }\n#undef NAME\n}\ninline int NAME(int x) { return x; }\ninline int k2() { int dep = 2; return\n#include \"names.def\"\n; }\nint legacy::dep() { return 1; }\nint main() { return legacy::mover() + k2() - 3; }\n",
        ),
    ];
    let done = converge("rq_t1_t0_local", &files, &one("m.cpp"), "stay legacy::dep\n");
    assert_t1_refused("rq_t1_t0_local", &done, "uses_disagree");
    assert_eq!(engine_text(&done, "names.def"), "NAME(dep)\n");
    assert_eq!(t1_count(&done, "m4.rq.t1.tier_clash"), 1);
}

/// `body.inc` (`legacy::v`) included twice as code in one observer, inside
/// `namespace other` (the alias `other::legacy` makes `legacy::v` name
/// `legacy::inner::v`) and at file scope.
const T0_TWICE_TWO_ENTITIES: &str = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\nnamespace other {\n#include \"body.inc\"\n}\n#include \"body.inc\"\nint main() { return other::g() * 10 + g() == 21 ? 0 : 1; }\n";

/// The same rule at tier 0 (WP-375): [`T0_TWICE_TWO_ENTITIES`]'s two readings
/// need two texts: the site refuses `uses_disagree` (no map error) and
/// `body.inc` is unchanged.
#[test]
fn rq_t0_included_twice_two_entities_refuses() {
    let files =
        [("body.inc", "inline int g() { return legacy::v; }\n"), ("m.cpp", T0_TWICE_TWO_ENTITIES)];
    let done = converge("rq_t0_twice_two", &files, &one("m.cpp"), "");
    assert_t1_refused("rq_t0_twice_two", &done, "uses_disagree");
    assert_eq!(engine_text(&done, "body.inc"), "inline int g() { return legacy::v; }\n");
    assert_eq!(t1_count(&done, "m4.rq.t0_clash"), 1);
}

/// §11.8 rule 3 across tiers (WP-375 review, F1; the two-tier twin of
/// `rq_t1_arg_twice_unifies_at_rung_3`): `names.def`'s `NAME(legacy::x::f())` is
/// read at tier 1 inside `other` (through the alias `other::legacy = ::legacy`,
/// which stays with `legacy::k`) and at tier 0 at file scope. The readings differ
/// at their own rungs (`acme::x::f()` against `legacy::x::f()` through the alias)
/// and agree rooted: one rung-3 `replace` `NAME(::acme::x::f())` at tiers 0 and 1.
/// Judged: clang 19 accepts the image, it exits as the pre image, and `slip verify`
/// reports only the alias (the verdict of `assert_alias_target_changed`, which holds
/// at tier 0 alone: `rq_t1_rung3_tier0_twin`).
#[test]
fn rq_t1_tier0_and_tier1_agree_rooted_unify_at_rung_3() {
    let src = "namespace legacy { namespace x { inline int f() { return 1; } } inline int k() { return 0; } }\nnamespace other { namespace legacy = ::legacy; }\nnamespace other {\n#define NAME(e) inline int g2() { return e; }\n#include \"names.def\"\n#undef NAME\n}\ninline int NAME(int x) { return x; }\ninline int g1() { return 0 +\n#include \"names.def\"\n; }\nint main() { return g1() + other::g2() + legacy::k() - 2; }\n";
    let files = [("names.def", "NAME(legacy::x::f())\n"), ("m.cpp", src)];
    let done = converge("rq_t1_t0_t1_rung3", &files, &one("m.cpp"), "stay legacy::k\n");
    assert_alias_target_changed("rq_t1_t0_t1_rung3", &done);
    assert_eq!(engine_text(&done, "names.def"), "NAME(::acme::x::f())\n");
    let counts = ["m4.rq.t1.rung3", "m4.rq.t1.tier_unified"].map(|k| t1_count(&done, k));
    assert_eq!(counts, [1, 1]);
}

/// [`T0_TWICE_TWO_ENTITIES`] with `legacy::inner::v` staying (WP-375 review,
/// F3): the reading inside `other` keeps, the file-scope reading would write
/// `acme::v`. Both readings are tier 0, where the claim map still ranks `replace`
/// over `keep` (only a tier-1 site refuses them,
/// `rq_t1_tier0_replace_beside_tier1_keep_refuses`):
/// the image writes `acme::v`, which the kept reading binds to `::acme::v` (1,
/// not 2). It is never wrong: clang 19 rejects it (link) and `slip verify`
/// rejects it, with every refusal pinned.
#[test]
fn rq_t0_included_twice_replace_beside_keep_not_wrong() {
    let files =
        [("body.inc", "inline int g() { return legacy::v; }\n"), ("m.cpp", T0_TWICE_TWO_ENTITIES)];
    let done = converge("rq_t0_twice_keep", &files, &one("m.cpp"), "stay legacy::inner::v\n");
    let e = engine(&done);
    assert_eq!(e.pin_none, 0, "rq_t0_twice_keep: pin_none");
    assert!(e.accepted && e.edited && !e.clang_ok, "rq_t0_twice_keep: {:?}", e.refusals);
    if verify_target() {
        assert_eq!(e.verified, Some(false), "rq_t0_twice_keep: verify");
    }
}

/// The case above (known limit, WP-375 review F3): wanted is the tier-1 rule at
/// tier 0, `refuse(uses_disagree)` pinned by the union over both readings, with
/// `body.inc` unchanged (`rq_t0_included_twice_two_entities_refuses`). Today
/// tier 0 ranks `replace` over `keep` and writes `acme::v`; the image is
/// rejected, never accepted silently (the test above). Asserts today's behaviour.
#[test]
fn known_limit_rq_t0_included_twice_replace_beside_keep_refuses() {
    let files =
        [("body.inc", "inline int g() { return legacy::v; }\n"), ("m.cpp", T0_TWICE_TWO_ENTITIES)];
    let done = converge("rq_t0_twice_keep_r", &files, &one("m.cpp"), "stay legacy::inner::v\n");
    let e = engine(&done);
    assert!(e.refusals.is_empty(), "rq_t0_twice_keep_r: {:?}", e.refusals);
    assert_eq!(t1_count(&done, "m4.rq.t0_clash"), 0);
    assert_eq!(engine_text(&done, "body.inc"), "inline int g() { return acme::v; }\n");
    assert!(!e.clang_ok, "rq_t0_twice_keep_r: never accepted silently");
}

/// `mb2`'s `MK(T) legacy::T`: a name whose qualifier is written in the body and
/// whose anchor is written in the argument has no one place. Before WP-387 it
/// stayed class X and was refused `macro_body`; it is now a head site
/// (`spec/landed/migrate/WP-387.md` §1): the qualifier alone is respelled
/// rooted, and no tier-1 site is claimed.
#[test]
fn rq_t1_mixed_body_and_arg_name_is_a_head_site() {
    let src = "#define MK(T) legacy::T\nnamespace legacy { struct Y { int v = 0; }; }\nint main() { MK(Y) y; return y.v; }\n";
    let done = converge("rq_t1_mixed", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t1_mixed", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define MK(T) ::acme::T");
    assert_eq!(t1_count(&done, "m4.rq.t1.sites"), 0);
    assert_eq!(t1_count(&done, "m4.rq.head.written"), 1);
}

/// A `--to` component that is an object-like macro (`#define acme acme_impl`):
/// the extractor's `to_ambiguous` guard refuses the round before any tier-1 edit
/// is written, and the name is never respelled into the macro.
#[test]
fn rq_t1_to_component_is_a_macro() {
    let src = "#define acme acme_impl\nnamespace legacy { inline int f() { return 1; } }\n#define C(e) (e)\nint main() { return C(legacy::f()) - 1; }\n";
    let done = converge("rq_t1_to_macro", &[("m.cpp", src)], &one("m.cpp"), "");
    assert!(done.refused(0, "m.cpp", BlockRefusalKind::ToAmbiguous), "{}", done.summary());
    let text = engine_text(&done, "m.cpp");
    assert!(text.contains("C(legacy::f())"), "{text}");
}

// Review of WP-366, F1: every landing a tier-1 claim writes through passes its
// own chain and class checks, a keep that rule 3 raises to rung 3 included.
// `names.def`'s `NAME(dep_anchor)` lands in `legacy::stays` (kept by P0)
// through a definition of `NAME` that varies, and in the moving
// `legacy::local_mover`, where P0 spells `legacy::dep_anchor`; rooted they
// agree on `::legacy::dep_anchor`. `relocate_requalify`'s `rq_t1_claim_raised_*`
// read the claims.

const RAISED_DEF: &str = "NAME(dep_anchor)\n";

/// `m.cpp` of a raised-keep case: `prelude` before the namespace, `keep` the
/// definition of `NAME` in `legacy::stays`' namespace, `main_expr` the exit.
fn raised_cpp(prelude: &str, keep: &str, main_expr: &str) -> String {
    format!(
        "{prelude}namespace legacy {{\nint dep_anchor();\nint dep_anchor_tag = 7;\n#define NAME(n) {keep}\n#include \"names.def\"\n#undef NAME\n}}\nnamespace legacy {{\ninline int local_mover() {{ return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }}\n}}\nint legacy::dep_anchor() {{ return 1; }}\nint main() {{ return {main_expr}; }}\n"
    )
}

/// The raised keep's argument is a paste edge (`n##_tag`; Kiln's fates: `Pasted`):
/// rule 3's edit would make the pasted token `::legacy::dep_anchor_tag` (7), no
/// longer `stays`' parameter (exit 0 becomes 6). `refuse(pasted)`, cause
/// `paste_edge`, `names.def` unchanged.
#[test]
fn rq_t1_raised_keep_paste_refuses_pasted() {
    let cpp = raised_cpp(
        "",
        "inline int stays(int dep_anchor_tag) { return n() + n##_tag; }",
        "legacy::stays(1) + legacy::local_mover() - 3",
    );
    let files = [("names.def", RAISED_DEF), ("m.cpp", cpp.as_str())];
    let policy = "stay legacy::dep_anchor\nstay legacy::dep_anchor_tag\nstay legacy::stays\n";
    let done = converge("rq_t1_raised_paste", &files, &one("m.cpp"), policy);
    assert_t1_refused("rq_t1_raised_paste", &done, "pasted");
    assert_eq!(engine_text(&done, "names.def"), RAISED_DEF);
    assert_eq!(t1_count(&done, "m4.rq.t1.paste_edge"), 1);
}

/// The raised keep's chain passes a `__VA_OPT__` use: `refuse(crossing)`,
/// cause `va_opt`.
#[test]
fn rq_t1_raised_keep_va_opt_refuses_crossing() {
    let cpp = raised_cpp(
        "#define V(...) (0 __VA_OPT__(+ __VA_ARGS__))\n",
        "inline int stays(int k) { return V(n()) + k; }",
        "legacy::stays(1) + legacy::local_mover() - 3",
    );
    let files = [("names.def", RAISED_DEF), ("m.cpp", cpp.as_str())];
    let policy = "stay legacy::dep_anchor\nstay legacy::stays\n";
    let done = converge("rq_t1_raised_va_opt", &files, &one("m.cpp"), policy);
    assert_t1_refused("rq_t1_raised_va_opt", &done, "crossing");
    assert_eq!(engine_text(&done, "names.def"), RAISED_DEF);
    assert_eq!(t1_count(&done, "m4.rq.t1.va_opt"), 1);
}

/// The raised keep is class D (the declarator-id of a redeclaration, `int
/// n();`): never `int ::legacy::dep_anchor();` inside `namespace legacy`.
/// WP-252: Kiln gives that declarator landing no rooted spelling, so the site
/// refuses `uses_disagree` before the `crossing` (cause `declarative`) guard
/// is reached (`relocate_requalify`'s `rq_t1_claim_raised_keep_declarative`).
#[test]
fn rq_t1_raised_keep_declarative_refuses() {
    let cpp = raised_cpp("", "int n();", "legacy::local_mover() - 1");
    let files = [("names.def", RAISED_DEF), ("m.cpp", cpp.as_str())];
    let done = converge("rq_t1_raised_decl", &files, &one("m.cpp"), "stay legacy::dep_anchor\n");
    assert_t1_refused("rq_t1_raised_decl", &done, "uses_disagree");
    assert_eq!(engine_text(&done, "names.def"), RAISED_DEF);
    assert_eq!(t1_count(&done, "m4.rq.refused.uses_disagree"), 1);
    assert_eq!(t1_count(&done, "m4.rq.pin_none"), 0);
}

/// The raised keep's chain stringizes the argument (`#n`): legal (design
/// macro-sites §6 A1, a stringized use is a note): the rung-3 edit is written,
/// clang accepts it with the same exit, and the one change verify sees in the
/// tree form is the string in `legacy::stays`, which G-str proves by overlay
/// (`migrate_run`'s `wp366_t1_raised_keep_stringized_overlay_verified`).
#[test]
fn rq_t1_raised_keep_stringized_is_edited() {
    let cpp = raised_cpp(
        "",
        "inline int stays(int k) { const char *s = #n; (void)s; return n() + k; }",
        "legacy::stays(1) + legacy::local_mover() - 3",
    );
    let files = [("names.def", RAISED_DEF), ("m.cpp", cpp.as_str())];
    let policy = "stay legacy::dep_anchor\nstay legacy::stays\n";
    let done = converge("rq_t1_raised_str", &files, &one("m.cpp"), policy);
    assert_eq!(engine_text(&done, "names.def"), "NAME(::legacy::dep_anchor)\n");
    let (pre, post) = case_exits(&done, &["m.cpp"]);
    assert!(pre.is_some() && pre == post, "exit pre={pre:?} post={post:?}");
    assert_t1_verified_by_overlay("rq_t1_raised_str", &done, "legacy::stays(int)");
    assert_eq!(t1_count(&done, "m4.rq.t1.stringized"), 1);
}

/// Two observers that disagree: in `a.cpp` the site's landings are the
/// pasting keep and the mover (raised by rule 3); in `b.cpp` they are a clean
/// keep and a mover, which agree on the same rooted text. Before the fix both
/// observers claimed `replace ::legacy::dep_anchor` and the site was written;
/// now `a.cpp` refuses it `pasted`, and the site is refused, unchanged.
#[test]
fn rq_t1_raised_keep_two_tus_disagree_refuses() {
    let a = raised_cpp(
        "",
        "inline int stays(int dep_anchor_tag) { return n() + n##_tag; }",
        "legacy::stays(1) + legacy::local_mover() - 3",
    )
    .replace("int main()", "int a_main()");
    let b = "namespace legacy {\nint dep_anchor();\n#define NAME(n) inline int stays_b() { return n(); }\n#include \"names.def\"\n#undef NAME\n}\nnamespace legacy {\ninline int other_mover() { return 0\n#define NAME(n) + n()\n#include \"names.def\"\n; }\n}\nint main() { return legacy::stays_b() + legacy::other_mover() - 2; }\n";
    let a = a.replace("int legacy::dep_anchor() { return 1; }\n", "");
    let files = [
        ("names.def", RAISED_DEF),
        ("a.cpp", a.as_str()),
        ("b.cpp", &format!("{b}int legacy::dep_anchor() {{ return 1; }}\n")),
    ];
    let obs = [("a.cpp", &[][..]), ("b.cpp", &[][..])];
    let policy = "stay legacy::dep_anchor\nstay legacy::dep_anchor_tag\nstay legacy::stays\nstay legacy::stays_b\n";
    let done = converge("rq_t1_raised_two_tus", &files, &obs, policy);
    assert_t1_refused("rq_t1_raised_two_tus", &done, "pasted");
    assert_eq!(engine_text(&done, "names.def"), RAISED_DEF);
}

// ===================================================================================
// WP-373 (macro-sites design §6 B1): names written in a macro's replacement list
// (tier 2), `spec/migrate.md` §11.8, `spec/landed/migrate/WP-373.md`. Each case is
// judged by clang 19 and, in the verify target, by `slip verify` when the engine
// writes an image.

/// The engine's image edits `rel`'s replacement list to `want` (a whole line).
fn assert_t2_line(done: &Done, rel: &str, want: &str) {
    let text = engine_text(done, rel);
    assert!(text.lines().any(|l| l == want), "want `{want}`\n{}", t1_images(done));
}

/// The `xxhashTest` shape (proof `b1`): a macro local to a function, its body an
/// `EXPECT_EQ` over gtest's real chain, expanded 40 times. One `replace` in the
/// `#define`, rooted, voted by its 40 landings; the body's tokens are also
/// stringized by `GTEST_PRED_FORMAT2_` beside their delivered rows, so the claim
/// notes the stringizing macro and G-str proves the strings.
#[test]
fn rq_t2_local_macro_40_expansions() {
    let mut calls = String::new();
    for i in 0..40 {
        let _ = writeln!(calls, "  F({i}, {}ull);", i * 3);
    }
    let src = format!(
        "#include \"gtest_llvm19.h\"\n{GTEST_COMPARE}namespace legacy {{ inline unsigned long long h3(int n) {{ return n * 3ull; }} }}\nvoid check() {{\n#define F(len, expected) EXPECT_EQ(expected, legacy::h3(len))\n{calls}#undef F\n}}\n"
    );
    let files = [("gtest_llvm19.h", GTEST_LLVM19), ("m.cpp", src.as_str())];
    let done = converge("rq_t2_local_40", &files, &one("m.cpp"), "");
    assert_t1_verified_by_overlay("rq_t2_local_40", &done, "check()");
    assert_t2_line(&done, "m.cpp", "#define F(len, expected) EXPECT_EQ(expected, ::acme::h3(len))");
    // The fixture's gtest header is owned: the names its own replacement lists
    // write (`::testing::internal::EqHelper::Compare`, ...) are tier-2 sites
    // too, kept. `F`'s is the one `replace`.
    assert!(t1_count(&done, "m4.rq.t2.landings") >= 40);
    assert_eq!(t1_count(&done, "m4.rq.t2.rung3"), 1);
    assert_eq!(t1_count(&done, "m4.rq.t2.stringized"), 1);
}

/// A macro redefined after `#undef` is two definitions: two sites, each edited
/// by its own landings.
#[test]
fn rq_t2_two_definitions_after_undef_two_sites() {
    let src = "namespace legacy { inline int f() { return 1; } inline int g() { return 2; } }\n#define V legacy::f()\ninline int a() { return V; }\n#undef V\n#define V legacy::g()\ninline int b() { return V; }\nint main() { return a() + b() - 3; }\n";
    let done = converge("rq_t2_undef", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t2_undef", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define V ::acme::f()");
    assert_t2_line(&done, "m.cpp", "#define V ::acme::g()");
    assert_eq!((t1_count(&done, "m4.rq.t2.landings"), t1_count(&done, "m4.rq.t2.sites")), (2, 2));
}

/// `push_macro` / `pop_macro` restore a definition: its expansions before and
/// after are landings of one site.
#[test]
fn rq_t2_push_pop_one_site() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define V legacy::f()\ninline int a() { return V; }\n#pragma push_macro(\"V\")\n#undef V\n#define V 0\ninline int b() { return V; }\n#pragma pop_macro(\"V\")\ninline int c() { return V; }\nint main() { return a() + b() + c() - 2; }\n";
    let done = converge("rq_t2_push_pop", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t2_push_pop", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define V ::acme::f()");
    assert_eq!((t1_count(&done, "m4.rq.t2.landings"), t1_count(&done, "m4.rq.t2.sites")), (2, 1));
}

/// Proof `b2`'s source: one body name expanded in two contexts, at file scope
/// and in `other`, which has a namespace `acme` of its own. Relative,
/// `acme::f()` names `other::acme::f` in the second; the site is always written
/// rooted (`::acme::f()`), which is right in both.
const B2: &str = "namespace legacy { inline int f() { return 1; } }\nnamespace other { namespace acme { inline int f() { return 5; } } }\n#define V legacy::f()\ninline int g1() { return V; }\nnamespace other { inline int g2() { return V; } }\nint main() { return g1() + other::g2() - 2; }\n";

/// Proof `b2` on a source the engine migrates (`B2` itself declares `acme`,
/// which `to_ambiguous` refuses): one body name expanded at file scope and in
/// `other`, where `legacy` is an alias of `::legacy` that stays with
/// `legacy::k`. The landings are written once, rooted: `::acme::x::f()`, one
/// rung-3 `replace`. (`slip verify` reports the alias's target as changed, as
/// at tier 0: `assert_alias_target_changed`.)
#[test]
fn rq_t2_two_contexts_rooted_agrees() {
    let src = "namespace legacy { namespace x { inline int f() { return 1; } } inline int k() { return 0; } }\nnamespace other { namespace legacy = ::legacy; }\n#define V legacy::x::f()\ninline int g1() { return V; }\nnamespace other { inline int g2() { return V; } }\nint main() { return g1() + other::g2() + legacy::k() - 2; }\n";
    let done = converge("rq_t2_two_contexts", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    assert_alias_target_changed("rq_t2_two_contexts", &done);
    assert_t2_line(&done, "m.cpp", "#define V ::acme::x::f()");
    assert_eq!((t1_count(&done, "m4.rq.t2.landings"), t1_count(&done, "m4.rq.t2.rung3")), (2, 1));
}

/// The mutant of `rq_t2_two_contexts_rooted_agrees` that writes the body
/// unrooted (`acme::f()`): clang accepts it and the second expansion binds
/// `other::acme::f` (exit 4); `slip verify` rejects it.
#[test]
fn rq_t2_mutant_unrooted_verify_rejects() {
    let root = test_root("rq_t2_mutant_unrooted");
    let post = B2
        .replace("namespace legacy { inline int f()", "namespace acme { inline int f()")
        .replace("#define V legacy::f()", "#define V acme::f()");
    let pair = ("unrooted", &[("m.cpp", B2)][..], &[("m.cpp", post.as_str())][..], &["m.cpp"][..]);
    let (_, a, b) = link_pair_policy(&root, &pair, "");
    assert_eq!((a, b), (Some(0), Some(4)), "the mutant changes the value");
    if let Some(o) = pair_verify(&root, "unrooted", &["m.cpp"], "") {
        assert!(
            matches!(&o, verify_cli::Outcome::Rejected(r)
                if r.lines.last().map(String::as_str) == Some("verdict not_verified")),
            "{o:?}"
        );
    }
}

/// `mb2`: one body name whose two expansions bind two entities (the second
/// through `other::legacy`, an alias of `::legacy::inner`). No single text is
/// right: `refuse(uses_disagree)`, never the first landing's edit.
#[test]
fn rq_t2_two_expansions_two_entities_refuses() {
    let src = "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }\nnamespace other { namespace legacy = ::legacy::inner; }\n#define V legacy::v\ninline int f1() { return V; }\nnamespace other { inline int f2() { return V; } }\nint main() { return f1() * 10 + other::f2() == 12 ? 0 : 1; }\n";
    let done = converge("rq_t2_two_entities", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t2_two_entities", &done, "uses_disagree");
}

/// `mb3`: an expansion that only stringizes the body (`XSTR(NAME)`) beside one
/// that delivers it: the string has no row of this name in its expansion,
/// `refuse(macro_body)`, cause `stringized_only`.
#[test]
fn rq_t2_stringized_only_refuses() {
    let src = "#define STR(x) #x\n#define XSTR(x) STR(x)\nnamespace legacy { inline int f() { return 1; } }\n#define NAME legacy::f\ninline const char *name() { return XSTR(NAME); }\ninline int call() { return NAME(); }\nint main() { return call() - 1 + (name()[0] == 'l' ? 0 : 1); }\n";
    let done = converge("rq_t2_str_only", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t2_str_only", &done, "macro_body");
    assert_eq!(t1_count(&done, "m4.rq.t2.stringized_only"), 1);
}

/// (P): a body name whose last token is a `##` operand in one expansion
/// (`XCAT(NAME, x)` makes `legacy::fx`): `refuse(pasted)`, cause `pasted`.
#[test]
fn rq_t2_pasted_use_refuses() {
    let src = "namespace legacy { inline int f() { return 1; } inline int fx() { return 2; } }\n#define NAME legacy::f\n#define CAT(a, b) a##b\n#define XCAT(a, b) CAT(a, b)\ninline int call() { return NAME(); }\ninline int pasted() { return XCAT(NAME, x)(); }\nint main() { return call() + pasted() - 3; }\n";
    let done = converge("rq_t2_pasted", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t2_pasted", &done, "pasted");
    assert_eq!(t1_count(&done, "m4.rq.t2.pasted"), 1);
}

/// (P): a body name consumed by `#if` in one expansion (the argument of
/// `__has_cpp_attribute`, which is macro-expanded and takes a scoped name):
/// `refuse(macro_body)`, cause `directive_use`; the `main` landing alone would
/// be written `::acme::f`. (An unqualified body name, the only kind `#if`
/// otherwise reads, between a stayer and a mover is held by the plan.)
#[test]
fn rq_t2_used_in_if_refuses() {
    let src = "#define F legacy::f\nnamespace legacy { inline int f() { return 1; } }\n#if __has_cpp_attribute(F)\n#error unreachable\n#endif\nint main() { return F() - 1; }\n";
    let done = converge("rq_t2_if", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t2_if", &done, "macro_body");
    assert_eq!(t1_count(&done, "m4.rq.t2.directive_use"), 1);
}

/// (C), WA-K2's class head: one expansion of the body name declares a class
/// (`struct NAME` in `other`), which no row of this name records; another,
/// in the staying `legacy::s`, would be respelled. `refuse(macro_body)`,
/// cause `use_unrecorded`.
#[test]
fn rq_t2_declaring_use_refuses() {
    let src = "#define NAME T\nnamespace legacy { struct T { int v = 1; }; inline int s() { NAME t; return t.v; } }\nnamespace other { struct NAME { int v = 2; }; }\nint main() { return legacy::s() + other::T{}.v - 3; }\n";
    let done = converge("rq_t2_declaring", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::s\n");
    assert_t1_refused("rq_t2_declaring", &done, "macro_body");
    assert_eq!(t1_count(&done, "m4.rq.t2.use_unrecorded"), 1);
}

/// (P), invoked on rescan: `FN`'s `G` is the name of the function-like macro
/// `G` when `CALL` puts `(` after it, and a function's name in `(FN)(1)`.
/// `refuse(macro_body)`, cause `invoked`.
#[test]
fn rq_t2_invoked_on_rescan_refuses() {
    let src = "namespace legacy { inline int G_impl(int x) { return x; } inline int G(int x) { return x + 1; } }\n#define G(n) G_impl(n)\n#define FN legacy::G\n#define CALL(f) f(1)\ninline int a() { return (FN)(1); }\ninline int b() { return CALL(FN); }\nint main() { return a() + b() - 3; }\n";
    let done = converge("rq_t2_invoked", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_refused("rq_t2_invoked", &done, "macro_body");
    assert_eq!(t1_count(&done, "m4.rq.t2.invoked"), 1);
}

/// §5.4 across observers: a header's body name means `legacy::f` in `a.cpp`
/// (respelled) and `other::f` in `b.cpp` (a block-scope alias; kept). Reduce
/// makes the site `contested` and pins the `replace`'s subject; the site is
/// counted by `m4.rq.t2.contested`.
#[test]
fn rq_t2_two_tus_disagree_contested_pins() {
    let files = [
        (
            "d.h",
            "#pragma once\nnamespace legacy { inline int f() { return 1; } }\nnamespace other { inline int f() { return 7; } }\n#define CALL legacy::f()\n",
        ),
        ("a.cpp", "#include \"d.h\"\nint a() { return CALL; }\n"),
        (
            "b.cpp",
            "#include \"d.h\"\nint main() { namespace legacy = ::other; return CALL - 7; }\n",
        ),
    ];
    let obs = [("a.cpp", &[][..]), ("b.cpp", &[][..])];
    let done = converge("rq_t2_contested", &files, &obs, "");
    assert_t1_refused("rq_t2_contested", &done, "contested");
    let e = engine(&done);
    let pinned: Vec<&String> = e
        .refusals
        .iter()
        .zip(&e.refusal_subjects)
        .filter(|(r, _)| r.starts_with("contested d.h"))
        .map(|(_, s)| s)
        .collect();
    assert!(
        pinned.iter().any(|s| s.as_str() == "legacy::f()"),
        "{:?} {:?}",
        e.refusals,
        e.refusal_subjects
    );
    assert_eq!(t1_count(&done, "m4.rq.t2.contested"), 1);
}

/// A definition no observer expands has no landing: no claim, its bytes stay
/// (uncovered), and the image is verified.
#[test]
fn rq_t2_never_expanded_is_uncovered() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define UNUSED legacy::f()\nint main() { return legacy::f() - 1; }\n";
    let done = converge("rq_t2_unexpanded", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t2_unexpanded", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define UNUSED legacy::f()");
    assert_eq!(t1_count(&done, "m4.rq.t2.sites"), 0);
}

/// An owned macro expanded in a read-only header and in an owned file: both
/// expansions are landings and vote. The read-only one cannot be pinned; its
/// use holds `legacy::f` in place (a dependency; declared `stay` for verify),
/// so it votes `keep`, the owned landing keeps too, and the body is not edited
/// while `g` moves.
#[test]
fn rq_t2_expanded_in_read_only_file_votes() {
    let files = [
        (
            "own.h",
            "#pragma once\nnamespace legacy { inline int f() { return 1; } }\n#define CALLF legacy::f()\n",
        ),
        (
            "dep/use.h",
            "#pragma once\n#include \"../own.h\"\ninline int dep_use() { return CALLF; }\n",
        ),
        (
            "m.cpp",
            "#include \"dep/use.h\"\nnamespace legacy { inline int g() { return 0; } }\nint main() { return dep_use() + CALLF + legacy::g() - 2; }\n",
        ),
    ];
    // `slip verify` reads the stay of `legacy::f` from the policy (§9.2).
    let done = converge("rq_t2_ro_votes", &files, &one("m.cpp"), "stay legacy::f\n");
    assert_t1_verified("rq_t2_ro_votes", &done, &["m.cpp"]);
    assert_t2_line(&done, "own.h", "#define CALLF legacy::f()");
    assert!(engine_text(&done, "m.cpp").contains("acme::g()"), "{}", t1_images(&done));
    assert_eq!((t1_count(&done, "m4.rq.t2.landings"), t1_count(&done, "m4.rq.t2.sites")), (2, 1));
}

/// `#ifdef A` picks the body: each definition is its own site, and only the
/// expanded one votes in each observer (`a.cpp` with `-DA`, `b.cpp` without).
#[test]
fn rq_t2_conditional_definitions_per_tu() {
    let files = [
        (
            "h.h",
            "#pragma once\nnamespace legacy { inline int f() { return 1; } inline int g() { return 2; } }\n#ifdef A\n#define V legacy::f()\n#else\n#define V legacy::g()\n#endif\nstatic int use() { return V; }\n",
        ),
        ("a.cpp", "#include \"h.h\"\nint a() { return use(); }\n"),
        ("b.cpp", "#include \"h.h\"\nint main() { return use() - 2; }\n"),
    ];
    let obs = [("a.cpp", &["-DA"][..]), ("b.cpp", &[][..])];
    let done = converge("rq_t2_conditional", &files, &obs, "");
    assert_t1_verified("rq_t2_conditional", &done, &["a.cpp", "b.cpp"]);
    assert_t2_line(&done, "h.h", "#define V ::acme::f()");
    assert_t2_line(&done, "h.h", "#define V ::acme::g()");
    assert_eq!(t1_count(&done, "m4.rq.t2.sites"), 2);
}

/// A body token that is a parameter is no name of the body: `legacy::T` with
/// `T` an argument is written in two places (Kiln's `Mixed`), and no tier-2
/// site. Before WP-387 it was refused `crossing`; its head `legacy` is now a
/// head site, respelled rooted, the anchor untouched
/// (`rq_t1_mixed_body_and_arg_name_is_a_head_site` for the whole expansion).
#[test]
fn rq_t2_body_token_is_parameter_head_site() {
    let src = "#define MK(T) legacy::T{}\nnamespace legacy { struct Y { int v = 0; }; }\nint main() { auto y = MK(Y); return y.v; }\n";
    let done = converge("rq_t2_param", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t2_param", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define MK(T) ::acme::T{}");
    assert_eq!(t1_count(&done, "m4.rq.t2.sites"), 0);
    assert_eq!(t1_count(&done, "m4.rq.head.written"), 1);
}

// WP-373 review round 1. F1, F2: a rooted spelling that Kiln's lexer would join
// to the token before the site (`?0:` then `::acme::f` lexes `::` `:`) is
// refused `spell_rejected` at every tier, never written; the claim site keeps
// its bytes (`spell::spliced`, `Tokens::splice_keeps_tokens`). F3, F4: the
// re-read guard of `bodies::site_fates` and `Classifier::body_site`'s
// per-component `Sites::body_token` check.

/// The engine refuses the round with `reason` and writes nothing: every
/// source keeps its bytes, and the pre image compiles and runs.
/// WP-404: every `spell_rejected` refusal of the run is for `code`, and there is one.
fn assert_spell_codes(tag: &str, e: &EngineRun, code: &str) {
    let spell: Vec<&String> = e
        .refusals
        .iter()
        .zip(&e.refusal_codes)
        .filter(|(r, _)| r.starts_with("spell_rejected "))
        .map(|(_, c)| c)
        .collect();
    assert!(!spell.is_empty() && spell.iter().all(|c| *c == code), "{tag}: {:?}", e.refusal_codes);
}

fn assert_t2_refused_as_written(tag: &str, done: &Done, reason: &str) {
    assert_t1_refused(tag, done, reason);
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "{tag}: pin_none {:?}", e.refusals);
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(done, rel), pre, "{tag}: {rel} written");
    }
    let (pre, _) = case_exits(done, &["m.cpp"]);
    assert_eq!(pre, Some(0), "{tag}: the pre image compiles and runs");
}

/// F1: the body writes the name right after a ternary's `:`
/// (`?0:legacy::f()`). Rooted, it would be `?0:::acme::f()`, which lexes
/// `::` `:` and which clang and `slip verify` reject: `spell_rejected`.
#[test]
fn rq_t2_rooted_after_colon_in_ternary_refuses() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define PICK(c) ((c)?0:legacy::f())\nint main() { return PICK(false) - 1; }\n";
    let done = converge("rq_t2_colon", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t2_refused_as_written("rq_t2_colon", &done, "spell_rejected");
    assert_spell_codes("rq_t2_colon", engine(&done), "splice_joins_tokens");
}

/// F1's other probe: a base clause's `:` with no blank (`struct N:legacy::B`).
/// The base names a class in a declaration that the body writes: class D, so
/// the site is refused `macro_body` (cause `declarative`) before any spelling
/// is asked, and nothing is written there either.
#[test]
fn rq_t2_rooted_after_colon_in_base_clause_refuses() {
    let src = "namespace legacy { struct B { int v = 1; }; }\n#define DERIVE(N) struct N:legacy::B{};\nDERIVE(D)\nint main() { return D{}.v - 1; }\n";
    let done = converge("rq_t2_base", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t2_refused_as_written("rq_t2_base", &done, "macro_body");
    assert_eq!(t1_count(&done, "m4.rq.t2.declarative"), 1);
}

/// F2, tier 0: an unqualified name in a staying function, after a `:` with no
/// blank (`c?0:f()`), written at rung 3 would be `c?0:::acme::f()`:
/// `spell_rejected`, as in a body.
#[test]
fn rq_t0_rooted_after_colon_refuses() {
    let src = "namespace legacy { inline int f() { return 1; } inline int k(bool c) { return c?0:f(); } }\nint main() { return legacy::k(false) - 1; }\n";
    let done = converge("rq_t0_colon", &[("m.cpp", src)], &one("m.cpp"), "stay legacy::k\n");
    assert_t2_refused_as_written("rq_t0_colon", &done, "spell_rejected");
    assert_spell_codes("rq_t0_colon", engine(&done), "splice_joins_tokens");
}

/// F1's control: the same body with a blank after the `:` is written rooted,
/// and clang 19 and `slip verify` accept the image.
#[test]
fn rq_t2_rooted_after_colon_and_blank_is_written() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define PICK(c) ((c)?0: legacy::f())\nint main() { return PICK(false) - 1; }\n";
    let done = converge("rq_t2_colon_blank", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t1_verified("rq_t2_colon_blank", &done, &["m.cpp"]);
    assert_t2_line(&done, "m.cpp", "#define PICK(c) ((c)?0: ::acme::f())");
}

/// F3: a header with no guard read twice gives two definitions from the same
/// bytes, one site. The first read's expansion delivers the name; the second
/// read's only stringizes it (`XSTR(NAME)`). The site's fates are read from
/// both definitions: `refuse(macro_body)`, cause `stringized_only`.
#[test]
fn rq_t2_unguarded_header_second_read_stringize_only_refuses() {
    let files = [
        ("h.h", "#define NAME legacy::f\n"),
        (
            "m.cpp",
            "#define STR(x) #x\n#define XSTR(x) STR(x)\nnamespace legacy { inline int f() { return 1; } }\n#include \"h.h\"\ninline int call() { return NAME(); }\n#undef NAME\n#include \"h.h\"\ninline const char *name() { return XSTR(NAME); }\nint main() { return call() - 1 + (name()[0] == 'l' ? 0 : 1); }\n",
        ),
    ];
    let done = converge("rq_t2_reread_str", &files, &one("m.cpp"), "");
    assert_t2_refused_as_written("rq_t2_reread_str", &done, "macro_body");
    assert_eq!(t1_count(&done, "m4.rq.t2.stringized_only"), 1);
}

/// F4: a body name whose first component is spelled across a line splice
/// (`leg\` newline `acy::f`): its bytes are not its spelling
/// (`Sites::body_token`), so it is no tier-2 site, and its invocation is
/// refused `macro_body` as before.
#[test]
fn rq_t2_line_splice_in_body_name_refuses() {
    let src = "namespace legacy { inline int f() { return 1; } }\n#define NAME leg\\\nacy::f\nint main() { return NAME() - 1; }\n";
    let done = converge("rq_t2_splice", &[("m.cpp", src)], &one("m.cpp"), "");
    assert_t2_refused_as_written("rq_t2_splice", &done, "macro_body");
    assert_eq!(t1_count(&done, "m4.rq.t2.sites"), 0);
}

#[path = "m4_operator_using/cases.rs"]
mod m4_operator_using;

/// WP-387 (design macro-viability §3.1, §3.2): head sites and X-macro `.def`
/// uses, every proof line of p1, p2, p6a and p6b.
#[path = "wp387_heads/cases.rs"]
mod wp387_heads;

/// WP-407: the potential-reach row of a non-member function is forward-only.
#[path = "wp407_reach/cases.rs"]
mod wp407_reach;
// ===================================================================================
// WP-398: the ir-small closure floor (`spec/landed/migrate/WP-398.md`).

/// The pass-registration macros of LLVM's `PassSupport.h`, reduced:
/// `INITIALIZE_PASS_DEPENDENCY` pastes the callee's name.
const WP398_PS: &str = "#pragma once
#define INITIALIZE_PASS_BEGIN(passName) \\
  static void *initialize##passName##PassOnce(PassRegistry &Registry) {
#define INITIALIZE_PASS_DEPENDENCY(depName) initialize##depName##Pass(Registry);
#define INITIALIZE_PASS_END(passName) \\
  return nullptr; } \\
  void legacy::initialize##passName##Pass(PassRegistry &Registry) { initialize##passName##PassOnce(Registry); }
namespace legacy {
struct PassRegistry {};
void initializeDomPass(PassRegistry &);
void initializeVerPass(PassRegistry &);
int moving();
}
";
const WP398_DOM: &str = "#include \"ps.h\"
void legacy::initializeDomPass(PassRegistry &) {}
int legacy::moving() { return 0; }
int main() { legacy::PassRegistry r; legacy::initializeVerPass(r); return legacy::moving(); }
";
/// `SafepointIRVerifier.cpp:249`: the pasted `initializeDomPass(Registry)` is
/// found by ordinary lookup through `using namespace legacy;` and by
/// argument-dependent lookup (`PassRegistry`), at file scope.
const WP398_VER_PASTED: &str = "#include \"ps.h\"
using namespace legacy;
INITIALIZE_PASS_BEGIN(Ver)
INITIALIZE_PASS_DEPENDENCY(Dom)
INITIALIZE_PASS_END(Ver)
int ver_moving() { return moving(); }
";
/// The same call written in the file's text.
const WP398_VER_WRITTEN: &str = "#include \"ps.h\"
using namespace legacy;
INITIALIZE_PASS_BEGIN(Ver)
initializeDomPass(Registry);
INITIALIZE_PASS_END(Ver)
int ver_moving() { return moving(); }
";
/// `PassRegistry` stays by the policy: since WP-407 a staying function no longer holds
/// its parameter types, and `wp398_pasted_moving_bringer_refuses_with_its_pin` shows
/// the round without it.
const WP398_PASS_POLICY: &str =
    "stay legacy::initializeDomPass\nstay legacy::initializeVerPass\nstay legacy::PassRegistry";

/// WP-398 (`spec/landed/migrate/WP-398.md`): an argument-dependent route is read
/// from the view of the entities that bring its namespace, not from the call's
/// holder. The pasted call is found by ordinary lookup through `using namespace
/// legacy;` and by argument-dependent lookup through `PassRegistry`; both stay
/// with the callee, so both routes hold and the name is kept. Before WP-398 the
/// argument-dependent route was read from the file-scope holder (`Out`) and died,
/// so P0 proposed the direct spelling, the pasted name refused it (`crossing`) and
/// no pin could cure it (`pin none`, `units_stay`): that refused the whole edit
/// set of the ir-small closure.
#[test]
fn wp398_pasted_call_kept_adl_route_from_bringers() {
    let files = [("ps.h", WP398_PS), ("dom.cpp", WP398_DOM), ("ver.cpp", WP398_VER_PASTED)];
    let obs: Vec<(&str, &[&str])> = vec![("dom.cpp", &[][..]), ("ver.cpp", &[][..])];
    let done = converge("wp398_pasted", &files, &obs, WP398_PASS_POLICY);
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert!(run.refusals.is_empty(), "{:?}", run.refusals);
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let ver = engine_text(&done, "ver.cpp");
    assert!(ver.contains("using namespace legacy; using namespace ::acme;"), "{ver}");
    assert!(ver.contains("\nINITIALIZE_PASS_DEPENDENCY(Dom)\n"), "{ver}");
    assert_eq!(case_exits(&done, &["dom.cpp", "ver.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-407: without the policy's `PassRegistry` the staying callees no longer hold it
/// (their potential reach is forward-only), so it moves and the pasted call's
/// argument-dependent route dies. The ordinary route keeps the fold's hold row alive;
/// the pasted name cannot take the direct spelling and refuses `crossing`, with
/// `PassRegistry` as its pin, so the next round keeps it and the name.
#[test]
fn wp398_pasted_moving_bringer_refuses_with_its_pin() {
    let files = [("ps.h", WP398_PS), ("dom.cpp", WP398_DOM), ("ver.cpp", WP398_VER_PASTED)];
    let obs: Vec<(&str, &[&str])> = vec![("dom.cpp", &[][..]), ("ver.cpp", &[][..])];
    let done = converge(
        "wp407_pasted_moving",
        &files,
        &obs,
        "stay legacy::initializeDomPass\nstay legacy::initializeVerPass",
    );
    assert!(!done.stays("legacy::PassRegistry"), "{}", done.summary());
    let run = engine(&done);
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    assert!(run.refusals.iter().any(|r| r.starts_with("crossing ver.cpp")), "{:?}", run.refusals);
    assert!(run.pins.iter().any(|p| p == "legacy::PassRegistry"), "{:?}", run.pins);
}

/// WP-398: the same call written in text is kept for the same reason (before
/// WP-398 it was spelled `::legacy::initializeDomPass(Registry)`).
#[test]
fn wp398_written_call_kept_adl_route_from_bringers() {
    let files = [("ps.h", WP398_PS), ("dom.cpp", WP398_DOM), ("ver.cpp", WP398_VER_WRITTEN)];
    let obs: Vec<(&str, &[&str])> = vec![("dom.cpp", &[][..]), ("ver.cpp", &[][..])];
    let done = converge("wp398_written", &files, &obs, WP398_PASS_POLICY);
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    let ver = engine_text(&done, "ver.cpp");
    assert!(ver.contains("\ninitializeDomPass(Registry);\n"), "{ver}");
    assert_eq!(case_exits(&done, &["dom.cpp", "ver.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, the bringer that moves away: `f(r, 0)` selects the template
/// `f(T &, int)` of a read-only header (it stays), found by ordinary lookup through
/// `using namespace legacy;` and by argument-dependent lookup through `R`, which
/// moves with its hidden friend `f(R &, long)`. The argument-dependent route
/// enters `R`'s view (`M`) and needs the template's (`S`): it is dead, so the call
/// is spelled, although here the ordinary route alone would still select the
/// template. Were the route kept alive while its namespace is lost, a call found
/// only through it would select the friend; the planner never forms that image
/// (S4 keeps `R` with the template), and verify rejects it
/// (`wp398_kept_adl_call_resolving_elsewhere_is_seen`).
#[test]
fn wp398_bringer_moving_away_spells_call() {
    let h = "#pragma once\nnamespace legacy { template <class T> int f(T &, int) { return 1; } }\n";
    let a = "#include \"dep/h.h\"
namespace legacy { struct R { friend int f(R &, long) { return 2; } }; }
using namespace legacy;
int g() { R r; return f(r, 0); }
";
    let m = "int g();\nint main() { return g() - 1; }\n";
    let files = [("dep/h.h", h), ("a.cpp", a), ("m.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("wp398_bringer_away", &files, &obs, "");
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    let text = engine_text(&done, "a.cpp");
    assert!(text.contains("return ::legacy::f(r, 0);"), "{text}");
    assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398: every entity that brings the namespace must hold. `f(r, s)` and
/// `f(s, r)` select a template of a read-only header (it stays); `legacy` is
/// brought by `R` (read-only, stays) and by `S`, which moves. The route through
/// `S` is dead, so both calls are spelled, whichever argument brings `S`.
#[test]
fn wp398_every_bringer_must_hold() {
    let h = "#pragma once
namespace legacy { struct R {}; template <class A, class B> int f(A &, B &) { return 1; } }
";
    let a = "#include \"dep/h.h\"
namespace legacy { struct S {}; }
using namespace legacy;
int g() { R r; S s; return f(r, s) + f(s, r); }
";
    let m = "int g();\nint main() { return g() - 2; }\n";
    let files = [("dep/h.h", h), ("a.cpp", a), ("m.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("wp398_every_bringer", &files, &obs, "");
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    let text = engine_text(&done, "a.cpp");
    assert!(text.contains("return ::legacy::f(r, s) + ::legacy::f(s, r);"), "{text}");
    assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, a bringer with no namespace-scope text: a lambda's closure type
/// brings the namespace that encloses its function ([basic.lookup.argdep]/2),
/// read at the function's θ. `call(1, [](int v) { ... })` in `P::g`, defined at
/// file scope under `using namespace legacy;`, finds the staying `call` by
/// ordinary lookup and through the closure: both hold, so the call is kept
/// (before reading the closure through its function, the route was `unseen`
/// and refused the plan, `route_unseen`; lib/Support's `any_of` and
/// `handleErrors` calls).
#[test]
fn wp398_lambda_bringer_read_through_its_function() {
    let h = "#pragma once
namespace legacy {
template <class F> int call(int x, F f) { return f(x); }
int other();
struct P { int g(); };
}
";
    let a = "#include \"h.h\"
namespace legacy { int other() { return 1; } }
using namespace legacy;
int P::g() { return call(1, [](int v) { return v; }) + call(1, [](int v) { return other() + v; }); }
";
    let m = "#include \"h.h\"\nint main() { legacy::P p; return p.g() - 3; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("m.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("wp398_lambda", &files, &obs, "stay legacy::P\nstay legacy::call");
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    let text = engine_text(&done, "a.cpp");
    assert!(
        text.contains("int P::g() { return call(1, [](int v) { return v; }) + call(1,"),
        "{text}"
    );
    assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, a bringer with no text of its own: `A<char>`, an implicit
/// instantiation, brings `legacy` as its template does, so it is read at the
/// template's θ. `f(A<char>{})` in the header's `g`, seen by two observers, is
/// kept by both (read at the instance itself, its θ followed the observer's
/// segments, and the observers contested the site: lib/Support's `toHex` in
/// `StringExtras.h`).
#[test]
fn wp398_instance_bringer_read_at_its_template() {
    let h = "#pragma once
namespace legacy {
template <class T> struct A { T t; };
inline int f(A<char>) { return 1; }
inline int g() { return f(A<char>{}); }
int mover();
}
";
    let a = "#include \"h.h\"
namespace legacy { int mover() { return g() + 1; } }
";
    let b = "#include \"h.h\"\nint main() { return legacy::mover() + legacy::g() - 3; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &[][..])];
    let done = converge(
        "wp398_instance",
        &files,
        &obs,
        "stay legacy::A\nstay legacy::f(legacy::A<char>)\nstay legacy::g()",
    );
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    let text = engine_text(&done, "h.h");
    assert!(text.contains("inline int g() { return f(A<char>{}); }"), "{text}");
    assert_eq!(case_exits(&done, &["a.cpp", "b.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// `MsgPackReader.cpp`'s `endian::read<T, Endianness>(Current)`, reduced: a
/// dependent call through `using namespace legacy::support;` whose namespace
/// `endian` splits (`other` stays).
const WP398_E: &str = "#pragma once
namespace legacy {
enum class endianness { big, little };
namespace support { namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
template <typename V> V read(const void *p, endianness) { return *(const V *)p; }
inline int other() { return 0; }
}}}
";
const WP398_R: &str = "#pragma once
#include \"e.h\"
namespace legacy { namespace msgpack {
constexpr endianness Endianness = endianness::big;
struct Reader { const char *Current; template <class T> int readInt(); int read(); };
}}
";
const WP398_C: &str = "#include \"r.h\"
using namespace legacy;
using namespace legacy::support;
using namespace msgpack;
template <class T> int Reader::readInt() { return (int)endian::read<T, Endianness>(Current); }
int Reader::read() { return readInt<char>() + endian::other() + (int)endian::read<char, Endianness>(Current); }
";
const WP398_M: &str = "#include \"r.h\"
int main() { char c = 0; legacy::msgpack::Reader r{&c}; return r.read(); }
";

/// WP-398, named limit (Kiln request; `spec/migrate.md` §11.4, Kiln WP-4464,
/// WP-5114): the dependent call's anchor has no found entity (Kiln records its
/// definition set, §18.12, but no `found`), so its direct spelling is
/// `spell_rejected`. Split the corpus way (`read` and `Reader` stay, `other`
/// moves), `using namespace legacy::support;` is paired (U1), `endian` names a
/// namespace on each side, and the call is spelled. The refusal pins the pair's
/// mover (`other`), whose staying keeps the namespace whole, so the directive
/// unpaired and the call kept as written; before, it pinned only the holder and
/// the found set, which stay (`pin_none`, `units_stay`: `MsgPackReader.cpp`'s five
/// sites). When Kiln says which dependent operands no mangled type holds, this
/// site is spelled and the first half of this test flips.
#[test]
fn wp398_dependent_call_through_paired_namespace_pins_its_mover() {
    let files = [("e.h", WP398_E), ("r.h", WP398_R), ("r.cpp", WP398_C), ("main.cpp", WP398_M)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let stay = "stay legacy::support::endian::read\nstay legacy::msgpack::Reader";
    let done = converge("wp398_dependent", &files, &obs, stay);
    let run = engine(&done);
    let lo = WP398_C.find("endian::read<T").unwrap();
    let site = format!("spell_rejected r.cpp+{lo}..{}", lo + "endian::read".len());
    assert!(!run.accepted, "{}", engine_text(&done, "r.cpp"));
    assert_eq!(run.refusals, [site], "{}", done.summary());
    assert_eq!(run.refusal_subjects, ["legacy::support::endian::other()"]);
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    // `read` alone staying: the holder (`Reader`) pins first, then the mover.
    let done = converge("wp398_dependent_read", &files, &obs, "stay legacy::support::endian::read");
    assert_eq!(engine(&done).refusal_subjects, ["legacy::msgpack::Reader"]);
    let cured = format!("{stay}\nstay legacy::support::endian::other");
    let done = converge("wp398_dependent_cured", &files, &obs, &cured);
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let text = engine_text(&done, "r.cpp");
    // `endian::read` as written (`Endianness`, a mover, is spelled).
    assert!(text.contains("(int)endian::read<T, ::acme::msgpack::Endianness>(Current)"), "{text}");
    assert_eq!(case_exits(&done, &["main.cpp", "r.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, the paired namespace's movers are every unit it holds: with ten
/// functions `s0`..`s9` declared in `legacy::support` (the nominee of `using
/// namespace legacy::support`) beside `endian`, `endian::read` staying with
/// `Reader` leaves the namespace split until all of them stay. The refusal pins
/// every moving unit of the nominee in this unit, not only those U1 names as the
/// pair's subjects (a sample of eight at most: a large nominee was pinned eight
/// movers a round, and the corpus ran out of rounds); with them staying the pair
/// is gone and the call is kept.
#[test]
fn wp398_paired_nominee_pins_every_mover() {
    let fns = (0..10)
        .map(|i| format!("inline int s{i}() {{ return {i}; }}\n"))
        .collect::<Vec<_>>()
        .concat();
    let e = WP398_E.replace(
        "inline int other() { return 0; }\n}",
        &format!("inline int other() {{ return 0; }}\n}}\n{fns}"),
    );
    let c = WP398_C.replace("endian::other()", "endian::other() + s0()");
    let files =
        [("e.h", e.as_str()), ("r.h", WP398_R), ("r.cpp", c.as_str()), ("main.cpp", WP398_M)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let stay = "stay legacy::support::endian::read\nstay legacy::msgpack::Reader";
    let done = converge("wp398_nominee", &files, &obs, stay);
    let run = engine(&done);
    let lo = c.find("endian::read<T").unwrap();
    let site = format!("spell_rejected r.cpp+{lo}..{}", lo + "endian::read".len());
    assert_eq!(run.refusals, [site], "{}", done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let mut want: Vec<String> = (0..10).map(|i| format!("legacy::support::s{i}()")).collect();
    want.push("legacy::support::endian::other()".to_owned());
    for w in &want {
        assert!(run.pins.contains(w), "{w} is not pinned: {:?}", run.pins);
    }
    let cured: String =
        want.iter().fold(stay.to_owned(), |p, w| format!("{p}\nstay {}", w.trim_end_matches("()")));
    let done = converge("wp398_nominee_cured", &files, &obs, &cured);
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let text = engine_text(&done, "r.cpp");
    assert!(text.contains("(int)endian::read<T, ::acme::msgpack::Endianness>(Current)"), "{text}");
    assert_eq!(case_exits(&done, &["main.cpp", "r.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, a mover of the paired namespace that this unit does not see: `far`,
/// in `legacy::support`, is declared in `main.cpp` only, so it keeps the pair in
/// `r.cpp` once every member `r.cpp` holds stays. The refusal then pins the
/// pair's subjects as U1 keys them (the nominee's movers corpus-wide), not
/// nothing; with `far` staying too the call is kept.
#[test]
fn wp398_paired_nominee_mover_elsewhere_pinned() {
    let m = format!(
        "{WP398_M}namespace legacy {{ namespace support {{ int far() {{ return 0; }} }} }}\n"
    );
    let files = [("e.h", WP398_E), ("r.h", WP398_R), ("r.cpp", WP398_C), ("main.cpp", m.as_str())];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let stay = "stay legacy::support::endian::read\nstay legacy::msgpack::Reader\nstay legacy::support::endian::other";
    let done = converge("wp398_far", &files, &obs, stay);
    let run = engine(&done);
    let lo = WP398_C.find("endian::read<T").unwrap();
    let site = format!("spell_rejected r.cpp+{lo}..{}", lo + "endian::read".len());
    assert_eq!(run.refusals, [site], "{}", done.summary());
    assert_eq!(run.pins, ["legacy::support::far()"], "{}", done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let done =
        converge("wp398_far_cured", &files, &obs, &format!("{stay}\nstay legacy::support::far"));
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert_eq!(case_exits(&done, &["main.cpp", "r.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, a pair of the root: `support::endian::read<T, endianness::big>(p)`
/// is a dependent call (refused, Kiln WP-4464) whose leader `support` is found
/// through `using namespace legacy;`, which U1 pairs. Staying every mover of the
/// root would keep it whole; U1's keys for the root pair are a sample of them
/// (eight at most). `legacy::support` is opened in `e.h`'s root opening beside
/// `endianness`, which moves: the plan splits that opening, so `support` is
/// opened on both sides and the leader is ambiguous whatever of `support`
/// stays. The refusal pins the units of the root openings that hold
/// `legacy::support` (`endianness`, `other`, `s0`..`s2`), not `msgpack`'s; with
/// them staying the call is kept and the rest of the root moves.
#[test]
fn wp398_root_pair_pins_the_leaders_root_openings() {
    let e = WP398_E.replace(
        "inline int other() { return 0; }\n}",
        "inline int other() { return 0; }\n}\ninline int s0() { return 0; }\n\
         inline int s1() { return 1; }\ninline int s2() { return 2; }",
    );
    let c = "#include \"r.h\"
using namespace legacy;
template <class T> int h(const char *p) { return (int)support::endian::read<T, endianness::big>(p); }
int k() { return support::endian::other(); }
int user() { char c = 0; return h<char>(&c) + k(); }
";
    let m = "int user();\nint main() { return user(); }\n";
    let files = [("e.h", e.as_str()), ("r.h", WP398_R), ("r.cpp", c), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let stay = "stay legacy::support::endian::read";
    let done = converge("wp398_root_pair", &files, &obs, stay);
    let run = engine(&done);
    let lo = c.find("support::endian::read").unwrap();
    let site = format!("spell_rejected r.cpp+{lo}..{}", lo + "support::endian::read".len());
    assert_eq!(run.refusals, [site], "{}", done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let want = [
        "legacy::endianness",
        "legacy::support::endian::other()",
        "legacy::support::s0()",
        "legacy::support::s1()",
        "legacy::support::s2()",
    ];
    assert_eq!(run.pins, want, "{}", done.summary());
    let cured =
        want.iter().fold(stay.to_owned(), |p, w| format!("{p}\nstay {}", w.trim_end_matches("()")));
    let done = converge("wp398_root_pair_cured", &files, &obs, &cured);
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let text = engine_text(&done, "r.cpp");
    assert!(text.contains("(int)support::endian::read<T, endianness::big>(p)"), "{text}");
    assert_eq!(case_exits(&done, &["main.cpp", "r.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398 review r3 F9: the root pair of
/// [`wp398_root_pair_pins_the_leaders_root_openings`] with `legacy::support` in
/// a root opening of its own, after one holding `endianness` and three movers
/// `u0`..`u2` that `r.cpp` never names. The refusal pins the units of the root
/// openings that hold `support` (`other`, `s0`..`s2`) and none of U1's keys for
/// the root's pair (a sample of the root's movers, `endianness` among them);
/// staying `support`'s four alone keeps the call and the plan is accepted.
#[test]
fn wp398_root_pair_own_opening_pins_none_of_u1s_keys() {
    let support = "namespace support { namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
template <typename V> V read(const void *p, endianness) { return *(const V *)p; }
inline int other() { return 0; }
}
inline int s0() { return 0; }
inline int s1() { return 1; }
inline int s2() { return 2; }
}";
    let e = format!(
        "#pragma once\nnamespace legacy {{\nenum class endianness {{ big, little }};\n\
         inline int u0() {{ return 0; }}\ninline int u1() {{ return 1; }}\n\
         inline int u2() {{ return 2; }}\n}}\nnamespace legacy {{\n{support}\n}}\n"
    );
    let c = "#include \"r.h\"
using namespace legacy;
template <class T> int h(const char *p) { return (int)support::endian::read<T, endianness::big>(p); }
int k() { return support::endian::other(); }
int user() { char c = 0; return h<char>(&c) + k(); }
";
    let m = "int user();\nint main() { return user(); }\n";
    let files = [("e.h", e.as_str()), ("r.h", WP398_R), ("r.cpp", c), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let stay = "stay legacy::support::endian::read";
    let done = converge("wp398_root_own", &files, &obs, stay);
    let run = engine(&done);
    let lo = c.find("support::endian::read").unwrap();
    let site = format!("spell_rejected r.cpp+{lo}..{}", lo + "support::endian::read".len());
    assert_eq!(run.refusals, [site], "{}", done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let want = [
        "legacy::support::endian::other()",
        "legacy::support::s0()",
        "legacy::support::s1()",
        "legacy::support::s2()",
    ];
    assert_eq!(run.pins, want, "{}", done.summary());
    let cured =
        want.iter().fold(stay.to_owned(), |p, w| format!("{p}\nstay {}", w.trim_end_matches("()")));
    let done = converge("wp398_root_own_cured", &files, &obs, &cured);
    let run = engine(&done);
    assert!(run.accepted && run.edited && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let text = engine_text(&done, "r.cpp");
    assert!(text.contains("(int)support::endian::read<T, endianness::big>(p)"), "{text}");
    assert_eq!(case_exits(&done, &["main.cpp", "r.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, a refusal through a moving bringer pins it: `fun(r, s)` is pasted
/// (`CALL(un, r, s)`) in the staying `legacy::g`, found by ordinary lookup and by
/// argument-dependent lookup through `R` (read-only, stays) and `S`, which
/// moves. The route through `S` is dead, so P0 would spell the pasted name: it is
/// refused (`crossing`) with a pin on `S` (the bringer's unit), and with `S`
/// staying every route holds and the call is kept. Before, the refusal pinned
/// the holder and the found declaration, which stay (`pin_none`).
#[test]
fn wp398_pasted_call_pins_its_moving_bringer() {
    let h = "#pragma once
namespace legacy { struct R {}; template <class A, class B> int fun(A &, B &) { return 1; } }
#define CALL(x, a, b) f##x(a, b)
";
    let a = "#include \"dep/h.h\"
namespace legacy { struct S {}; int g() { R r; S s; return CALL(un, r, s); } int mover() { return 0; } }
";
    let m = "namespace legacy { int g(); int mover(); }
int main() { return legacy::g() + legacy::mover() - 1; }
";
    let files = [("dep/h.h", h), ("a.cpp", a), ("m.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("wp398_pasted_bringer", &files, &obs, "stay legacy::g");
    let run = engine(&done);
    let lo = a.find("CALL(un").unwrap();
    assert_eq!(run.refusals, [format!("crossing a.cpp+{lo}..{}", lo + 4)], "{}", done.summary());
    assert_eq!(run.refusal_subjects, ["legacy::S"]);
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let done =
        converge("wp398_pasted_bringer_cured", &files, &obs, "stay legacy::g\nstay legacy::S");
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert!(engine_text(&done, "a.cpp").contains("return CALL(un, r, s);"));
    assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, a moving bringer on a route [`route_pins`] reads: `f(r, s)` selects
/// `f` of a read-only header's inline namespace `v1`, found by ordinary lookup
/// through `using namespace legacy;` and by argument-dependent lookup through `R`
/// (read-only, stays) and `S`, which moves. The route through `S` is dead and
/// the direct spelling would pass over `v1` unwritten (`inline_view`): the
/// refusal pins every declaration on the routes read, `S`'s unit among them, and
/// with `S` staying the call is kept.
#[test]
fn wp398_inline_view_pins_its_moving_bringer() {
    let h = "#pragma once
namespace legacy { struct R {}; inline namespace v1 { template <class A, class B> int f(A &, B &) { return 1; } } }
";
    let a = "#include \"dep/h.h\"
namespace legacy { struct S {}; int mover() { return 0; } }
using namespace legacy;
int g() { R r; S s; return f(r, s) + mover(); }
";
    let m = "int g();\nint main() { return g() - 1; }\n";
    let files = [("dep/h.h", h), ("a.cpp", a), ("m.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("wp398_inline_bringer", &files, &obs, "");
    let run = engine(&done);
    let lo = a.find("f(r, s)").unwrap();
    assert_eq!(run.refusals, [format!("inline_view a.cpp+{lo}..{}", lo + 1)], "{}", done.summary());
    assert_eq!(run.refusal_subjects, ["legacy::S"]);
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let done = converge("wp398_inline_bringer_cured", &files, &obs, "stay legacy::S");
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    let text = engine_text(&done, "a.cpp");
    assert!(text.contains("return f(r, s) + "), "{text}");
    assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, an instance bringer whose own opening differs by observer: clang puts
/// an implicit instantiation in the opening of the template's declaration the
/// lookup found, the latest one seen. `a.cpp` sees `fwd.h`'s redeclaration of
/// `A` (in an opening that also holds the moving `mover`) last, `b.cpp` sees
/// `h.h`'s definition last, so `A<char>`'s opening, and θ read at the instance,
/// differ between the observers of `u.h`'s `f(A<char>{})`. Read at its
/// template's unit (W4) the bringer is one declaration in both, and the call is
/// kept.
#[test]
fn wp398_instance_bringer_one_unit_across_observers() {
    let fwd = "#pragma once\nnamespace legacy { template <class T> struct A; int mover(); }\n";
    let h = "#pragma once
namespace legacy { template <class T> struct A { T t; }; inline int f(A<char>) { return 1; } }
";
    let u = "#pragma once
#include \"h.h\"
namespace legacy { inline int g() { return f(A<char>{}); } }
";
    let a = "#include \"h.h\"
#include \"fwd.h\"
#include \"u.h\"
namespace legacy { int mover() { return g() + 1; } }
";
    let b = "#include \"fwd.h\"\n#include \"u.h\"\nint main() { return legacy::mover() + legacy::g() - 3; }\n";
    let files = [("fwd.h", fwd), ("h.h", h), ("u.h", u), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &[][..])];
    let done = converge(
        "wp398_instance_observers",
        &files,
        &obs,
        "stay legacy::A\nstay legacy::f(legacy::A<char>)\nstay legacy::g()",
    );
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    assert_eq!(run.pin_none, 0, "{}", done.summary());
    let text = engine_text(&done, "u.h");
    assert!(text.contains("inline int g() { return f(A<char>{}); }"), "{text}");
    assert_eq!(case_exits(&done, &["a.cpp", "b.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, the written form of [`wp398_pasted_call_pins_its_moving_bringer`]'s
/// call: the route through the moving `S` is dead, so the call is spelled.
#[test]
fn wp398_written_call_second_bringer_moves_spelled() {
    let h = "#pragma once
namespace legacy { struct R {}; template <class A, class B> int fun(A &, B &) { return 1; } }
";
    let a = "#include \"dep/h.h\"
namespace legacy { struct S {}; int g() { R r; S s; return fun(r, s); } }
";
    let m = "namespace legacy { int g(); }\nint main() { return legacy::g() - 1; }\n";
    let files = [("dep/h.h", h), ("a.cpp", a), ("m.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("wp398_written_bringer", &files, &obs, "stay legacy::g");
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{:?}\n{}", run.refusals, done.summary());
    let text = engine_text(&done, "a.cpp");
    assert!(text.contains("return ::legacy::fun(r, s);"), "{text}");
    assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)));
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{}", done.summary());
    }
}

/// WP-398, a closure type written at namespace scope (an alias's `decltype` and a
/// variable's initializer) as a bringer: its carrier is itself (its semantic
/// parent is the namespace), so its route is read at its own θ and no parsed
/// shape gives an unseen bringer. Whichever of `call`, `g` stay, every call is
/// kept or spelled and the plan is accepted.
#[test]
fn wp398_namespace_scope_closure_bringer() {
    let h = "#pragma once
namespace legacy {
template <class F> int call(F f) { return f(1); }
using L = decltype([](int v) { return v; });
inline auto lam = [](int v) { return v + 1; };
}
";
    let a = "#include \"h.h\"
namespace legacy { int g() { return call(L{}) + call(lam); } }
using namespace legacy;
int h() { return call(L{}) + call(lam); }
";
    let m =
        "namespace legacy { int g(); }\nint h();\nint main() { return legacy::g() + h() - 6; }\n";
    let files = [("h.h", h), ("a.cpp", a), ("m.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    for (tag, policy) in [
        ("wp398_closure_all_move", ""),
        ("wp398_closure_call_stays", "stay legacy::call"),
        ("wp398_closure_g_stays", "stay legacy::g\nstay legacy::call"),
    ] {
        let done = converge(tag, &files, &obs, policy);
        let run = engine(&done);
        assert_eq!(run.pin_none, 0, "{tag}: {}", done.summary());
        assert!(run.accepted && run.clang_ok, "{tag}: {:?}\n{}", run.refusals, done.summary());
        assert_eq!(case_exits(&done, &["a.cpp", "m.cpp"]), (Some(0), Some(0)), "{tag}");
    }
}

#[test]
fn wp426_rule_m_retains_macro_header_and_stayer() {
    const SOURCE: &str = "#define OPEN namespace legacy { namespace detail {\n\
        #define CLOSE } }\n\
        OPEN\n\
        int keep() { return 1; }\n\
        int move_me() { return keep(); }\n\
        CLOSE\n\
        int main() { return $(legacy::detail::move_me)() - $(legacy::detail::keep)(); }\n";
    let tag = "wp426-rule-m-retained-prefix";
    let done = converge(tag, &[("a.cpp", SOURCE)], &one("a.cpp"), "stay legacy::detail::keep()\n");
    assert_t1_verified(tag, &done, &["a.cpp"]);
    let image = t1_images(&done);
    assert!(image.contains("#define OPEN namespace legacy { namespace detail {"), "{image}");
    assert!(image.contains("namespace acme"), "{image}");
}

#[test]
fn wp426_rule_m_reopens_after_a_middle_stayer() {
    const SOURCE: &str = "#define OPEN namespace legacy { namespace detail {\n\
        #define CLOSE } }\n\
        OPEN\n\
        int before() { return 1; }\n\
        int keep() { return before(); }\n\
        int after() { return keep(); }\n\
        CLOSE\n\
        int main() { return $(legacy::detail::after)() - 1; }\n";
    let tag = "wp426-rule-m-middle-stayer";
    let done = converge(tag, &[("a.cpp", SOURCE)], &one("a.cpp"), "stay legacy::detail::keep()\n");
    assert_t1_verified(tag, &done, &["a.cpp"]);
    let image = t1_images(&done);
    assert!(image.contains("#define OPEN namespace legacy { namespace detail {"), "{image}");
    assert_eq!(image.matches("namespace acme").count(), 2, "{image}");
}

#[test]
fn wp426_rule_m_moves_class_in_demangle_shaped_macro() {
    // A forward declaration makes the class definition a written Redecl.
    // Keep another member in the macro-opened scope to exercise Rule M.
    const SOURCE: &str = "#define OPEN namespace legacy { namespace detail {\n\
        #define CLOSE } }\n\
        OPEN\n\
        int keep() { return 0; }\n\
        class OutputBuffer;\n\
        class OutputBuffer { public: int get() const { return 1; } };\n\
        CLOSE\n\
        int main() { return $(legacy::detail::OutputBuffer){}.get() - 1; }\n";
    let tag = "wp426-rule-m-class-redecl";
    let done = converge(tag, &[("a.cpp", SOURCE)], &one("a.cpp"), "stay legacy::detail::keep()\n");
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(!done.stays("legacy::detail::OutputBuffer"), "{}", done.summary());
    let image = engine_text(&done, "a.cpp");
    assert!(image.contains("acme::detail::OutputBuffer{}.get()"), "{image}");
}

#[test]
fn wp426_rule_m_verifies_both_root_and_nested_companions() {
    const HEADER: &str = "#pragma once\n\
        namespace legacy { int moved(); }\n\
        #define OPEN namespace legacy { namespace detail {\n\
        #define CLOSE } }\n\
        OPEN\n\
        template <class T> struct Keep;\n\
        template <> struct Keep<float> { static constexpr const char *member = \"x\"; };\n\
        struct Lift { static int value() { return 2; } };\n\
        CLOSE\n";
    const SOURCE: &str = "#include \"scope.h\"\n\
        using namespace legacy;\n\
        using namespace legacy::detail;\n\
        constexpr const char *detail::Keep<float>::member;\n\
        using Lift = detail::Lift;\n\
        int legacy::moved() { return Lift::value() + (Keep<float>::member[0] == 'x'); }\n\
        int main() { return moved() - 3; }\n";
    let tag = "wp426-rule-m-directive-companions";
    let done = converge(
        tag,
        &[("scope.h", HEADER), ("ItaniumDemangle.cpp", SOURCE)],
        &one("ItaniumDemangle.cpp"),
        "stay legacy::detail::Keep\n",
    );
    assert_t1_verified(tag, &done, &["ItaniumDemangle.cpp"]);
    assert_eq!(case_exits(&done, &["ItaniumDemangle.cpp"]), (Some(0), Some(0)));
    let image = engine_text(&done, "ItaniumDemangle.cpp");
    // Kiln WP-5273 certifies the retained explicit specialization's member
    // with the rooted qualifier, so both companions can remain in the image.
    assert!(image.contains("using namespace legacy; using namespace ::acme;"), "{image}");
    assert!(
        image.contains("using namespace legacy::detail; using namespace ::acme::detail;"),
        "{image}"
    );
    assert!(
        image.contains("constexpr const char *::legacy::detail::Keep<float>::member;"),
        "{image}"
    );
    assert!(image.contains("int acme::moved()"), "{image}");
}

#[test]
fn wp426_unnamed_namespace_verifies_both_relative_directive_companions() {
    const HEADER: &str = "namespace legacy {\n\
        namespace detail {\n\
        inline int keep() { return 1; }\n\
        inline int lift() { return 2; }\n\
        }\n\
        inline int root() { return 3; }\n\
        }\n";
    const SOURCE: &str = "#include \"scope.h\"\n\
        namespace {\n\
        using namespace legacy;\n\
        using namespace detail;\n\
        int use_both() { return keep() + lift() + root(); }\n\
        }\n\
        int main() { return use_both() - 6; }\n";
    let tag = "wp426-unnamed-relative-directive-companions";
    let done = converge(
        tag,
        &[("scope.h", HEADER), ("ProgramTest.cpp", SOURCE)],
        &one("ProgramTest.cpp"),
        "stay legacy::detail::keep()\n",
    );
    assert_t1_verified(tag, &done, &["ProgramTest.cpp"]);
    let image = engine_text(&done, "ProgramTest.cpp");
    assert!(image.contains("using namespace legacy; using namespace ::acme;"), "{image}");
    assert!(
        image.contains("using namespace ::legacy::detail; using namespace ::acme::detail;"),
        "{image}"
    );
    assert!(done.stays("legacy::detail::keep()"), "{}", done.summary());
    assert!(!done.stays("legacy::detail::lift()"), "{}", done.summary());
    assert!(!done.stays("legacy::root()"), "{}", done.summary());
}

#[test]
#[ignore = "The rename-once macro definition edit is tracked as a Rule M follow-up"]
fn wp426_rule_h_renames_shared_header_once() {
    const HEADER: &str = "#define OPEN namespace legacy { namespace detail {\n";
    const A: &str =
        "#include \"open.h\"\nOPEN int a() { return 1; } } }\nOPEN int b() { return 2; } } }\n";
    const B: &str = "#include \"open.h\"\nOPEN int c() { return 3; } } }\n";
    const UNUSED: &str = "#include \"open.h\"\nint untouched;\n";
    let tag = "wp426-rule-h-shared-header";
    let done = converge(
        tag,
        &[("open.h", HEADER), ("a.cpp", A), ("b.cpp", B), ("unused.cpp", UNUSED)],
        &[("a.cpp", &[]), ("b.cpp", &[]), ("unused.cpp", &[])],
        "",
    );
    assert_t1_verified(tag, &done, &[]);
    assert_eq!(engine_text(&done, "open.h"), "#define OPEN namespace acme { namespace detail {\n");
    assert_eq!(engine_text(&done, "a.cpp"), A);
    assert_eq!(engine_text(&done, "b.cpp"), B);
    assert_eq!(engine_text(&done, "unused.cpp"), UNUSED);
}

#[test]
fn wp430_wrap_uses_pastes_at_macro_member_edges() {
    for (tag, body) in
        [("attribute", "ATTR int hold() { return 7; }"), ("trailing-macro", "int hold() BODY(7)")]
    {
        let source = format!(
            "#define ATTR [[nodiscard]]\n#define BODY(x) {{ return x; }}\n\
             namespace legacy {{\n{body}\nint move_me() {{ return 3; }}\n}}\n\
             int main() {{ return $(legacy::move_me)() + $(legacy::hold)() - 10; }}\n"
        );
        let tag = format!("wp430-{tag}");
        let done = converge(&tag, &[("a.cpp", &source)], &one("a.cpp"), "stay legacy::hold()\n");
        assert_t1_verified(&tag, &done, &["a.cpp"]);
        let image = engine_text(&done, "a.cpp");
        assert!(image.contains("acme::move_me() + legacy::hold()"), "{image}");
        assert!(image.contains(body), "{image}");
    }
}

#[test]
fn wp430_wrap_reopens_anonymous_namespace() {
    let source = "namespace legacy {\n\
        namespace { int hold() { return 7; } }\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() - 10; }\n";
    let tag = "wp430-anonymous-wrap";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::(anonymous namespace)::hold()\n",
    );
    assert_t1_verified(tag, &done, &["a.cpp"]);
    let image = engine_text(&done, "a.cpp");
    assert!(image.contains("namespace legacy { namespace {"), "{image}");
    assert!(image.contains("acme::move_me() + legacy::hold()"), "{image}");
}

#[test]
fn wp430_conditional_holds_only_the_chain_members() {
    let source = "namespace legacy {\n\
        #if 1\n\
        int together() { return 2; }\n\
        int hold() { return 7; }\n\
        #endif\n\
        int later_hold() { return 1; }\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() - 12; }\n";
    let tag = "wp430-conditional-envelope";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::hold()\nstay legacy::later_hold()\n",
    );
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"));
    assert!(!done.stays("legacy::move_me()"));
    assert_eq!(done.rounds.len(), 2);
    assert_eq!(done.rounds[0].len(), 1);
    assert_eq!(done.rounds[0][0].kind, BlockRefusalKind::StayNotHonoured);
    assert_eq!(done.rounds[0][0].pins, [done.fx.key("legacy::together()")]);
}

#[test]
fn wp430_touching_and_separated_conditional_envelopes_hold_their_own_members() {
    for (tag, gap) in
        [("wp430-touching", ""), ("wp430-separated", "int gap_move() { return 0; }\n")]
    {
        let source = format!(
            "namespace legacy {{\n\
             int first_move() {{ return 0; }}\n\
             #if 1\nint hold0() {{ return 1; }}\n#endif\n{gap}\
             #if 1\nint hold() {{ return 7; }}\nint together() {{ return 2; }}\n#endif\n\
             int move_me() {{ return 3; }}\n}}\n\
             int main() {{ return $(legacy::move_me)() + $(legacy::hold)() + \
             $(legacy::hold0)() + $(legacy::together)() + $(legacy::first_move)() - 13; }}\n"
        );
        let done = converge(
            tag,
            &[("a.cpp", &source)],
            &one("a.cpp"),
            "stay legacy::hold()\nstay legacy::hold0()\n",
        );
        assert_t1_verified(tag, &done, &["a.cpp"]);
        assert_eq!(done.stays("legacy::together()"), gap.is_empty(), "{tag}: {}", done.summary());
        assert!(!done.stays("legacy::first_move()"), "{tag}: {}", done.summary());
        assert!(!done.stays("legacy::move_me()"), "{tag}: {}", done.summary());
        if !gap.is_empty() {
            assert!(!done.stays("legacy::gap_move()"), "{}", done.summary());
        }
    }
}

#[test]
fn wp430_adjacent_conditional_wrap_keeps_root_directive_pair() {
    let source = "template<class T> struct Box { T value; };
namespace legacy {
int outside() { return 0; }
namespace yaml {
int moving() { return 2; }
Box<int> read();
}
namespace detail {
#if 1
int held() { return 3; }
#endif
int next() { return 4; }
int moves() { return 5; }
}
}
using namespace legacy;
Box<int> yaml::read() { return {7}; }
int main() { return ::legacy::yaml::read().value + ::legacy::detail::moves() + outside() - 12; }
";
    let tag = "wp430-adjacent-conditional-wrap";
    let done = converge(
        tag,
        &[("a.cpp", source)],
        &one("a.cpp"),
        "stay legacy::detail::held\nstay legacy::detail::next\nstay legacy::yaml::read\n",
    );
    let seam = source.find("int next()").unwrap() as u64;
    assert!(done.out.file_parts.values().flat_map(|part| &part.blocks).any(|block| {
        block.runs.windows(2).any(|runs| runs[0].hi == seam && runs[1].lo == seam)
    }));
    assert_t1_verified(tag, &done, &["a.cpp"]);
    let image = engine_text(&done, "a.cpp");
    assert!(image.contains("#endif\nint next()"), "{image}");
    assert!(image.contains("using namespace ::acme;"), "{image}");
    assert!(image.contains("Box<int> legacy::yaml::read()"), "{image}");
    assert!(!done.stays("legacy::detail::moves()"), "{}", done.summary());
    assert!(!done.stays("legacy::yaml::moving()"), "{}", done.summary());
}

#[test]
fn wp430_include_holds_only_the_members_read_from_its_line() {
    let source = "namespace legacy {\n\
        #include \"includes.h\"\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() - 12; }\n";
    let header = "int hold() { return 7; }\nint together() { return 2; }\n";
    let tag = "wp430-include-envelope";
    let done = converge(
        tag,
        &[("a.cpp", source), ("includes.h", header)],
        &one("a.cpp"),
        "stay legacy::hold()\n",
    );
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"));
    assert!(!done.stays("legacy::move_me()"));
    assert_eq!(done.rounds.len(), 2);
    assert!(done.refused(0, "a.cpp", BlockRefusalKind::IncludeSplit));
    for refusal in &done.rounds[0] {
        assert_eq!(refusal.pins, [done.fx.key("legacy::together()")]);
    }
}

#[test]
fn wp430_macro_shared_by_two_members_remains_atomic() {
    let source = "#define PAIR int hold() { return 7; } int together() { return 2; }\n\
        namespace legacy {\n\
        PAIR\n\
        int move_me() { return 3; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::together)() - 12; }\n";
    let tag = "wp430-macro-shared-envelope";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    assert_t1_verified(tag, &done, &["a.cpp"]);
    assert!(done.stays("legacy::together()"));
    assert!(!done.stays("legacy::move_me()"));
    assert_eq!(done.rounds.len(), 2);
    assert!(done.refused(0, "a.cpp", BlockRefusalKind::MacroBody));
    for refusal in &done.rounds[0] {
        assert_eq!(refusal.pins, [done.fx.key("legacy::together()")]);
    }
}

#[test]
fn wp430_two_members_written_in_one_macro_argument_keep_the_root() {
    let source = "#define KEEP(x) x\n\
        namespace legacy {\n\
        KEEP(int hold() { return 7; } int move_me() { return 3; })\n\
        int other() { return 1; }\n\
        }\n\
        int main() { return $(legacy::move_me)() + $(legacy::hold)() + $(legacy::other)() - 11; }\n";
    let tag = "wp430-two-members-one-argument";
    let done = converge(tag, &[("a.cpp", source)], &one("a.cpp"), "stay legacy::hold()\n");
    assert!(done.refused(0, "a.cpp", BlockRefusalKind::StayNotHonoured), "{}", done.summary());
    assert!(done.refused(0, "a.cpp", BlockRefusalKind::MacroBody), "{}", done.summary());
    assert!(done.stays("legacy::move_me()"), "{}", done.summary());
    assert!(done.stays("legacy::other()"), "{}", done.summary());
    let image = engine(&done);
    assert!(!image.edited, "{:?}", image.refusals);
    assert_eq!(engine_text(&done, "a.cpp"), done.fx.sources[0].1);
}

#[test]
fn wp429_unevaluated_sfinae_traits_move_and_verify() {
    let src = "namespace legacy {
        template<class T> struct HasTraits {
            template<class U> static char test(typename U::type *);
            template<class> static long test(...);
            static constexpr bool value = sizeof(test<T>(nullptr)) == sizeof(char);
        };
        struct Input { using type = int; };
    }
    using type = decltype(legacy::HasTraits<legacy::Input>::value);
    static_assert(sizeof(legacy::HasTraits<legacy::Input>) > 0);
    static_assert(legacy::HasTraits<legacy::Input>::value);";
    let done = converge("wp429-sfinae", &[("u.cpp", src)], &one("u.cpp"), "");
    assert!(!done.stays("legacy::HasTraits"), "{}", done.summary());
    let post = engine_text(&done, "u.cpp");
    assert!(post.contains("decltype(acme::HasTraits<acme::Input>::value)"), "{post}");
    assert!(post.contains("sizeof(acme::HasTraits<acme::Input>)"), "{post}");
    assert_t1_verified("wp429-sfinae", &done, &["u.cpp"]);
}

/// WP-267: the `KnownBitsTest.h` shape. A directive in an unnamed namespace names
/// `legacy`, whose only earlier opening (`kb.h`) moves; a later opening (`late.h`)
/// stays. After the move the old name is not declared at the directive, so its pair
/// cannot keep the old leg (`old_leg_unrenamed`).
const WP267_KB: &str = "#pragma once
namespace legacy {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
}
";
const WP267_KBTEST: &str = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
const WP267_LATE: &str = "#pragma once\nnamespace legacy { constexpr int stays() { return 2; } }\n";

fn wp267_converge(tag: &str, source: &str) -> Done {
    let files = [
        ("kb.h", WP267_KB),
        ("kbtest.h", WP267_KBTEST),
        ("late.h", WP267_LATE),
        ("use.cpp", source),
    ];
    let done = converge(tag, &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    assert!(done.stays("legacy::stays()"), "{}", done.summary());
    assert!(!done.stays("legacy::APInt"), "{}", done.summary());
    done
}

/// WP-267 negative: `stays()`, declared in the later staying opening, is found
/// through the unnamed namespace's directive (by the unnamed namespace's implicit
/// directive at file scope), and Kiln's exact witnesses of that directive say so.
/// The pair cannot keep its old leg, and a new-only directive would drop the
/// stayers' part a lookup used: refused at its `;`, rule `old_leg_unrenamed`, and
/// nothing is written.
#[test]
fn wp267_a_stayer_found_through_an_unnamed_namespace_directive_keeps_the_refusal() {
    let source = "#include \"kbtest.h\"
#include \"late.h\"
int main() { return f(APInt{1}) && stays() == 2 ? 0 : 1; }
";
    let done = wp267_converge("wp267_found_stayer", source);
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    let semi = WP267_KBTEST.find("legacy;").unwrap() + "legacy".len();
    assert_eq!(e.refusals, [format!("directive_visibility_unknown kbtest.h+{semi}..{}", semi + 1)]);
    assert_eq!(e.refusal_codes, ["old_leg_unrenamed"], "{}", done.summary());
}

/// WP-267, the `KnownBitsTest` mixed shape. The unnamed namespace's directive reaches
/// the movers, and `late.h` reopens `legacy` after it with a stayer, so no retarget
/// may name the movers' part alone (WP-266). The fold pairs it behind an old-root
/// stub (`pair_stubbed`): the movers' openings before it leave `legacy` undeclared
/// there, so the image inserts `namespace legacy { }` before the unnamed namespace.
/// Kiln certifies the stub in the projection the pair proofs read, with the plan's
/// respellings (WP-5433, WP-5435), and the translation unit's own pair after
/// `late.h` proves its old leg through the stubbed directive. Before, the directive
/// was refused `u1_basis` and the pair `old_leg_unproved`. The image moves the
/// movers, clang accepts it, it exits as its pre image, and verify verifies it.
#[test]
fn wp267_a_pair_beside_a_directive_that_needs_a_stub_moves_behind_the_stub() {
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let tag = "wp267_stub";
    let done = wp267_converge(tag, source);
    let e = engine(&done);
    let img = t1_images(&done);
    assert!(e.accepted && e.edited && e.clang_ok, "{:?}\n{img}", e.refusals);
    assert!(e.refusals.is_empty() && e.pins.is_empty(), "{:?} {:?}\n{img}", e.refusals, e.pins);
    let kbtest = engine_text(&done, "kbtest.h");
    let stubbed = "#include \"kb.h\"\nnamespace legacy { } namespace {\n\
                   using namespace legacy; using namespace ::acme;\n";
    assert!(kbtest.contains(stubbed), "{kbtest}");
    let post = engine_text(&done, "use.cpp");
    assert!(post.contains("using namespace legacy; using namespace ::acme;\n"), "{post}");
    let (pre, post) = case_exits(&done, &["use.cpp"]);
    assert!(pre.is_some() && pre == post, "{tag}: exit pre={pre:?} post={post:?}\n{img}");
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| o);
        assert!(matches!(outcome, Some(verify_cli::Outcome::Verified)), "{outcome:?}\n{img}");
    }
}

/// WP-267 negative: two `pair_stubbed` directives in two headers, in the unnamed
/// namespace and in `other`. Kiln projects the directive pairs of one opening per
/// session (`DifferentOpening`), so it certifies one stub and refuses the other.
/// That one is refused at its `;` (`stub_unproved`), and nothing is written.
#[test]
fn wp267_a_stub_kiln_does_not_certify_refuses_its_pair() {
    let other = "#pragma once
#include \"kb.h\"
namespace other {
using namespace legacy;
constexpr bool g(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"other.h\"
#include \"late.h\"
int main() { return f(APInt{1}) && other::g(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files = [
        ("kb.h", WP267_KB),
        ("kbtest.h", WP267_KBTEST),
        ("other.h", other),
        ("late.h", WP267_LATE),
        ("use.cpp", source),
    ];
    let done = converge("wp267_stub_refused", &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    assert_eq!(e.refusal_codes, ["stub_unproved"], "{:?}", e.refusals);
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(&done, rel), pre, "{rel} written");
    }
}

/// A `pair_stubbed` negative's outcome: refused at exactly `want` (each site's
/// `directive_visibility_unknown` rule, or `""` for another reason), nothing
/// written, and no verify run.
fn wp267_assert_refused(done: &Done, want: &[(String, &str)]) {
    let e = engine(done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    let got: Vec<(String, &str)> =
        e.refusals.iter().cloned().zip(e.refusal_codes.iter().map(String::as_str)).collect();
    assert_eq!(got, want, "{}", done.summary());
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(done, rel), pre, "{rel} written");
    }
}

/// `directive_visibility_unknown` at `text`'s `needle` in `rel`, its first `len`
/// bytes.
fn wp267_dvu(rel: &str, text: &str, needle: &str, skip: usize, len: usize) -> String {
    let lo = text.find(needle).unwrap() + skip;
    format!("directive_visibility_unknown {rel}+{lo}..{}", lo + len)
}

/// WP-267 review: a macro-spelled nomination of a `pair_stubbed` directive cannot
/// be paired as text, so it is refused at its `using` (`stub_unproved`): kept as
/// written, its old nominee is undeclared there. The translation unit's own pair,
/// whose old leg is then read through it, is refused `old_leg_unproved`.
#[test]
fn wp267_a_macro_spelled_stubbed_directive_is_refused_stub_unproved() {
    let kbtest = "#pragma once
#include \"kb.h\"
#define ZZ_LEGACY legacy
namespace {
using namespace ZZ_LEGACY;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("kbtest.h", kbtest), ("late.h", WP267_LATE), ("use.cpp", source)];
    let done = converge("wp267_macro", &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    let semi = "using namespace legacy;".len() - 1;
    wp267_assert_refused(
        &done,
        &[
            (wp267_dvu("kbtest.h", kbtest, "using namespace ZZ_LEGACY", 0, 5), "stub_unproved"),
            (wp267_dvu("use.cpp", source, "using namespace legacy;", semi, 1), "old_leg_unproved"),
        ],
    );
}

/// `kb.h` with a moving nested namespace `legacy::yaml`, and `late.h` with an empty
/// opening of it in the later staying part: the image declares `legacy::yaml`
/// there beside `acme::yaml`, so `yaml` found through the stubbed directive's pair
/// after `late.h` is ambiguous.
const WP267_KB_YAML: &str = "#pragma once
namespace legacy {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
namespace yaml { constexpr int y() { return 3; } }
}
";
const WP267_LATE_YAML: &str =
    "#pragma once\nnamespace legacy { constexpr int stays() { return 2; } namespace yaml { } }\n";

/// WP-267 review (withheld): a name in a rebuilt file (`gen/use.inc`) that P0
/// would respell through the `pair_stubbed` directive's pair (`yaml`, ambiguous
/// through it) unpairs that directive (WP-379). Withheld from its pair, it would
/// be kept as written with its old nominee undeclared there: it is refused at its
/// `;` (`stub_unproved`) beside the `rebuilt` refusal, and nothing is written.
#[test]
fn wp267_a_stubbed_pair_a_rebuilt_name_unpairs_is_refused() {
    let inc = "constexpr int g() { return yaml::y(); }\n";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
#include \"gen/use.inc\"
int main() { return f(APInt{1}) && legacy::stays() == 2 && g() == 3 ? 0 : 1; }
";
    let files = [
        ("kb.h", WP267_KB_YAML),
        ("kbtest.h", WP267_KBTEST),
        ("late.h", WP267_LATE_YAML),
        ("gen/use.inc", inc),
        ("use.cpp", source),
    ];
    let done = converge("wp267_unpaired", &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    let lo = inc.find("yaml").unwrap();
    let semi = "using namespace legacy;".len() - 1;
    wp267_assert_refused(
        &done,
        &[
            (format!("rebuilt gen/use.inc+{lo}..{}", lo + 4), ""),
            (
                wp267_dvu("kbtest.h", WP267_KBTEST, "using namespace legacy;", semi, 1),
                "stub_unproved",
            ),
        ],
    );
}

/// WP-267 review (demoted): a macro-spelled follower (`using namespace ZZ_YAML;`)
/// walks `yaml` through the `pair_stubbed` directive's pair, where it is ambiguous,
/// and cannot be written from the global namespace, so the walk demotes the pair.
/// Demoted, the directive would be kept as written with its old nominee undeclared
/// there: it is refused at its `;` (`stub_unproved`), and nothing is written.
#[test]
fn wp267_a_stubbed_pair_a_follower_demotes_is_refused() {
    let source = "#include \"kbtest.h\"
#include \"late.h\"
#define ZZ_YAML yaml
using namespace ZZ_YAML;
int main() { return f(APInt{1}) && legacy::stays() == 2 && y() == 3 ? 0 : 1; }
";
    let files = [
        ("kb.h", WP267_KB_YAML),
        ("kbtest.h", WP267_KBTEST),
        ("late.h", WP267_LATE_YAML),
        ("use.cpp", source),
    ];
    let done = converge("wp267_demoted", &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    let semi = "using namespace legacy;".len() - 1;
    wp267_assert_refused(
        &done,
        &[(
            wp267_dvu("kbtest.h", WP267_KBTEST, "using namespace legacy;", semi, 1),
            "stub_unproved",
        )],
    );
}

/// WP-267 review (a session Kiln cannot answer): two `pair_stubbed` directives in
/// one header, the first in an `extern "C++"` block. Kiln refuses the composed
/// session with an error that names no pair conflict (`Unanswerable`: with two
/// pairs it reads each directive's lexical context, and a linkage specification is
/// not a namespace), so P0 drops every stub and asks for the projection again
/// without them. Both stubbed directives are refused (`stub_unproved`), and the
/// translation unit's own pair is read in that projection: its old leg is
/// unproved, so it is refused too, and nothing is written.
#[test]
fn wp267_a_stub_session_kiln_cannot_answer_reads_the_pairs_without_stubs() {
    let kbtest = "#pragma once
#include \"kb.h\"
extern \"C++\" {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a; }
}
namespace {
using namespace legacy;
constexpr bool g(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("kbtest.h", kbtest), ("late.h", WP267_LATE), ("use.cpp", source)];
    let done = converge("wp267_unanswered", &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    let dir = "using namespace legacy;";
    let semi = dir.len() - 1;
    let second = kbtest.rfind(dir).unwrap() + semi;
    wp267_assert_refused(
        &done,
        &[
            (wp267_dvu("kbtest.h", kbtest, dir, semi, 1), "stub_unproved"),
            (
                format!("directive_visibility_unknown kbtest.h+{second}..{}", second + 1),
                "stub_unproved",
            ),
            (wp267_dvu("use.cpp", source, dir, semi, 1), "old_leg_unproved"),
        ],
    );
}

/// WP-267 negative (the condition on the respelling-only retarget): the unnamed
/// namespace's directive reaches no mover, so U1 would retarget it to the movers'
/// part, but a lookup after the later staying part (`late.h`) reaches that part
/// through it. Plain form: `stays()` at file scope, found through the unnamed
/// namespace's implicit directive and its `using namespace legacy;`. Kiln's
/// witnesses of the directive list the stayer, so it is not retargeted: its pair's
/// old leg names the stayers' part only by its old name (`old_leg_unrenamed`), so
/// it is refused, and nothing is written.
#[test]
fn wp267_a_later_stayer_found_through_a_retargetable_directive_is_refused() {
    let source = "#include \"kbtest.h\"
#include \"late.h\"
int main() { return f(legacy::APInt{1}) && stays() == 2 ? 0 : 1; }
";
    let files = [
        ("kb.h", WP267_KB),
        ("kbtest.h", WP267_KBTEST_QUALIFIED),
        ("late.h", WP267_LATE),
        ("use.cpp", source),
    ];
    let done = converge("wp267_later_plain", &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    assert!(done.stays("legacy::stays()"), "{}", done.summary());
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    assert_eq!(e.refusal_codes, ["old_leg_unrenamed"], "{:?}", e.refusals);
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(&done, rel), pre, "{rel} written");
    }
}

/// WP-267 negative, ADL form: `late.h` declares the stayer `stays(const APInt&)`
/// after the directive, and `stays(APInt{1})` at file scope finds it by ordinary
/// lookup through the unnamed namespace's directive (and, before the move, by the
/// argument's namespace too). After the move the argument's namespace is `acme`, so
/// only the directive could still find it: a retarget to the movers' part would
/// lose it. Refused (`old_leg_unrenamed`), and nothing is written.
#[test]
fn wp267_a_later_stayer_found_by_adl_through_a_retargetable_directive_is_refused() {
    let late = "#pragma once
#include \"kb.h\"
namespace legacy { constexpr int stays(const APInt& a) { return a.v + 1; } }
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
int main() { return f(legacy::APInt{1}) && stays(legacy::APInt{1}) == 2 ? 0 : 1; }
";
    let files = [
        ("kb.h", WP267_KB),
        ("kbtest.h", WP267_KBTEST_QUALIFIED),
        ("late.h", late),
        ("use.cpp", source),
    ];
    let policy = "stay legacy::stays\n";
    let done = converge("wp267_later_adl", &files, &[("use.cpp", &[])], policy);
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    assert_eq!(e.refusal_codes, ["old_leg_unrenamed"], "{:?}", e.refusals);
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(&done, rel), pre, "{rel} written");
    }
}

/// A respelling-only case is refused at plan time (WP-267, `refuse_dropped`): U1
/// would retarget the unnamed namespace's directive, which reaches nothing, to the
/// movers' part (`using namespace acme;`) while `late.h` declares the stayers' part
/// after it. Verify reads that as a dropped nomination it cannot pair (the nominee
/// changed, so Kiln's witnesses are never asked: `nominations` 2, no
/// `nominations_clear`) and would reject the reader. Refused instead, arm
/// `dropped_nomination`, at the directive's `using`, pinning the movers' part
/// (`pins`); nothing is written, so verify rejects nothing.
fn wp267_assert_refused_dropped(tag: &str, done: &Done, pins: &[&str]) {
    let e = engine(done);
    assert!(!e.accepted && !e.edited, "{tag}: {}", done.summary());
    let lo = WP267_KBTEST_QUALIFIED.find("using namespace").unwrap();
    let at = format!("directive_visibility_unknown kbtest.h+{lo}..{}", lo + "using".len());
    assert_eq!(e.refusals.first(), Some(&at), "{tag}: {:?}", e.refusals);
    assert_eq!(e.refusal_codes.first().map(String::as_str), Some("dropped_nomination"));
    for pin in pins {
        assert!(e.pins.iter().any(|p| p == pin), "{tag}: {pin} not in {:?}", e.pins);
    }
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(done, rel), pre, "{tag}: {rel} written");
    }
    if verify_target() {
        let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| o);
        assert!(
            !matches!(outcome, Some(verify_cli::Outcome::Rejected(_))),
            "{tag}: verify rejects: {outcome:?}"
        );
    }
}

/// `kbtest.h` with only qualified uses: its directive reaches nothing.
const WP267_KBTEST_QUALIFIED: &str = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy;
constexpr bool f(legacy::APInt a) { return a.v == 1; }
}
";

/// WP-267: the unnamed namespace's directive reaches nothing, and `late.h` declares
/// a stayers' part of `legacy` after it. Its retarget (`using namespace acme;`)
/// would let the translation unit's later pair be proved through the plan's
/// respelling (Kiln WP-5432), and the image would compile and run, but verify
/// would reject the reader for the dropped nomination. Refused at plan time
/// (`dropped_nomination`, `wp267_assert_refused_dropped`); the translation unit's
/// pair, read without the retarget, is refused `old_leg_unproved` as before.
#[test]
fn wp267_a_retarget_dropping_a_later_stayers_part_is_refused_at_plan() {
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(legacy::APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let tag = "wp267_respelled";
    let files = [
        ("kb.h", WP267_KB),
        ("kbtest.h", WP267_KBTEST_QUALIFIED),
        ("late.h", WP267_LATE),
        ("use.cpp", source),
    ];
    let done = converge(tag, &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    assert!(done.stays("legacy::stays()"), "{}", done.summary());
    wp267_assert_refused_dropped(tag, &done, &["legacy::APInt"]);
}

/// WP-267: as above, for a nested nominee (`legacy::inner`, whose retarget would be
/// `acme::inner`): refused at plan time.
#[test]
fn wp267_a_nested_retarget_dropping_a_later_stayers_part_is_refused_at_plan() {
    let kb = "#pragma once
namespace legacy { namespace inner {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
} }
";
    let kbtest = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy::inner;
constexpr bool f(legacy::inner::APInt a) { return a.v == 1; }
}
";
    let late = "#pragma once\nnamespace legacy { namespace inner { constexpr int stays() { return 2; } } }\n";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy::inner;
int main() { return f(legacy::inner::APInt{1}) && legacy::inner::stays() == 2 ? 0 : 1; }
";
    let tag = "wp267_respelled_nested";
    let files = [("kb.h", kb), ("kbtest.h", kbtest), ("late.h", late), ("use.cpp", source)];
    let done = converge(tag, &files, &[("use.cpp", &[])], "stay legacy::inner::stays\n");
    assert!(done.stays("legacy::inner::stays()"), "{}", done.summary());
    wp267_assert_refused_dropped(tag, &done, &["legacy::inner::APInt"]);
}

/// WP-267: beside a directive whose nominee moves whole (`legacy::inner`, read by
/// Kiln's own inferred respelling), the unnamed namespace's directive would still
/// drop the later stayers' part: refused at plan time.
#[test]
fn wp267_a_dropped_part_beside_an_inferred_respelling_is_refused_at_plan() {
    let kb = "#pragma once
namespace legacy {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
namespace inner { constexpr int g() { return 3; } }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
using namespace legacy::inner;
int main() { return f(legacy::APInt{1}) && legacy::stays() == 2 && g() == 3 ? 0 : 1; }
";
    let tag = "wp267_inferred";
    let files = [
        ("kb.h", kb),
        ("kbtest.h", WP267_KBTEST_QUALIFIED),
        ("late.h", WP267_LATE),
        ("use.cpp", source),
    ];
    let done = converge(tag, &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    wp267_assert_refused_dropped(tag, &done, &["legacy::APInt"]);
}

/// WP-267 negative: the plan's relative retarget `acme` would find `tools::acme`
/// at the directive, a different namespace (Kiln refuses such a respelling,
/// `WrongTarget`). The planner refuses the ambiguous destination name first: the
/// movers are pinned and nothing is written.
#[test]
fn wp267_a_retarget_shadowed_at_its_directive_writes_nothing() {
    let tools = "#pragma once
#include \"kb.h\"
namespace tools {
namespace acme { constexpr int unrelated = 0; }
using namespace legacy;
constexpr bool f(legacy::APInt a) { return a.v == 1; }
}
";
    let source = "#include \"tools.h\"
#include \"late.h\"
using namespace tools;
using namespace legacy;
int main() { return f(legacy::APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("tools.h", tools), ("late.h", WP267_LATE), ("use.cpp", source)];
    let done = converge("wp267_shadowed", &files, &[("use.cpp", &[])], "stay legacy::stays\n");
    assert!(done.refused(0, "kb.h", BlockRefusalKind::ToAmbiguous), "{}", done.summary());
    assert!(done.stays("legacy::APInt"), "{}", done.summary());
    let e = engine(&done);
    assert!(!e.accepted && !e.edited, "{}", done.summary());
    for (rel, pre, _) in &done.fx.sources {
        assert_eq!(&engine_text(&done, rel), pre, "{rel} written");
    }
}
