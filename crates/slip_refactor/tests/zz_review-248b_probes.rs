//! Review 248b probes (WP-248 FR1 re-check). Harness copied from relocate_requalify.rs.
//! WP-248 (195-K K1): the placement world π and the row census, no edits
//! (`docs/wp/WP-248.md`, `spec/migrate.md` §11.1–§11.3, design
//! `docs/design/notes/195k-requalify-propose-then-judge.md` §2.2–§2.5).

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use slip_digest::query::Keys;
use slip_kiln::ParseOptions;
use slip_kiln::Unit;
use slip_kiln::kiln::ast::written_refs::WrittenRefId;
use slip_kiln::kiln::source::{FileId, Loc};
use slip_kiln::ranges;
use slip_kiln::sites::{Located, Sites};
use slip_kiln::tree::Tree;
use slip_model::edits::{Stance, tiers};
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
    /// `World::build` on the plan plus one insertion claim (F2).
    insertion_build: Result<(), String>,
    /// Every root opening whose name is not a tier-0 file token (F8).
    macro_roots: Vec<MacroRoot>,
    /// A `replace` planted at the `NSNAME` invocation of `namespace NSNAME {`:
    /// `World::build`'s result and π of `legacy::f()`.
    invocation_plant: Option<Result<Option<Side>, String>>,
}

/// A root opening whose name is not a tier-0 file token, as the plan and the world
/// see it (WP-248 FR1, F8).
#[derive(Debug)]
struct MacroRoot {
    /// How Kiln's sites locate its name token.
    located: Located,
    /// Every claim of the unit's plan (unwaived): stance and reason.
    claims: Vec<(Stance, slip_model::edits::Reason)>,
    /// `World::build` once a `replace` is planted where a rename of it would be
    /// written: the token's file range (tier 1), or the token as spelled in the
    /// macro body (tier 2, 193-G2).
    planted: Result<(), String>,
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
    let builder = plan(unit, own, basis, &fref, &sp, true);
    let mut world = World::build(unit, &r, own, &builder).unwrap();
    let ast = unit.ast();
    let insertion_build = insertion_build(unit, own, &fref);
    let macro_roots = macro_roots(unit, own, basis, &fref, &sp);
    let invocation_plant = {
        let main = unit.main_file().unwrap();
        let text = unit.sm().text(main).to_owned();
        text.find("namespace NSNAME {").map(|at| {
            let lo = (at + 10) as u64;
            let hi = lo + 6;
            let mut b = plan(unit, own, basis, &fref, &sp, true);
            b.push_replace(main, lo, hi, Vec::new(), Vec::new(), tiers::T0, None, &fref).unwrap();
            World::build(unit, &r, own, &b).map(|mut w| {
                let ast = unit.ast();
                ast.decls
                    .ids()
                    .filter(|&d| slip_digest::display_name(ast, d) == "legacy::f()")
                    .map(|d| w.side(d))
                    .next()
            })
        })
    };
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
        macro_roots,
        invocation_plant,
    }
}

type FileRefs<'a> = dyn Fn(FileId) -> Option<slip_model::FileRef> + 'a;

/// `plan_blocks` for the unit into a fresh builder (waived when `waive`).
fn plan(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
    waive: bool,
) -> MigrateClaimBuilder {
    let input = slip_digest::Input {
        ast: unit.ast(),
        sm: unit.sm(),
        subject_path: sp,
        inclusions: unit.inclusions(),
    };
    let mut keys = Keys::new(&input);
    let mut lookup = BasisLookup::new(&basis.0, &basis.1);
    let mut builder = MigrateClaimBuilder::new();
    if waive {
        builder.waive_unplanned();
    }
    plan_blocks(unit, &rule(), own, &mut keys, &mut lookup, fref, sp, &mut builder).unwrap();
    builder
}

/// `World::build` on a builder holding one insertion claim (F2).
fn insertion_build(unit: &Unit<'_>, own: &Ownership, fref: &FileRefs<'_>) -> Result<(), String> {
    let mut b = MigrateClaimBuilder::new();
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
        tiers: tiers::T0,
        macro_site: None,
        votes: 1,
        notes: Vec::new(),
    };
    b.push_insertion(unit.main_file().unwrap(), claim, None, fref).unwrap();
    World::build(unit, &rule(), own, &b).map(|_| ())
}

