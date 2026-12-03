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
use slip_kiln::kiln::ast::written_refs::{REF_DEPENDENT, WrittenRefId};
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

/// The rule `<from> ⇒ <parent of from>::acme`.
fn rule_from(from: &str) -> MigrateRule {
    let to =
        from.rsplit_once("::").map_or_else(|| "acme".to_owned(), |(p, _)| format!("{p}::acme"));
    MigrateRule::parse(from, &to).unwrap()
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
    /// The target view of a spell (its namespace's display name), else empty.
    view: String,
    /// Kiln's facts P0 reads: dependence, route state and found declarations,
    /// the definition's found set, `found` and `entity`.
    facts: String,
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
    /// `World::build` on the plan plus each of the case's planted `replace`s.
    planted: Vec<Result<(), String>>,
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
    /// The rule's `--from` (`legacy` unless a test says otherwise).
    from: &'a str,
    /// A subdirectory of rebuilt files (`Ownership::rebuilt`), if any.
    rebuilt: Option<&'a str>,
    /// `replace` claims to plant in the main file, each alone on the waived plan:
    /// at the first `sub` inside the first `needle` (FR2 R1).
    plants: &'a [(&'a str, &'a str)],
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

fn observe(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    plants: &[(String, String)],
) -> Seen {
    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
    let sites = Sites::new(unit, own);
    let fref = |f: FileId| sites.file_ref(f);
    let survey = survey_unit(unit, r, own, &basis.0, &basis.1, &fref, &sp).unwrap();
    let census = census_unit(unit, r, own, &basis.0, &basis.1, &fref, &sp).map(|_| ());

    // π of every declaration with an extent, through the public world.
    let builder = plan(unit, own, basis, r, &fref, &sp, true);
    let mut world = World::build(unit, r, own, &builder).unwrap();
    let ast = unit.ast();
    let insertion_build = insertion_build(unit, own, r, &fref);
    let macro_roots = macro_roots(unit, own, basis, r, &fref, &sp);
    let planted = plants
        .iter()
        .map(|(needle, sub)| {
            let main = unit.main_file().unwrap();
            let text = unit.sm().text(main);
            let nd = needle.strip_prefix("KEEP:").unwrap_or(needle.as_str());
            let at = text.find(nd).expect("the needle is in the main file");
            let lo = (at + nd.find(sub.as_str()).expect("sub is in the needle")) as u64;
            let hi = lo + sub.len() as u64;
            let mut b = plan(unit, own, basis, r, &fref, &sp, true);
            if needle.starts_with("KEEP:") {
                b.push_keep(main, lo, hi, tiers::T0, None, &fref).unwrap();
            } else {
                b.push_replace(main, lo, hi, Vec::new(), Vec::new(), tiers::T0, None, &fref).unwrap();
            }
            World::build(unit, r, own, &b).map(|_| ())
        })
        .collect();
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
                view: match row.proposal {
                    Proposal::Spell { view, .. } => slip_digest::display_name(ast, view),
                    Proposal::Keep | Proposal::Split | Proposal::None => String::new(),
                },
                facts: facts(unit, row.id),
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
        planted,
    }
}

type FileRefs<'a> = dyn Fn(FileId) -> Option<slip_model::FileRef> + 'a;

/// `plan_blocks` for the unit into a fresh builder (waived when `waive`).
fn plan(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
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
    plan_blocks(unit, r, own, &mut keys, &mut lookup, fref, sp, &mut builder).unwrap();
    builder
}

/// `World::build` on a builder holding one insertion claim (F2).
fn insertion_build(
    unit: &Unit<'_>,
    own: &Ownership,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
) -> Result<(), String> {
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
    World::build(unit, r, own, &b).map(|_| ())
}

