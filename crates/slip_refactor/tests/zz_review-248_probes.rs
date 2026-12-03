//! zz probes, review of WP-248 (not for merge). Harness copied from relocate_requalify.rs.
//! WP-248 (195-K K1): the placement world π and the row census, no edits
//! (`docs/wp/WP-248.md`, `spec/migrate.md` §11.1–§11.3, design
//! `docs/design/notes/195k-requalify-propose-then-judge.md` §2.2–§2.5).

#![allow(dead_code, unused_imports)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_digest::query::Keys;
use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::written_refs::WrittenRefId;
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::sites::Sites;
use slip_kiln::tree::Tree;
use slip_model::hash::content_digest;
use slip_model::migrate::{
    BasisLookup, BlockRefusal, BlockRefusalKind, FileBasisPart, MigrateRule, Policy,
};
use slip_model::transform::Ownership;
use slip_model::{Digest, Phase};
use slip_reduce::Shards;
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, fold};
use slip_refactor::relocate::blocks::{MigrateClaimBuilder, plan_blocks};
use slip_refactor::relocate::requalify::{
    ContestTally, Proposal, RowClass, Side, World, census_unit, survey_unit,
};
use slip_refactor::relocate::{BlobSink, extract_facts, publish_facts};

fn rule() -> MigrateRule {
    MigrateRule::parse("legacy", "acme").unwrap()
}

#[derive(Default)]
struct TestStore(BTreeMap<Digest, Vec<u8>>);

impl BlobSink for TestStore {
    fn has_blob(&self, id: &Digest) -> Result<bool, String> {
        Ok(self.0.contains_key(id))
    }
    fn put_blob(&mut self, id: &Digest, bytes: &[u8]) -> Result<(), String> {
        self.0.insert(*id, bytes.to_vec());
        Ok(())
    }
}

impl BlobStore for TestStore {
    fn get(&self, id: &Digest) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(id).cloned())
    }
}

struct TestFiles(BTreeMap<Vec<u8>, Vec<u8>>);

impl FileSource for TestFiles {
    fn read_file(&self, path: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(self.0.get(path).cloned())
    }
}

struct TestShards(Vec<(Digest, Vec<u8>)>);

impl Shards for TestShards {
    fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
        Ok(Some(self.0[i].1.clone()))
    }
    fn len(&self) -> usize {
        self.0.len()
    }
    fn observer(&self, i: usize) -> Digest {
        self.0[i].0
    }
}

/// One row as a test sees it.
#[derive(Clone, Debug)]
struct RowView {
    file: String,
    line: u32,
    /// The whole written name (qualifier included), or `<macro>`.
    text: String,
    role: &'static str,
    class: RowClass,
    proposal: Proposal,
    /// `spell_<side> <namespace>` for a spell.
    proposal_text: String,
    /// The row's recorded declaration (found, else entity): file:line and π.
    found_at: String,
}

/// One declaration's π as a test sees it.
#[derive(Clone, Debug)]
struct DeclView {
    name: String,
    line: u32,
    side: Side,
}

/// What one observer's round-1 pass returns.
#[derive(Debug)]
struct Seen {
    rows: Vec<RowView>,
    decls: Vec<DeclView>,
    h_violations: Vec<String>,
    counters: BTreeMap<String, u64>,
    census: Result<(), String>,
    sites: Vec<slip_refactor::relocate::requalify::SiteProposal>,
    /// World::build's answer on a builder holding one insertion claim.
    insertion_build: Result<(), String>,
}

impl Seen {
    fn row(&self, line: u32, text: &str) -> &RowView {
        let found: Vec<&RowView> =
            self.rows.iter().filter(|r| r.line == line && r.text == text).collect();
        assert!(
            found.len() == 1,
            "expected exactly one row `{text}` on line {line}, got {}: rows {:#?}",
            found.len(),
            self.rows
        );
        found[0]
    }

