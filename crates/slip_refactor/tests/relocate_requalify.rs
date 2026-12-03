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

// ---------------------------------------------------------------------------
// The world (§11.2)

#[test]
fn rq_world_all_movers_block() {
    let s = one(
        "rq-all-movers",
        &[(
            "a.cpp",
            "namespace legacy {\nint f() { return 1; }\nstruct C { int m; };\nint k();\nint j() { struct L { int z; }; return 0; }\n}\nint g() { return legacy::f(); }\nint legacy::k() { return 2; }\n",
        )],
        None,
        "",
    );
    assert_eq!(s.side("legacy", 1), Side::M);
    assert_eq!(s.side("legacy::f()", 2), Side::M);
    assert_eq!(s.side("legacy::C", 3), Side::M);
    assert_eq!(s.side("legacy::C::m", 3), Side::M, "a member takes its class's opening");
    assert_eq!(s.side("g()", 7), Side::Out);
    assert_eq!(s.side("legacy::k()", 4), Side::M);
    // A qualified definition outside every opening is in none: Out.
    assert_eq!(s.side("legacy::k()", 8), Side::Out);
    // A local class takes its function's opening.
    assert!(
        s.decls.iter().any(|d| d.line == 5 && d.name.ends_with("L::z") && d.side == Side::M),
        "{:#?}",
        s.decls
    );
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
    assert_eq!(s.counters["m4.rq.h_violation"], 0);
    assert!(s.census.is_ok(), "{:?}", s.census);
}

#[test]
fn rq_world_mixed_run_unwired_is_m() {
    // A mixed block on main is renamed whole (no wrap claim before WP-194): π of the
    // stayer is M, read from the plan's `replace` at the opening, not from the stay
    // set (RQ-1); the stay set says S, and that break of H is reported.
    let s = one(
        "rq-mixed-unwired",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.side("legacy::s()", 2), Side::M, "π is the plan's, not the stay set's");
    assert_eq!(s.side("legacy::m()", 3), Side::M);
    assert_eq!(s.h_violations, vec!["legacy::s()".to_owned()]);
}

#[test]
fn rq_world_h_violation_fails_map() {
    let s = one(
        "rq-h-fails",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.counters["m4.rq.h_violation"], 1);
    let err = s.census.unwrap_err();
    assert!(err.starts_with("h_violation: broken basis (RQ-1): legacy::s() (π m, σ s)"), "{err}");
    // An honest basis (every unit of the block moves) passes.
    let ok = one(
        "rq-h-ok",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "",
    );
    assert!(ok.census.is_ok(), "{:?}", ok.census);
}

#[test]
fn rq_world_linkage_block_member() {
    let s = one(
        "rq-linkage",
        &[(
            "a.cpp",
            "namespace legacy {\nextern \"C\" {\nint cf(int) { return 0; }\n}\nextern \"C++\" {\nint s() { return 1; }\n}\nint m() { return 2; }\n}\n",
        )],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.side("legacy::cf(int)", 3), Side::M, "a linkage block is transparent to π");
    assert_eq!(s.side("legacy::s()", 6), Side::M);
    assert_eq!(s.side("legacy::m()", 8), Side::M);
    // H looks inside linkage blocks too.
    assert_eq!(s.h_violations, vec!["legacy::s()".to_owned()]);
}

#[test]
fn rq_world_nested_opening() {
    // Two root openings: one renamed (its units move), one kept (all stay). Nested
    // openings take their root opening's side; a nested `legacy` is no root.
    let s = one(
        "rq-nested",
        &[(
            "a.cpp",
            "namespace legacy {\nnamespace sub {\nint f() { return 1; }\n}\nnamespace legacy {\nint g() { return 2; }\n}\n}\nnamespace legacy::sub {\nint k() { return 3; }\n}\nnamespace outer::legacy {\nint o() { return 4; }\n}\n",
        )],
        None,
        "stay legacy::sub::k()\n",
    );
    assert_eq!(s.side("legacy::sub::f()", 3), Side::M);
    assert_eq!(s.side("legacy::legacy::g()", 6), Side::M);
    assert_eq!(s.side("legacy::sub::k()", 10), Side::S, "the kept opening's member");
    assert_eq!(s.side("outer::legacy::o()", 13), Side::Out, "not under the root");
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
}