/// Every root opening whose name is not a tier-0 file token (F8).
fn macro_roots(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
) -> Vec<MacroRoot> {
    let ast = unit.ast();
    let sites = Sites::new(unit, own);
    let mut out = Vec::new();
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != slip_kiln::kiln::ast::decl::DeclKind::Namespace
            || slip_digest::display_name(ast, d) != "legacy"
        {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let located = sites.name_token(ext.name, b"legacy");
        let (plant, tier) = match located {
            Located::At { tier: tiers::T0, macro_site: None, .. } => continue,
            Located::At { file, lo, hi, tier, .. } => (Some((file, lo, hi)), tier),
            Located::Refused { .. } => {
                let spelled = ranges::spelled_range(unit.sm(), ext.name)
                    .map(|(f, lo, hi)| (f, u64::from(lo), u64::from(hi)));
                (spelled, tiers::T2)
            }
        };
        let (pf, plo, phi) = plant.expect("a site to plant a replace at");
        let mut planted = plan(unit, own, basis, fref, sp, true);
        planted.push_replace(pf, plo, phi, Vec::new(), Vec::new(), tier, None, fref).unwrap();
        let planted = World::build(unit, &rule(), own, &planted).map(|_| ());
        // The plan as written (these fixtures hold one root opening).
        let (edits, _, _) = plan(unit, own, basis, fref, sp, false).finish(content_digest(b"rq"));
        let claims = edits.claims.iter().map(|c| (c.stance, c.reason)).collect();
        out.push(MacroRoot { located, claims, planted });
    }
    out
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
            "  {}:{} `{}` role={} class={:?} p0={}",
            r.file, r.line, r.text, r.role, r.class, r.proposal_text
        );
    }
    out
}

fn tally_of(name: &str, files: &[(&str, &str)], readonly: Option<&str>, policy: &str, mains: &[&str]) -> (ContestTally, Vec<Seen>) {
    let seen = run(&Case { name, files, readonly, policy, mains, patch_a: None });
    let mut tally = ContestTally::default();
    for s in &seen {
        tally.add(&s.sites);
    }
    (tally, seen)
}

fn site_dump(s: &Seen) -> String {
    let mut out = String::new();
    for x in &s.sites {
        let _ = writeln!(
            out,
            "  {}:{}..{} {} breaks_h={}",
            String::from_utf8_lossy(&x.path).rsplit('/').next().unwrap_or(""),
            x.lo,
            x.hi,
            x.proposal,
            x.found_breaks_h
        );
    }
    out
}

// --- Q2: F8 site match -------------------------------------------------------

/// Q2: a `replace` at the macro INVOCATION of a macro-spelled opening name
/// (`namespace NSNAME {`, `#define NSNAME legacy`) is not at Kiln's `at` (the body
/// token), so F8 does not see it: `World::build` succeeds and π reads `S` for a
/// member of an opening the plan renames. Desired: fail closed.
#[test]
fn zz_f8_replace_at_invocation_fails_closed() {
    let s = one(
        "zz248b-inv",
        &[(
            "a.cpp",
            "#define NSNAME legacy\nnamespace NSNAME {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
        )],
        None,
        "",
    );
    let got = s.invocation_plant.clone().expect("the probe planted");
    assert!(got.is_err(), "a replace at the invocation was accepted; π of legacy::f() = {got:?}");
}

/// Q2: the `namespace` keyword in a macro, the name a file token: a plain tier-0
/// rename, π = M, no error.
#[test]
fn zz_f8_keyword_in_macro_name_in_file() {
    let s = one(
        "zz248b-kw",
        &[(
            "a.cpp",
            "#define NAMESPACE namespace\nNAMESPACE legacy {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
        )],
        None,
        "",
    );
    assert!(s.census.is_ok(), "{:?}", s.census);
    assert_eq!(s.side("legacy::f()", 3), Side::M, "{}", dump(&s));
    assert!(s.macro_roots.is_empty(), "{:?}", s.macro_roots);
}

/// Q2: a nested opening whose inner name is macro-spelled; the root name token is
/// tier 0: renamed, no error.
#[test]
fn zz_f8_nested_inner_name_macro() {
    let s = one(
        "zz248b-nest",
        &[(
            "a.cpp",
            "#define IN inner\nnamespace legacy::IN {\ninline int f() { return 1; }\n}\nint u() { return legacy::inner::f(); }\n",
        )],
        None,
        "",
    );
    assert!(s.census.is_ok(), "{:?}", s.census);
    assert_eq!(s.side("legacy::inner::f()", 3), Side::M, "{}", dump(&s));
}

// --- Q3: contested_h -----------------------------------------------------------