    fn side(&self, name: &str, line: u32) -> Side {
        let found: Vec<&DeclView> =
            self.decls.iter().filter(|d| d.name == name && d.line == line).collect();
        assert!(
            !found.is_empty(),
            "no declaration `{name}` on line {line}: decls {:#?}",
            self.decls
        );
        let s = found[0].side;
        assert!(found.iter().all(|d| d.side == s), "{name} line {line}: {found:?}");
        s
    }
}

/// A case: files (relative path, text), the read-only subdirectory (if any),
/// the policy, the observers' main files.
struct Case<'a> {
    name: &'a str,
    files: &'a [(&'a str, &'a str)],
    readonly: Option<&'a str>,
    policy: &'a str,
    mains: &'a [&'a str],
    /// A change to `a.cpp`'s basis part after the fold (a refusal the fold does not
    /// make from these files).
    patch_a: Option<fn(&mut FileBasisPart)>,
}

fn line_of(unit: &Unit<'_>, loc: Loc) -> (String, u32) {
    let sm = unit.sm();
    let exp = if loc.is_macro() { sm.expansion_loc(loc) } else { loc };
    match sm.line_col(exp) {
        Some(lc) => {
            let name = sm.file_name(lc.file);
            let base = name.rsplit('/').next().unwrap_or(name).to_owned();
            (base, lc.line)
        }
        None => ("<none>".to_owned(), 0),
    }
}

fn written_text(unit: &Unit<'_>, id: WrittenRefId) -> String {
    let sm = unit.sm();
    let wr = &unit.ast().written_refs;
    let r = wr.get(id);
    let lo = wr.qualified_lo(id);
    if lo.is_macro() || r.range.hi.is_macro() {
        return "<macro>".to_owned();
    }
    match (sm.offset_of(lo), sm.offset_of(r.range.hi)) {
        (Some((file, start)), Some((end_file, end))) if file == end_file && start <= end => {
            let text = sm.text(file);
            text.get(start as usize..end as usize).unwrap_or("<range>").to_owned()
        }
        _ => "<range>".to_owned(),
    }
}

type Basis = (slip_model::migrate::BasisRoot, BTreeMap<Digest, Vec<u8>>);

fn observe(unit: &Unit<'_>, own: &Ownership, basis: &Basis) -> Seen {
    let r = rule();
    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
    let sites = Sites::new(unit, own);
    let fref = |f: FileId| sites.file_ref(f);
    let survey = survey_unit(unit, &r, own, &basis.0, &basis.1, &fref, &sp).unwrap();
    let census = census_unit(unit, &r, own, &basis.0, &basis.1, &fref, &sp).map(|_| ());

    // π of every declaration with an extent, through the public world.
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path: &sp,
        inclusions: unit.inclusions(),
    };
    let mut keys = Keys::new(&input);
    let mut lookup = BasisLookup::new(&basis.0, &basis.1);
    let mut builder = MigrateClaimBuilder::new();
    builder.waive_unplanned();
    plan_blocks(unit, &r, own, &mut keys, &mut lookup, &fref, &sp, &mut builder).unwrap();
    let insertion_build = {
        let mut b2 = MigrateClaimBuilder::new();
        let main = unit.main_file().unwrap();
        let claim = slip_model::edits::InsertClaim {
            file: 0,
            at: 0,
            side: slip_model::edits::Side::Before,
            rank: 0,
            stance: slip_model::edits::InsertStance::Keep,
            token: None,
            pieces: Vec::new(),
            subjects: Vec::new(),
            reason: slip_model::edits::Reason::None,
            tiers: slip_model::edits::tiers::T0,
            macro_site: None,
            votes: 1,
            notes: Vec::new(),
        };
        b2.push_insertion(main, claim, None, &fref).unwrap();
        World::build(unit, &r, own, &b2).map(|_| ())
    };
    let mut world = World::build(unit, &r, own, &builder).unwrap();
    let ast = unit.ast();
    let mut decls = Vec::new();
    for d in ast.decls.ids() {
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let (_, line) = line_of(unit, ext.name.lo);
        decls.push(DeclView { name: slip_digest::display_name(ast, d), line, side: world.side(d) });
    }

    let rows = survey
        .rows
        .iter()
        .map(|row| {
            let wr = &ast.written_refs;
            let (file, line) = line_of(unit, wr.get(row.id).range.lo);
            let proposal_text = survey
                .sites
                .iter()
                .find(|s| row.site.is_some_and(|(_, lo, hi)| s.lo == lo && s.hi == hi))
                .map_or_else(|| row.proposal.name().to_owned(), |s| s.proposal.clone());
            RowView {
                file,
                line,
                text: written_text(unit, row.id),
                role: wr.get(row.id).role.spelling(),
                class: row.class,
                proposal: row.proposal,
                proposal_text,
                found_at: {
                    let r = wr.get(row.id);
                    match r.found.or(r.entity) {
                        Some(fd) => {
                            let loc = ast.decl_extents.get(fd).map(|e| e.name.lo);
                            let (ff, fl) = loc.map_or(("<none>".to_owned(), 0), |l| line_of(unit, l));
                            format!("{}@{ff}:{fl} {:?}", slip_digest::display_name(ast, fd), world.side(fd))
                        }
                        None => "-".to_owned(),
                    }
                },
            }
        })
        .collect();
    Seen {
        rows,
        decls,
        h_violations: survey.h_violations.iter().map(|v| v.unit.clone()).collect(),
        counters: survey.counters.iter().map(|c| (c.name.clone(), c.value)).collect(),
        census,
        sites: survey.sites.clone(),
        insertion_build,
    }
}