#[test]
fn rq_world_out_of_line_member_takes_its_opening() {
    // `195k-cxx/ol1_*`: an out-of-line member definition is a member of the opening
    // it is written in. The class's opening is renamed (it also holds a mover); the
    // definitions' opening holds only `C`'s units, which stay, and is kept.
    let s = one(
        "rq-ol1",
        &[(
            "a.cpp",
            "namespace legacy { struct C { int m() const; static int v; }; int x() { return 1; } }\nnamespace legacy { int C::m() const { return v; } int C::v = 4; }\nnamespace legacy { struct D { friend int hf(D) { return 0; } }; }\nnamespace legacy { struct E { friend int he(E) { return 0; } }; }\n",
        )],
        None,
        "stay legacy::C\nstay legacy::D\n",
    );
    assert_eq!(s.side("legacy::C", 1), Side::M);
    assert_eq!(s.side("legacy::C::m() const", 1), Side::M, "the in-class declaration");
    assert_eq!(s.side("legacy::C::m() const", 2), Side::S, "the definition takes its own opening");
    assert_eq!(s.side("legacy::C::v", 2), Side::S);
    // A hidden friend takes its carrier's opening (its semantic context is the
    // namespace, whose first opening is renamed).
    assert_eq!(s.side("legacy::hf(legacy::D)", 3), Side::S, "{:#?}", s.decls);
    assert_eq!(s.side("legacy::he(legacy::E)", 4), Side::M, "{:#?}", s.decls);
    // The break of H is the class whose opening is renamed.
    assert_eq!(s.h_violations, vec!["legacy::C".to_owned()]);
}

// ---------------------------------------------------------------------------
// Row classes (§11.3) and P0