/// Every root opening whose name is not a tier-0 file token (F8).
fn macro_roots(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
) -> Vec<MacroRoot> {
    let ast = unit.ast();
    let sites = Sites::new(unit, own);
    let from: Vec<String> =
        r.from.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect();
    let from = from.join("::");
    let mut out = Vec::new();
    for d in ast.decls.ids() {
        if ast.decls.get(d).kind() != slip_kiln::kiln::ast::decl::DeclKind::Namespace
            || slip_digest::display_name(ast, d) != from
        {
            continue;
        }
        let Some(ext) = ast.decl_extents.get(d) else { continue };
        let located = sites.name_token(ext.name, r.from.last().unwrap());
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
        let mut planted = plan(unit, own, basis, r, fref, sp, true);
        planted.push_replace(pf, plo, phi, Vec::new(), Vec::new(), tier, None, fref).unwrap();
        let planted = World::build(unit, r, own, &planted).map(|_| ());
        // The plan as written (these fixtures hold one root opening).
        let (edits, _, _) =
            plan(unit, own, basis, r, fref, sp, false).finish(content_digest(b"rq"));
        let claims = edits.claims.iter().map(|c| (c.stance, c.reason)).collect();
        out.push(MacroRoot { located, claims, planted });
    }
    out
}

/// Kiln's facts P0 reads for one row, for dumps and the `found()` order tests.
fn facts(unit: &Unit<'_>, id: WrittenRefId) -> String {
    let ast = unit.ast();
    let wr = &ast.written_refs;
    let r = wr.get(id);
    let name = |d: Option<slip_kiln::kiln::ast::ids::DeclId>| {
        d.map_or_else(|| "-".to_owned(), |d| slip_digest::display_name(ast, d))
    };
    let routes: Vec<String> = wr.routes(id).iter().map(|rt| name(Some(rt.found))).collect();
    let def: Vec<String> = wr
        .found_at_definition(id)
        .map(|set| set.decls.iter().map(|f| name(Some(f.found))).collect())
        .unwrap_or_default();
    format!(
        "dep={} routes={:?}{routes:?} def={def:?} found={} entity={}",
        r.flags & REF_DEPENDENT != 0,
        wr.route_state(id),
        name(r.found),
        name(r.entity)
    )
}