/// Q3: `ContestTally` ORs `found_breaks_h` over observers, so a site is
/// `contested_h` when ANY observer's found declaration breaks H, even when that
/// observer agrees with the majority and the contest stands without it. `f(1)` in a
/// shared header resolves by the visible overloads: b sees only the owned
/// `f(long)` (M, keep), c sees the dependency's `f(int)` (S, spell_s): contested,
/// no H break. a also sees `f(int)`, but through its redeclaration in a renamed
/// opening (π M, σ S: H broken), so a says keep like b. The b/c contest is
/// unchanged; the tally now calls it a broken basis.
#[test]
fn zz_contested_h_or_across_observers() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        ("fwd.h", "#pragma once\nnamespace legacy { int f(int); inline int mm() { return 1; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int f(long) { return 1; } }\n"),
        ("use.h", "#pragma once\nnamespace legacy { inline int t() { return f(1); } }\n"),
        ("a.cpp", "#include \"dep/d.h\"\n#include \"fwd.h\"\n#include \"own.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n"),
        ("b.cpp", "#include \"own.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n"),
        ("c.cpp", "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"use.h\"\nint c() { return legacy::t(); }\n"),
    ];
    let (bc, seen_bc) = tally_of("zz248b-or-bc", &files, Some("dep"), "", &["b.cpp", "c.cpp"]);
    let (abc, seen) = tally_of("zz248b-or-abc", &files, Some("dep"), "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d: String = seen.iter().chain(seen_bc.iter()).map(|s| format!("h={:?}\n{}{}", s.h_violations, dump(s), site_dump(s))).collect();
    eprintln!("{d}\nbc: contested={} h={}\nabc: contested={} h={}", bc.contested(), bc.contested_h(), abc.contested(), abc.contested_h());
    assert_eq!(bc.contested(), 1, "b and c contest without any H break: {d}");
    assert_eq!(bc.contested_h(), 0, "{d}");
    assert_eq!(abc.contested(), 1, "{d}");
    assert_eq!(abc.contested_h(), 0, "the b/c contest is counted contested_h once a (agreeing with b) is added: {d}");
}

/// Q3: a found using-shadow in a moving opening is legitimately `M` (§11.3) and is
/// no member H checks (h_violations skips shadows); its target `S` breaks H
/// elsewhere in the unit. The site is flagged `found_breaks_h` all the same.
#[test]
fn zz_found_breaks_h_using_shadow() {
    let s = one(
        "zz248b-shadow",
        &[
            ("s.h", "#pragma once\nnamespace legacy { struct S { char b[4]; }; }\n"),
            ("fwd.h", "#pragma once\nnamespace legacy { struct S; inline int m() { return 1; } }\n"),
            ("sh.h", "#pragma once\nnamespace legacy { namespace inner { using legacy::S; } inline int m2() { return 2; } }\n"),
            (
                "a.cpp",
                "#include \"s.h\"\n#include \"fwd.h\"\n#include \"sh.h\"\nint a() { legacy::inner::S y; return sizeof y; }\n",
            ),
        ],
        None,
        "stay legacy::S\n",
    );
    let d = format!("h={:?}\n{}{}", s.h_violations, dump(&s), site_dump(&s));
    eprintln!("{d}");
    let r = s.row(4, "legacy::inner::S");
    assert_eq!(r.class, RowClass::N, "{d}");
    let site = s.sites.iter().find(|x| x.proposal == r.proposal_text && String::from_utf8_lossy(&x.path).ends_with("a.cpp")).expect("site");
    assert!(!site.found_breaks_h, "a using-shadow in a moving opening is flagged as breaking H: {d}");
}

// --- Q4: rules whose order or source no test pins -----------------------------