#[test]
fn rq_row_class_local() {
    let s = one(
        "rq-class-l",
        &[(
            "a.cpp",
            "namespace legacy {\nenum class E { a };\nstruct C { int m; int get() { return m; } };\ntemplate <class T> T id(T p) { T x = p; return x; }\nint u = int(E::a);\n}\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(3, "m").class, RowClass::L, "class member\n{d}");
    assert_eq!(s.row(4, "p").class, RowClass::L, "parameter\n{d}");
    assert_eq!(s.row(4, "x").class, RowClass::L, "block-scope variable\n{d}");
    assert!(
        s.rows.iter().filter(|r| r.line == 4 && r.text == "T").all(|r| r.class == RowClass::L),
        "template parameter\n{d}"
    );
    assert_eq!(s.row(5, "E::a").class, RowClass::L, "scoped enumerator\n{d}");
    assert_eq!(s.row(5, "E").class, RowClass::N, "the enumeration itself\n{d}");
}

#[test]
fn rq_row_class_read_only_or_uneditable() {
    let s = one(
        "rq-class-x",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\ninline int d() { return 1; }\ninline int e() { return d(); }\n}\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n#define CALL legacy::d()\nint g() { return CALL; }\nint h() { return legacy::d(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    let ro = s.rows.iter().find(|r| r.file == "dep.h" && r.line == 3).expect(&d);
    assert_eq!(ro.class, RowClass::X, "a row in a read-only file\n{d}");
    let mac: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3 && r.file == "a.cpp").collect();
    assert!(!mac.is_empty() && mac.iter().all(|r| r.class == RowClass::X), "a macro's row\n{d}");
    assert_eq!(s.row(4, "legacy::d").class, RowClass::N, "plain owned text\n{d}");
}

#[test]
fn rq_row_class_operator() {
    let s = one(
        "rq-class-o",
        &[(
            "a.cpp",
            "namespace legacy {\nstruct V {};\nV operator+(V, V);\nint operator\"\"_k(unsigned long long);\n}\nusing namespace legacy;\nV w = V{} + V{};\nint z = 1_k;\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let ops: Vec<&RowView> =
        s.rows.iter().filter(|r| (r.line == 7 && r.text == "+") || r.line == 8).collect();
    assert!(ops.len() >= 2, "an operator and a literal suffix row\n{d}");
    for r in ops {
        assert_eq!(r.class, RowClass::O, "{r:?}\n{d}");
    }
}

#[test]
fn rq_row_class_adl() {
    let s = one(
        "rq-class-a",
        &[(
            "a.cpp",
            "namespace legacy {\nstruct T {};\nvoid f(T);\n}\nvoid g() { legacy::T t; f(t); }\ntemplate <class U> void h(U u) { f(u); }\ntemplate void h(legacy::T);\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(5, "f").class, RowClass::A, "found by ADL\n{d}");
    assert_eq!(s.row(6, "f").class, RowClass::A, "a dependent call ADL resolves\n{d}");
}

#[test]
fn rq_row_class_declaring_tag() {
    // `struct S;` after S declares; its name is never qualified (RQ-5).
    let s = one(
        "rq-class-t",
        &[("a.cpp", "namespace legacy {\nstruct S { int v; };\nstruct S;\n}\n")],
        None,
        "",
    );
    let d = dump(&s);
    let r = s.row(3, "S");
    assert_eq!(r.role, "elaborated", "{d}");
    assert_eq!(r.class, RowClass::T, "{d}");
}

#[test]
#[ignore = "needs a Kiln record: ElaboratedUse rows are not readable outside kiln_ast (WP-248 handback)"]
fn rq_row_class_finds_moved_tag() {
    // `struct K* p2` finds K, every declaration of which is a moved elaborated use:
    // class T (design §2.3). Kiln records the row as role `type`; telling it from
    // `K* p2` needs Kiln's ElaboratedUse record of the use and of K's declarations.
    let s = one(
        "rq-class-t-found",
        &[("a.cpp", "namespace legacy {\nstruct K* p;\nstruct K* p2;\n}\n")],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(3, "K").class, RowClass::T, "{d}");
}

#[test]
fn rq_row_class_declarative() {
    let s = one(
        "rq-class-d",
        &[(
            "a.cpp",
            "namespace legacy {\nint f();\nstruct B {};\nstruct F;\ntemplate <class T> struct Q {};\n}\nusing namespace legacy;\nusing legacy::f;\nnamespace L = legacy;\nint legacy::f() { return 0; }\nstruct D : legacy::B {};\ntemplate <> struct legacy::Q<int> {};\nstruct G { friend struct legacy::F; };\nnamespace legacy { struct H { friend struct F; }; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    for (line, text) in [
        (7, "legacy"),
        (8, "legacy::f"),
        (9, "legacy"),
        (10, "legacy::f"),
        (11, "legacy::B"),
        (12, "legacy::Q"),
        (13, "legacy::F"),
        (14, "F"),
    ] {
        let rows: Vec<&RowView> =
            s.rows.iter().filter(|r| r.line == line && r.text == text).collect();
        assert!(!rows.is_empty(), "no row `{text}` on line {line}\n{d}");
        assert!(
            rows.iter().any(|r| r.class == RowClass::D),
            "line {line} `{text}` has no class D row\n{d}"
        );
    }
}

#[test]
fn rq_row_class_named() {
    let s = one(
        "rq-class-n",
        &[(
            "a.cpp",
            "namespace legacy {\nstruct C {};\ntemplate <class T> struct Q {};\ntemplate <class T> concept K = true;\nint f();\nint g() { return f(); }\n}\nlegacy::C c;\nlegacy::Q<int> q;\ntemplate <legacy::K T> void h(T) {}\nint i = legacy::f();\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let n = |line: u32, text: &str| {
        let r = s.row(line, text);
        assert_eq!(r.class, RowClass::N, "line {line} `{text}`\n{d}");
        r.proposal_text.clone()
    };
    // Moved code calling moved code unqualified: kept.
    assert_eq!(n(6, "f"), "keep");
    // Code outside the root naming a mover: spelled toward the M view.
    assert_eq!(n(8, "legacy::C"), "spell_m legacy");
    assert_eq!(n(9, "legacy::Q"), "spell_m legacy");
    assert_eq!(n(10, "legacy::K"), "spell_m legacy");
    assert_eq!(n(11, "legacy::f"), "spell_m legacy");
}

#[test]
fn rq_row_class_c_linkage_found_decl_side() {
    // `195k-cxx/c1_pre`: an extern "C" function declared in the old root by a
    // read-only dependency, called unqualified from moved code. The found
    // declaration is the dependency's (S), the holder moves (M): P0 spells it toward
    // the S view.
    let c1 = one(
        "rq-c1",
        &[
            (
                "dep/dep.h",
                "namespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1);
    let r = c1.row(3, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_s legacy", "{d}");
    // `c1b`: the same C entity is also declared by an owned block that moves, and
    // lookup finds that declaration (M): kept. The entity (the dependency's first
    // declaration, S) would spell it (RQ-4).
    let c1b = one(
        "rq-c1b",
        &[
            ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nnamespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1b);
    let r = c1b.row(4, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal, Proposal::Keep, "{d}");
}

#[test]
fn rq_row_found_side_using_shadow() {
    // RQ-4 again: `legacy::x` finds the using-declaration's shadow in a moving
    // opening (M); its entity is `dep::x` (Out). Read from the found declaration,
    // P0 spells it toward the M view (after the move `legacy::x` names nothing);
    // read from the entity, it would keep a name that dangles.
    let s = one(
        "rq-shadow",
        &[(
            "a.cpp",
            "namespace dep { inline int x() { return 1; } }\nnamespace legacy { using dep::x; }\nint y = legacy::x();\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let r = s.row(3, "legacy::x");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_m legacy", "{d}");
}

#[test]
fn rq_survey_waives_unplanned_refusal_census_does_not() {
    // A member-level refusal inside a root that is renamed is a basis refusal
    // `plan_blocks` does not plan (`unplanned_refusal`, SF-B2; WP-194's). The census
    // leaves the block unclaimed (π = S, it is not applied), counts it and goes on;
    // the checked entry point fails as `plan_unit` does.
    fn member_macro_body(part: &mut FileBasisPart) {
        let b = &mut part.blocks[0];
        let lo = b.body_lo + 1;
        b.refusals = vec![BlockRefusal {
            lo,
            hi: lo + 1,
            kind: BlockRefusalKind::MacroBody,
            pins: Vec::new(),
        }];
    }
    let files = [(
        "a.cpp",
        "namespace legacy {\ninline int f() { return 1; }\ninline int g() { return 2; }\n}\nint u() { return legacy::f(); }\n",
    )];
    let s = run(&Case {
        name: "rq-unplanned",
        files: &files,
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: Some(member_macro_body),
    })
    .pop()
    .unwrap();
    assert_eq!(s.counters.get("m4.rq.unplanned_waived"), Some(&1), "{:?}", s.counters);
    assert_eq!(s.side("legacy::f()", 2), Side::S, "an unclaimed block is not applied");
    let d = dump(&s);
    assert_eq!(s.row(5, "legacy::f").proposal, Proposal::Keep, "{d}");
    let err = s.census.unwrap_err();
    assert!(err.starts_with("unplanned_refusal: ") && err.contains("refuse(macro_body)"), "{err}");
    // Unpatched, nothing is waived.
    let clean = one("rq-unplanned-clean", &files, None, "");
    assert_eq!(clean.counters.get("m4.rq.unplanned_waived"), Some(&0));
    assert_eq!(clean.side("legacy::f()", 2), Side::M);
}

// ---------------------------------------------------------------------------
// Counters and the contest tally

#[test]
fn rq_counters_and_shared_header_tally() {
    let files = [
        (
            "shared.h",
            "#pragma once\nnamespace legacy {\ninline int f() { return 1; }\n}\ninline int u() { return legacy::f(); }\n",
        ),
        ("a.cpp", "#include \"shared.h\"\nint a() { return u(); }\n"),
        ("b.cpp", "#include \"shared.h\"\nint b() { return u(); }\n"),
    ];
    let seen = run(&Case {
        name: "rq-tally",
        files: &files,
        readonly: None,
        policy: "",
        mains: &["a.cpp", "b.cpp"],
        patch_a: None,
    });
    let mut tally = ContestTally::default();
    for s in &seen {
        tally.add(&s.sites);
        // Every row is counted in exactly one class (RQ-2).
        let by_class: u64 =
            RowClass::ALL.iter().map(|c| s.counters[&format!("m4.rq.rows.{}", c.name())]).sum();
        assert_eq!(by_class, s.counters["m4.rq.rows"]);
        let by_p0: u64 =
            s.counters.iter().filter(|(k, _)| k.starts_with("m4.rq.p0.")).map(|(_, v)| *v).sum();
        assert_eq!(by_p0, s.counters["m4.rq.rows"]);
    }
    // `legacy::f` (and its qualifier) in shared.h is proposed at by both observers,
    // the same way.
    assert!(tally.shared() >= 1, "{tally:?}");
    assert_eq!(tally.contested(), 0, "{tally:?}");
    // A site two observers propose differently at is contested.
    let mut sites = seen[0].sites.clone();
    sites[0].proposal = "keep-but-different".to_owned();
    tally.add(&sites);
    assert_eq!(tally.contested(), 1, "{tally:?}");
}

// ---------------------------------------------------------------------------
// WP-248 FR1: rules whose order or source no test pinned.

/// F1: RQ-2 is first match in the order L, X, O, A. A local passed through a macro
/// argument is L, not X; an operator in a read-only file is X, not O. Variants: a
/// member operator is L, not O; an operator found by ADL is O, not A; an ADL call
/// in a read-only file is X, not A.
#[test]
fn rq_row_class_order_l_x_o() {
    let s = one(
        "rq-order",
        &[
            (
                "dep/dep.h",
                "namespace legacy {\nstruct V {};\ninline V operator+(V, V) { return {}; }\ninline V w() { return V{} + V{}; }\ninline int h(V) { return 0; }\n}\ninline int q() { return h(legacy::V{}); }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\n#define ID(x) (x)\nnamespace legacy {\ninline int k(int p) { return ID(p); }\nstruct W { W operator-(W) const { return {}; } };\ninline W n() { return W{} - W{}; }\nstruct U {};\ninline U operator*(U, U) { return {}; }\n}\ninline legacy::U z() { return legacy::U{} * legacy::U{}; }\ninline int y() { return h(legacy::V{}); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    let at = |file: &str, line: u32, role: &str| -> Vec<RowClass> {
        s.rows
            .iter()
            .filter(|r| r.file == file && r.line == line && r.role == role)
            .map(|r| r.class)
            .collect()
    };
    // L before X: `p` in `ID(p)` is spelled in a macro argument.
    let p = at("a.cpp", 4, "expr");
    assert!(!p.is_empty() && p.iter().all(|&c| c == RowClass::L), "{d}");
    // X before O: the operator in the read-only header.
    let op = at("dep.h", 4, "operator");
    assert!(!op.is_empty() && op.iter().all(|&c| c == RowClass::X), "{d}");
    // L before O: a member operator is found in class scope.
    let member_op = at("a.cpp", 6, "operator");
    assert!(!member_op.is_empty() && member_op.iter().all(|&c| c == RowClass::L), "{d}");
    // O before A: a free operator found by argument-dependent lookup.
    let adl_op = at("a.cpp", 10, "operator");
    assert!(!adl_op.is_empty() && adl_op.iter().all(|&c| c == RowClass::O), "{d}");
    // X before A: an ADL call in the read-only header; the same call owned is A.
    assert_eq!(s.row(7, "h").class, RowClass::X, "{d}");
    assert_eq!(s.row(11, "h").class, RowClass::A, "{d}");
}

/// F2: an insertion claim (a wrap) fails `World::build` (§11.2).
#[test]
fn rq_world_insertion_fails_build() {
    let s =
        one("rq-insert", &[("a.cpp", "namespace legacy {\nint f() { return 1; }\n}\n")], None, "");
    let e = s.insertion_build.expect_err("an insertion claim fails the world");
    assert!(e.contains("insertion claim"), "{e}");
}

/// F3: the holder's side in `side_text` is lexical (§11.1). A definition written at
/// file scope is `Out` whatever namespace its entity is in, so an unqualified name
/// in it that finds a mover is spelled toward `M`. Variants: an out-of-line member
/// function, and a lambda inside such a definition (a holder nested in a holder).
#[test]
fn rq_row_side_text_lexical_holder() {
    let s = one(
        "rq-holder",
        &[(
            "a.cpp",
            "namespace legacy {\nint f() { return 1; }\nint k();\nstruct C { int m(); };\n}\nint legacy::k() { return f(); }\nint legacy::C::m() { return f(); }\nint g() { return legacy::k() + [] { return 0; }(); }\nnamespace legacy {\nint j();\n}\nint legacy::j() { return [] { return f(); }(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    for line in [6, 7, 12] {
        let r = s.row(line, "f");
        assert_eq!(r.class, RowClass::N, "line {line}: {d}");
        assert_eq!(r.proposal_text, "spell_m legacy", "line {line}: {d}");
    }
}

/// F4 (known limit, OPEN in §11.3): a row naming a namespace takes π of the opening
/// Kiln records as found, the unit's first opening of it, so with openings on both
/// sides its P0 depends on include order: the `legacy` qualifier in the shared
/// header is `keep` in one observer and `spell_m` in the other. Pinned as today's
/// contest until design 195-K defines π for such a row. The contest is not an H
/// break. Control: with every opening owned, there is no contest.
#[test]
fn rq_row_names_namespace_include_order() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int dd() { return 0; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { return legacy::g(); }\n"),
        (
            "a.cpp",
            "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"s.h\"\nint a() { return u(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"dep/d.h\"\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let tally_of = |name: &str, readonly: Option<&str>| {
        let seen = run(&Case {
            name,
            files: &files,
            readonly,
            policy: "",
            mains: &["a.cpp", "b.cpp"],
            patch_a: None,
        });
        let mut tally = ContestTally::default();
        for s in &seen {
            tally.add(&s.sites);
        }
        tally
    };
    let t = tally_of("rq-nsorder", Some("dep"));
    assert_eq!(t.contested(), 1, "{t:?}");
    assert_eq!(t.contested_h(), 0, "{t:?}");
    let t = tally_of("rq-nsorder-owned", None);
    assert_eq!(t.contested(), 0, "{t:?}");
}

/// F6: the LLVM `SmallString` shape. A stayer defined in a kept opening and
/// forward-declared in a renamed one breaks H at the forward declaration; which
/// redeclaration lookup finds at a use in a shared header depends on include order,
/// so observers' P0 differ there. The contest is counted as `contested_h`. Variant:
/// a plain class.
#[test]
fn rq_contest_from_h_violating_forward_decl() {
    for (name, def, fwd, use_) in [
        (
            "rq-fwd-contest",
            "template <unsigned N> struct S { char b[N]; };",
            "template <unsigned> struct S;",
            "S<4> x;",
        ),
        ("rq-fwd-contest-class", "struct S { char b[4]; };", "struct S;", "S x;"),
    ] {
        let s_h = format!("#pragma once\nnamespace legacy {{ {def} }}\n");
        let fwd_h =
            format!("#pragma once\nnamespace legacy {{ {fwd} inline int m() {{ return 1; }} }}\n");
        let use_h = format!(
            "#pragma once\nnamespace legacy {{ inline int t() {{ {use_} return sizeof x + m(); }} }}\n"
        );
        let files = [
            ("s.h", s_h.as_str()),
            ("fwd.h", fwd_h.as_str()),
            ("use.h", use_h.as_str()),
            (
                "a.cpp",
                "#include \"s.h\"\n#include \"fwd.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n",
            ),
            (
                "b.cpp",
                "#include \"fwd.h\"\n#include \"s.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n",
            ),
        ];
        let seen = run(&Case {
            name,
            files: &files,
            readonly: None,
            policy: "stay legacy::S\n",
            mains: &["a.cpp", "b.cpp"],
            patch_a: None,
        });
        let mut tally = ContestTally::default();
        for s in &seen {
            assert_eq!(s.h_violations, ["legacy::S"], "{name}: {}", dump(s));
            tally.add(&s.sites);
        }
        assert_eq!(tally.contested(), 1, "{name}: {tally:?}");
        assert_eq!(tally.contested_h(), 1, "{name}: {tally:?}");
    }
}

/// F8: `World::build` fails closed when the plan renames a root opening whose name
/// is not a tier-0 file token. On `main` the plan never does: each of these
/// openings (a macro-spelled name, a macro writing the whole opening, a macro
/// argument) is refused `macro_body` (`spec/migrate.md` §9, ledger row 49), so the
/// refusal fires first and π reads `S`. A `replace` planted where the rename would
/// be written (the body token, tier 2, as 193-G2 will; the argument's file range,
/// tier 1) fails the world instead of reading `S`.
#[test]
fn rq_world_macro_opening_fails_closed() {
    for (name, text, f_line, tier1) in [
        (
            "rq-macro-spelled",
            "#define NSNAME legacy\nnamespace NSNAME {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
            3,
            false,
        ),
        (
            "rq-macro-begin",
            "#define BEGIN_NS namespace legacy {\n#define END_NS }\nBEGIN_NS\ninline int f() { return 1; }\nEND_NS\nint u() { return legacy::f(); }\n",
            4,
            false,
        ),
        (
            "rq-macro-arg",
            "#define OPEN(N) namespace N {\nOPEN(legacy)\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
            3,
            true,
        ),
    ] {
        let s = one(name, &[("a.cpp", text)], None, "");
        let d = dump(&s);
        assert_eq!(s.side("legacy::f()", f_line), Side::S, "{name}: {d}");
        assert_eq!(s.row(f_line + 2, "legacy::f").proposal_text, "keep", "{name}: {d}");
        assert_eq!(s.macro_roots.len(), 1, "{name}: {:?}", s.macro_roots);
        let m = &s.macro_roots[0];
        // Kiln's sites: a macro argument is a tier-1 file token, a macro body refused.
        assert_eq!(matches!(m.located, Located::At { .. }), tier1, "{name}: {m:?}");
        assert!(
            m.claims.contains(&(Stance::Refuse, slip_model::edits::Reason::MacroBody)),
            "{name}: the refusal fires first: {m:?}"
        );
        assert!(m.claims.iter().all(|&(st, _)| st != Stance::Replace), "{name}: {m:?}");
        let e = m.planted.as_ref().expect_err("a planted replace fails the world");
        assert!(e.contains("not a tier-0 file token"), "{name}: {e}");
    }
}