/// Folds the case (round 0) and runs K1 on every main file (round 1).
fn run(c: &Case<'_>) -> Vec<Seen> {
    let file_pairs: Vec<(&str, &[u8])> = c.files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), c.name, &file_pairs).unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: c.readonly.map(|d| vec![format!("{root}/{d}").into_bytes()]).unwrap_or_default(),
        rebuilt: Vec::new(),
    };
    let inc = format!("-I{root}");
    let observers: Vec<_> = c.mains.iter().map(|m| tree.observer(m, "c++20", &[&inc])).collect();
    let policy = Policy::parse(c.policy).unwrap();

    let mut store = TestStore::default();
    let mut r0 = Vec::new();
    for obs in &observers {
        let obs_c = obs.clone();
        let own_c = ownership.clone();
        let (mut shard, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    extract_facts(unit, &rule(), &own_c, &sp)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        shard.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
        r0.push((obs.id, shard.to_bytes()));
    }
    let mem_files = TestFiles(
        c.files
            .iter()
            .map(|&(k, v)| (format!("{root}/{k}").into_bytes(), v.as_bytes().to_vec()))
            .collect(),
    );
    let mut opts = FoldOptions::new(rule(), ownership.clone());
    opts.policy = policy;
    let folded = fold(&TestShards(r0), &store, &mem_files, &mut opts).unwrap();
    let mut root_part = folded.basis.clone();
    let mut parts = folded.parts_bytes.clone();
    if let Some(patch) = c.patch_a {
        let abs_a = format!("{root}/a.cpp").into_bytes();
        let slot = root_part.files.iter_mut().find(|r| r.file == abs_a).expect("a.cpp has a part");
        let mut part = FileBasisPart::from_bytes(&parts[&slot.part]).unwrap();
        patch(&mut part);
        let bytes = part.to_bytes();
        slot.part = content_digest(&bytes);
        parts.insert(slot.part, bytes);
    }
    let basis = std::sync::Arc::new((root_part, parts));

    let mut out = Vec::new();
    for obs in &observers {
        let obs_c = obs.clone();
        let own_c = ownership.clone();
        let basis_c = basis.clone();
        let (_, seen) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    observe(unit, &own_c, &basis_c)
                })
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        out.push(seen.expect("the unit parsed"));
    }
    out
}

fn one(name: &str, files: &[(&str, &str)], readonly: Option<&str>, policy: &str) -> Seen {
    let main = files[files.len() - 1].0;
    run(&Case { name, files, readonly, policy, mains: &[main], patch_a: None }).pop().unwrap()
}