/// Folds the case (round 0) and runs K1 on every main file (round 1).
fn run(c: &Case<'_>) -> Vec<Seen> {
    let file_pairs: Vec<(&str, &[u8])> = c.files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), c.name, &file_pairs).unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let ownership = Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: c.readonly.map(|d| vec![format!("{root}/{d}").into_bytes()]).unwrap_or_default(),
        rebuilt: c.rebuilt.map(|d| vec![format!("{root}/{d}").into_bytes()]).unwrap_or_default(),
    };
    let from = c.from.to_owned();
    let plants: Vec<(String, String)> =
        c.plants.iter().map(|&(n, s)| (n.to_owned(), s.to_owned())).collect();
    let inc = format!("-I{root}");
    let observers: Vec<_> = c.mains.iter().map(|m| tree.observer(m, "c++20", &[&inc])).collect();
    let policy = Policy::parse(c.policy).unwrap();

    let mut store = TestStore::default();
    let mut r0 = Vec::new();
    for obs in &observers {
        let obs_c = obs.clone();
        let own_c = ownership.clone();
        let from_c = from.clone();
        let (mut shard, facts) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 0, opts, |unit| {
                    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                    extract_facts(unit, &rule_from(&from_c), &own_c, &sp)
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
    let mut opts = FoldOptions::new(rule_from(&from), ownership.clone());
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
        let from_c = from.clone();
        let plants_c = plants.clone();
        let (_, seen) = std::thread::Builder::new()
            .stack_size(slip_digest::STACK_SIZE)
            .spawn(move || {
                let mut opts = ParseOptions::default();
                opts.pp_record = true;
                opts.written = true;
                slip_kiln::parse_observer_with(&obs_c, Phase::Map, 1, opts, |unit| {
                    observe(unit, &own_c, &basis_c, &rule_from(&from_c), &plants_c)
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
    run(&Case {
        name,
        files,
        readonly,
        policy,
        mains: &[main],
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[],
    })
    .pop()
    .unwrap()
}

/// Runs the case on several observers with the default rule.
fn many(
    name: &str,
    files: &[(&str, &str)],
    readonly: Option<&str>,
    policy: &str,
    mains: &[&str],
) -> Vec<Seen> {
    run(&Case {
        name,
        files,
        readonly,
        policy,
        mains,
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[],
    })
}

/// The contest tally over observers.
fn tally(seen: &[Seen]) -> ContestTally {
    let mut t = ContestTally::default();
    for s in seen {
        t.add(&s.sites);
    }
    t
}

fn site_dump(s: &Seen) -> String {
    let mut out = String::new();
    for x in &s.sites {
        let path = String::from_utf8_lossy(&x.path);
        let _ = writeln!(
            out,
            "  {}:{}..{} {} breaks_h={}",
            path.rsplit('/').next().unwrap_or(""),
            x.lo,
            x.hi,
            x.proposal,
            x.found_breaks_h
        );
    }
    out
}

/// Every observer's rows and sites.
fn dumps(seen: &[Seen]) -> String {
    seen.iter().fold(String::new(), |mut out, s| {
        let _ = write!(out, "{}{}", dump(s), site_dump(s));
        out
    })
}

fn dump(s: &Seen) -> String {
    let mut out = String::new();
    for r in &s.rows {
        let _ = writeln!(
            out,
            "  {}:{} `{}` role={} class={:?} p0={} view={} {}",
            r.file, r.line, r.text, r.role, r.class, r.proposal_text, r.view, r.facts
        );
    }
    out
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// Re-check c probes (WP-248 FR2)

fn case<'a>(name: &'a str, files: &'a [(&'a str, &'a str)], from: &'a str, plants: &'a [(&'a str, &'a str)]) -> Seen {
    let main = files[files.len() - 1].0;
    run(&Case {
        name,
        files,
        readonly: None,
        policy: "",
        mains: &[main],
        patch_a: None,
        from,
        rebuilt: None,
        plants,
    })
    .pop()
    .unwrap()
}

/// M20: a `keep` planted beside the plan's `replace` at the root's own token.
/// Spec §11.2 rule 1: `M` iff a `replace` is at the name token, so the world builds.
#[test]
fn zz_m20_keep_beside_replace_at_root() {
    let s = case(
        "zz248c-m20",
        &[("a.cpp", "namespace legacy {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n")],
        "legacy",
        &[("KEEP:namespace legacy {", "legacy")],
    );
    eprintln!("planted: {:?}\n{}", s.planted, dump(&s));
    assert!(s.planted[0].is_ok(), "{:?}", s.planted[0]);
}

/// X reads the whole written name: a qualifier spelled by a macro, the name in the file.
#[test]
fn zz_x_macro_spelled_qualifier() {
    let s = case(
        "zz248c-xq",
        &[("a.cpp", "#define LG legacy\nnamespace legacy { inline int f() { return 1; } }\nint u() { return LG::f(); }\n")],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("{d}");
    let rows: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3 && r.role == "expr").collect();
    assert!(!rows.is_empty() && rows.iter().all(|r| r.class == RowClass::X), "{d}");
}

/// L for a member row that found nothing (a dependent member access).
#[test]
fn zz_l_unresolved_member() {
    let s = case(
        "zz248c-lm",
        &[("a.cpp", "namespace legacy { template <class T> int f(T t) { return t.foo; } }\n")],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("{d}");
    let r = s.row(1, "foo");
    assert_eq!(r.class, RowClass::L, "{d}");
}

/// Split: a name whose found declarations are on two sides.
#[test]
fn zz_split_two_sides() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        ("a.cpp", "#include \"dep/d.h\"\nnamespace legacy { inline int f(long) { return 1; } }\ntemplate <class T> int h(T t) { return legacy::f(t); }\nint x = h(1);\n"),
    ];
    let s = run(&Case {
        name: "zz248c-split",
        files: &files,
        readonly: Some("dep"),
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    eprintln!("{d}");
    assert!(s.rows.iter().any(|r| r.proposal == Proposal::Split), "{d}");
}

/// Rows at a root's own name token (`namespace legacy::inner {`), where a K2 claim
/// would meet the plan's rename.
#[test]
fn zz_rows_at_root_token() {
    let s = case(
        "zz248c-roottok",
        &[("a.cpp", "namespace legacy::inner {\ninline int f() { return 1; }\n}\nnamespace legacy { inline int g() { return inner::f(); } }\nint u() { return legacy::inner::f() + legacy::g(); }\n")],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("{d}\nsites:\n{}", site_dump(&s));
    let on1: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 1).collect();
    assert!(on1.is_empty(), "rows at line 1: {on1:#?}");
}

/// Same, rule `outer::legacy`, `namespace outer::legacy {`.
#[test]
fn zz_rows_at_root_token_two_component() {
    let s = case(
        "zz248c-roottok2",
        &[("a.cpp", "namespace outer::legacy {\ninline int f() { return 1; }\n}\nint u() { return outer::legacy::f(); }\n")],
        "outer::legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("{d}\nsites:\n{}", site_dump(&s));
    assert_eq!(s.side("outer::legacy::f()", 2), Side::M, "{d}");
    let on1: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 1).collect();
    assert!(on1.is_empty(), "rows at line 1: {on1:#?}");
}

/// c1 in a valid basis: the destination already declares the same C entity, so
/// moving `g` keeps `cf(1)`'s binding (clang: acme::cf and legacy::cf are one entity).
#[test]
fn zz_c1_valid_basis() {
    let files = [
        ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\nnamespace acme { extern \"C\" int cf(int); }\n"),
        ("a.cpp", "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n"),
    ];
    let s = run(&Case {
        name: "zz248c-c1v",
        files: &files,
        readonly: Some("dep"),
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    eprintln!("{d}\nh={:?} census={:?}", s.h_violations, s.census);
    assert_eq!(s.side("legacy::g()", 3), Side::S, "WP-234 holds g although acme::cf is the same entity: {d}");
}

/// c1 as written before FR2 (no mover): what WP-234 does to it.
#[test]
fn zz_c1_without_mover() {
    let files = [
        ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
        ("a.cpp", "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n"),
    ];
    let s = run(&Case {
        name: "zz248c-c1n",
        files: &files,
        readonly: Some("dep"),
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    eprintln!("{d}\nh={:?} census={:?} g={:?}", s.h_violations, s.census, s.side("legacy::g()", 3));
    assert_eq!(s.row(3, "cf").proposal_text, "keep", "{d}");
}

/// c1 with a global using-declaration in the dependency: from `acme`, `cf(1)`
/// finds `::cf(long)` and `legacy::cf(int)` (via the using-declaration); overload
/// resolution picks `cf(int)` as before, so `g` can move.
#[test]
fn zz_c1_valid_basis_using_decl() {
    let files = [
        ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\nusing legacy::cf;\n"),
        ("a.cpp", "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n"),
    ];
    let s = run(&Case {
        name: "zz248c-c1u",
        files: &files,
        readonly: Some("dep"),
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[],
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    eprintln!("C1U {d}\nh={:?} census={:?} g={:?}", s.h_violations, s.census, s.side("legacy::g()", 3));
    // Observed: WP-234 holds `g` (S) although clang 19 binds `cf(1)` to `cf(int)` from both sides.
    assert_eq!(s.side("legacy::g()", 3), Side::S, "{d}");
    assert_eq!(s.row(3, "cf").proposal_text, "keep", "{d}");
}

/// c1b with and without the mover: what WP-234 does to it.
#[test]
fn zz_c1b_with_and_without_mover() {
    for (name, a) in [
        ("zz248c-c1b-n", "#include \"dep/dep.h\"\nnamespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n"),
        ("zz248c-c1b-m", "#include \"dep/dep.h\"\nnamespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } int m() { return 1; } }\nint main() { return legacy::g() + legacy::m(); }\n"),
    ] {
        let files = [("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"), ("a.cpp", a)];
        let s = run(&Case {
            name,
            files: &files,
            readonly: Some("dep"),
            policy: "",
            mains: &["a.cpp"],
            patch_a: None,
            from: "legacy",
            rebuilt: None,
            plants: &[],
        })
        .pop()
        .unwrap();
        let d = dump(&s);
        eprintln!("C1B {name} {d}\nh={:?} census={:?} g={:?} cf2={:?}", s.h_violations, s.census, s.side("legacy::g()", 4), s.side("legacy::cf(int)", 2));
    }
}

/// The spell's view from the "first" found declaration: the same program with the
/// two namespaces declared in the other order.
#[test]
fn zz_view_first_found_order() {
    for (name, text) in [
        ("zz248c-view-ab", "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::b { inline int f(long) { return 2; } }\nusing namespace legacy::a;\nusing namespace legacy::b;\ntemplate <class T> int w(T x) { return f(x); }\nint u() { return w(1); }\n"),
        ("zz248c-view-ba", "namespace legacy::b { inline int f(long) { return 2; } }\nnamespace legacy::a { inline int f(int) { return 1; } }\nusing namespace legacy::a;\nusing namespace legacy::b;\ntemplate <class T> int w(T x) { return f(x); }\nint u() { return w(1); }\n"),
        ("zz248c-view-q", "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::b { inline int f(long) { return 2; } }\nnamespace legacy::a { using legacy::b::f; }\ntemplate <class T> int w(T x) { return legacy::a::f(x); }\nint u() { return w(1); }\n"),
    ] {
        let s = case(name, &[("a.cpp", text)], "legacy", &[]);
        let d = dump(&s);
        eprintln!("VIEW {name}\n{d}");
    }
}

/// A non-ADL row (a parenthesized dependent call: a closed found set) whose found
/// declarations sit in two namespaces: P0 spells toward the view of whichever Kiln
/// lists first. Qualifying with that view would drop the other candidate.
#[test]
fn zz_view_multi_namespace_closed_set() {
    let s = case(
        "zz248c-view-paren",
        &[("a.cpp", "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::b { inline int f(long) { return 2; } }\nusing namespace legacy::a;\nusing namespace legacy::b;\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n")],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("PAREN\n{d}");
    let r = s.row(5, "f");
    assert_ne!(r.class, RowClass::A, "{d}");
    assert!(!matches!(r.proposal, Proposal::Spell { .. }), "a spell toward one namespace of two: {d}");
}

/// Q2: R1 on plan shapes main produces (inline namespaces, nested and
/// two-component rules, `namespace a::b` openings): the world builds, the root
/// is renamed.
#[test]
fn zz_r1_plan_shapes_build() {
    for (name, from, text, decl, line) in [
        ("zz248c-inl-root", "legacy", "inline namespace legacy {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n", "legacy::f()", 2),
        ("zz248c-inl-inner", "legacy", "namespace legacy { inline namespace v1 {\ninline int f() { return 1; }\n} }\nint u() { return legacy::f(); }\n", "legacy::v1::f()", 2),
        ("zz248c-outer-nested", "outer::legacy", "namespace outer { namespace legacy {\ninline int f() { return 1; }\n} }\nint u() { return outer::legacy::f(); }\n", "outer::legacy::f()", 2),
        ("zz248c-outer-inline", "outer::legacy", "namespace outer { inline namespace legacy {\ninline int f() { return 1; }\n} }\nint u() { return outer::legacy::f(); }\n", "outer::legacy::f()", 2),
        ("zz248c-outer-abc", "outer::legacy", "namespace outer::legacy::inner {\ninline int f() { return 1; }\n}\nint u() { return outer::legacy::inner::f(); }\n", "outer::legacy::inner::f()", 2),
        ("zz248c-legacy-ab", "legacy", "namespace legacy::a::b {\ninline int f() { return 1; }\n}\nnamespace legacy::a {\ninline int g() { return b::f(); }\n}\nint u() { return legacy::a::g(); }\n", "legacy::a::b::f()", 2),
        ("zz248c-inline-ab", "legacy", "namespace legacy::inline v2 {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n", "legacy::v2::f()", 2),
    ] {
        let s = case(name, &[("a.cpp", text)], from, &[]);
        eprintln!("SHAPE {name} census={:?}\n{}", s.census, dump(&s));
        assert!(s.census.is_ok(), "{name}: {:?}", s.census);
        let _ = decl;
        let on: Vec<&DeclView> = s.decls.iter().filter(|d| d.line == line).collect();
        assert!(!on.is_empty() && on.iter().all(|d| d.side == Side::M), "{name}: {on:?}");
    }
}

/// Class A from the definition's found set alone (no specialization, so no
/// `SpecRef`/`SubstRef` row): an uninstantiated template's dependent call.
#[test]
fn zz_a_from_definition_set_alone() {
    let s = case(
        "zz248c-a-def",
        &[("a.cpp", "namespace legacy { struct T {}; void f(T); }\ntemplate <class U> void h(U u) { f(u); }\n")],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("ADEF\n{d}");
    assert_eq!(s.row(2, "f").class, RowClass::A, "{d}");
}