/// Q4 (side_text): `::f` starts at the global namespace, so side_text is S (§2.5)
/// even when the qualifier chain's leader is no namespace; a global using-directive
/// makes `::f` find `legacy::f` (M) from inside a moving opening: spell_m.
#[test]
fn zz_side_text_global_qualifier() {
    let s = one(
        "zz248b-global",
        &[(
            "a.cpp",
            "namespace legacy { inline int f() { return 1; } }\nusing namespace legacy;\nnamespace legacy { inline int g() { return ::f(); } }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(3, "::f").proposal_text, "spell_m legacy", "{d}");
}

/// Q4 (P0 view = holding namespace of found[0]): `f(1)` from a shared header finds
/// `legacy::a::f` and `legacy::b::f` (two using-directives); which comes first may
/// follow declaration order, which follows include order.
#[test]
fn zz_view_from_first_found_include_order() {
    let files = [
        ("fa.h", "#pragma once\nnamespace legacy::a { inline int f(int) { return 1; } }\n"),
        ("fb.h", "#pragma once\nnamespace legacy::b { inline int f(long) { return 2; } }\n"),
        ("s.h", "#pragma once\nusing namespace legacy::a;\nusing namespace legacy::b;\ninline int u() { return f(1); }\n"),
        ("a.cpp", "#include \"fa.h\"\n#include \"fb.h\"\n#include \"s.h\"\nint a() { return u(); }\n"),
        ("b.cpp", "#include \"fb.h\"\n#include \"fa.h\"\n#include \"s.h\"\nint b() { return u(); }\n"),
    ];
    let (t, seen) = tally_of("zz248b-view", &files, None, "", &["a.cpp", "b.cpp"]);
    let d: String = seen.iter().map(|s| format!("{}{}", dump(s), site_dump(s))).collect();
    eprintln!("{d}\n{t:?}");
    assert_eq!(t.contested(), 0, "{d}");
}

/// §11.3 OPEN (F4) scope: the sentence names "a read-only dependency's and an
/// owned one", and the permanent test's control says "every opening owned: no
/// contest". Two OWNED openings, one renamed (a mover) and one kept (all stay),
/// are on both sides too: the `legacy` qualifier's P0 still depends on include order.
#[test]
fn zz_ns_row_owned_kept_and_renamed_openings() {
    let files = [
        ("kept.h", "#pragma once\nnamespace legacy { inline int k() { return 0; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { return legacy::g(); }\n"),
        ("a.cpp", "#include \"kept.h\"\n#include \"own.h\"\n#include \"s.h\"\nint a() { return u(); }\n"),
        ("b.cpp", "#include \"own.h\"\n#include \"kept.h\"\n#include \"s.h\"\nint b() { return u(); }\n"),
    ];
    let (t, seen) = tally_of("zz248b-nskept", &files, None, "stay legacy::k()\n", &["a.cpp", "b.cpp"]);
    let d: String = seen.iter().map(|s| format!("h={:?}\n{}{}", s.h_violations, dump(s), site_dump(s))).collect();
    eprintln!("{d}\ncontested={} h={}", t.contested(), t.contested_h());
    for s in &seen {
        assert_eq!(s.side("legacy::k()", 2), Side::S, "{d}");
        assert_eq!(s.side("legacy::g()", 2), Side::M, "{d}");
    }
    assert_eq!(t.contested(), 0, "owned kept + owned renamed openings: the namespace row is contested: {d}");
}

/// Q4 (L reads `found` before `entity`): a block-scope using-declaration's shadow
/// is what `f` finds; it is bound in a block scope, so the row is L.
#[test]
fn zz_l_reads_found_before_entity() {
    let s = one(
        "zz248b-lfound",
        &[("a.cpp", "namespace legacy { inline int f() { return 1; } }\nint g() { using legacy::f; return f(); }\n")],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(2, "f").class, RowClass::L, "{d}");
}

/// Q4 (P0: `side_found = Out` keeps before side_text is asked): a global function
/// called from a moving opening is `keep`.
#[test]
fn zz_p0_out_found_keeps() {
    let s = one(
        "zz248b-out",
        &[("a.cpp", "int gf();\nnamespace legacy { inline int h() { return gf(); } }\n")],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(2, "gf").proposal_text, "keep", "{d}");
}

/// Q4 (side_text leader reads `found` before `entity`): `L::f` through a namespace
/// alias does not start at the root's own name, so side_text is the holder's (M)
/// and the row keeps; read from the alias's entity (`legacy`) it would be S.
#[test]
fn zz_side_text_alias_leader() {
    let s = one(
        "zz248b-alias",
        &[(
            "a.cpp",
            "namespace legacy { inline int f() { return 1; } }\nnamespace L = legacy;\nnamespace legacy { inline int g() { return L::f(); } }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(3, "L::f").proposal_text, "keep", "{d}");
}

/// Q4 (`found_breaks_h` is per found declaration, π ≠ σ): in the F6 shape the
/// observer whose lookup finds the definition (π S = σ) is not flagged; the one
/// that finds the forward declaration in the renamed opening (π M) is.
#[test]
fn zz_found_breaks_h_per_observer() {
    let files = [
        ("s.h", "#pragma once\nnamespace legacy { struct S { char b[4]; }; }\n"),
        ("fwd.h", "#pragma once\nnamespace legacy { struct S; inline int m() { return 1; } }\n"),
        ("use.h", "#pragma once\nnamespace legacy { inline int t() { S x; return sizeof x + m(); } }\n"),
        ("a.cpp", "#include \"s.h\"\n#include \"fwd.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n"),
        ("b.cpp", "#include \"fwd.h\"\n#include \"s.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n"),
    ];
    let (_, seen) = tally_of("zz248b-perobs", &files, None, "stay legacy::S\n", &["a.cpp", "b.cpp"]);
    let d: String = seen.iter().map(|s| format!("{}{}", dump(s), site_dump(s))).collect();
    let flags: Vec<(String, bool)> = seen
        .iter()
        .flat_map(|s| s.sites.iter())
        .filter(|x| String::from_utf8_lossy(&x.path).ends_with("use.h") && x.lo == 49 && x.hi == 50)
        .map(|x| (x.proposal.clone(), x.found_breaks_h))
        .collect();
    eprintln!("{d}\n{flags:?}");
    assert_eq!(flags.len(), 2, "{d}");
    assert_eq!(flags.iter().filter(|f| f.1).count(), 1, "exactly one observer finds the H-breaking declaration: {flags:?}\n{d}");
}