fn dump(s: &Seen) -> String {
    let mut out = String::new();
    for r in &s.rows {
        let _ = writeln!(
            out,
            "  {}:{} `{}` role={} class={:?} p0={} found={}",
            r.file, r.line, r.text, r.role, r.class, r.proposal_text, r.found_at
        );
    }
    out
}

// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Review probes

#[test]
fn zz_t_template_forward_redecl() {
    let s = one(
        "zz-r248-t-tmpl",
        &[("a.cpp", "namespace legacy {\ntemplate <class T> struct Q {};\ntemplate <class T> struct Q;\nstruct S {};\nstruct S;\n}\n")],
        None,
        "",
    );
    let d = dump(&s);
    println!("{d}");
    let r = s.row(3, "Q");
    println!("Q role={} class={:?}", r.role, r.class);
    assert_eq!(r.class, RowClass::T, "{d}");
}

#[test]
fn zz_t_friend_in_class_template() {
    let s = one(
        "zz-r248-friend-tmpl",
        &[("a.cpp", "namespace legacy {\nstruct F;\ntemplate <class T> struct H { friend struct F; };\nstruct G { friend struct F; };\n}\n")],
        None,
        "",
    );
    let d = dump(&s);
    println!("{d}");
    assert_eq!(s.row(3, "F").class, RowClass::D, "{d}");
    assert_eq!(s.row(4, "F").class, RowClass::D, "{d}");
}

#[test]
fn zz_h_deduction_guide() {
    let s = one(
        "zz-r248-dguide",
        &[("a.cpp", "namespace legacy {\ntemplate <class T> struct A { A(T) {} };\ntemplate <class T> A(T) -> A<T>;\n}\nlegacy::A a{1};\n")],
        None,
        "",
    );
    println!("h={:?} census={:?}", s.h_violations, s.census);
    println!("{:#?}", s.decls);
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
}

#[test]
fn zz_ns_name_include_order() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int dd() { return 0; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { return legacy::g(); }\n"),
        ("a.cpp", "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"s.h\"\nint a() { return u(); }\n"),
        ("b.cpp", "#include \"own.h\"\n#include \"dep/d.h\"\n#include \"s.h\"\nint b() { return u(); }\n"),
    ];
    let seen = run(&Case {
        name: "zz-r248-nsorder",
        files: &files,
        readonly: Some("dep"),
        policy: "",
        mains: &["a.cpp", "b.cpp"],
        patch_a: None,
    });
    let mut tally = ContestTally::default();
    for s in &seen {
        println!("observer:\n{}", dump(s).lines().filter(|l| l.contains("s.h")).collect::<Vec<_>>().join("\n"));
        tally.add(&s.sites);
    }
    println!("{tally:?} contested={}", tally.contested());
    assert_eq!(tally.contested(), 0, "a namespace-name row's P0 depends on include order");
}

#[test]
fn zz_world_insertion_fails_build() {
    let s = one(
        "zz-r248-insert",
        &[("a.cpp", "namespace legacy {\nint f() { return 1; }\n}\n")],
        None,
        "",
    );
    let e = s.insertion_build.unwrap_err();
    assert!(e.contains("insertion claim"), "{e}");
}

#[test]
fn zz_holder_lexical_not_semantic() {
    // §11.1: the holder's placement is lexical. `int legacy::k() { return f(); }` at
    // file scope is Out (its holder is k's definition, written outside every opening),
    // so the unqualified `f` (M) is spelled toward M; read semantically it would keep.
    let s = one(
        "zz-r248-holder",
        &[("a.cpp", "namespace legacy {\nint f();\nint k();\n}\nint legacy::k() { return f(); }\n")],
        None,
        "",
    );
    let d = dump(&s);
    println!("{d}");
    let r = s.row(5, "f");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_m legacy", "{d}");
}

#[test]
fn zz_world_macro_spelled_opening() {
    // An owned macro body spells the root (`spec/migrate.md` §9: the opening is renamed
    // by a tier-2 `replace` at the macro body's token). Its members move: π must be M.
    let s = one(
        "zz-r248-macro-open",
        &[(
            "a.cpp",
            "#define NSNAME legacy\nnamespace NSNAME {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    println!("{d}\n{:#?}", s.decls.iter().filter(|x| x.line <= 3).collect::<Vec<_>>());
    println!("h={:?} census={:?}", s.h_violations, s.census);
    // On main the opening is refused `macro_body` (ledger row 49), so not applied: S.
    assert_eq!(s.side("legacy::f()", 3), Side::S, "{d}");
    assert_eq!(s.row(5, "legacy::f").proposal_text, "keep", "{d}");
}

#[test]
fn zz_world_macro_invocation_opening() {
    // libc++'s shape: a macro writes the whole opening (`_LIBCPP_BEGIN_NAMESPACE_STD`).
    let s = one(
        "zz-r248-macro-begin",
        &[(
            "a.cpp",
            "#define BEGIN_NS namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int f() { return 1; }\nEND_NS\nint u() { return legacy::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    println!("{d}\n{:#?}", s.decls.iter().filter(|x| x.line <= 4).collect::<Vec<_>>());
    println!("h={:?} census={:?} counters={:?}", s.h_violations, s.census, s.counters.get("m4.rq.unplanned_waived"));
    assert_eq!(s.side("legacy::f()", 4), Side::S, "{d}");
}

#[test]
fn zz_contest_from_h_violating_forward_decl() {
    // The LLVM `SmallString` shape: a stayer defined in a kept opening and forward-
    // declared in a renamed (mixed, unwired) opening. Which redeclaration lookup finds
    // depends on include order, so observers' P0 differ at the use in a shared header.
    let files = [
        ("s.h", "#pragma once\nnamespace legacy { template <unsigned N> struct S { char b[N]; }; }\n"),
        ("fwd.h", "#pragma once\nnamespace legacy { template <unsigned> struct S; inline int m() { return 1; } }\n"),
        ("use.h", "#pragma once\nnamespace legacy { inline int t() { S<4> x; return sizeof x + m(); } }\n"),
        ("a.cpp", "#include \"s.h\"\n#include \"fwd.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n"),
        ("b.cpp", "#include \"fwd.h\"\n#include \"s.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n"),
    ];
    let seen = run(&Case {
        name: "zz-r248-fwd-contest",
        files: &files,
        readonly: None,
        policy: "stay legacy::S\n",
        mains: &["a.cpp", "b.cpp"],
        patch_a: None,
    });
    let mut tally = ContestTally::default();
    for s in &seen {
        println!("h={:?}\n{}", s.h_violations, dump(s).lines().filter(|l| l.contains("use.h")).collect::<Vec<_>>().join("\n"));
        tally.add(&s.sites);
    }
    println!("contested={}", tally.contested());
    assert!(seen.iter().all(|s| !s.h_violations.is_empty()));
    assert_eq!(tally.contested(), 1);
}

#[test]
fn zz_class_order_l_x_o() {
    // RQ-2 first match: a local in a macro argument is L (L before X); an operator in a
    // read-only file is X (X before O).
    let s = one(
        "zz-r248-order",
        &[
            ("dep/dep.h", "namespace legacy {\nstruct V {};\ninline V operator+(V, V) { return {}; }\ninline V w() { return V{} + V{}; }\n}\n"),
            ("a.cpp", "#include \"dep/dep.h\"\n#define ID(x) (x)\nnamespace legacy {\ninline int k(int p) { return ID(p); }\n}\n"),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    println!("{d}");
    let p: Vec<&RowView> = s.rows.iter().filter(|r| r.file == "a.cpp" && r.line == 4 && r.role == "expr").collect();
    assert!(!p.is_empty() && p.iter().all(|r| r.class == RowClass::L), "{d}");
    let op: Vec<&RowView> = s.rows.iter().filter(|r| r.file == "dep.h" && r.role == "operator").collect();
    assert!(!op.is_empty() && op.iter().all(|r| r.class == RowClass::X), "{d}");
}
