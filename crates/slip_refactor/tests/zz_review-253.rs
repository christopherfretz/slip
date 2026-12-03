#![allow(dead_code, unused_imports, clippy::all)]
//! WP-248 (195-K K1): the placement world π and the row census, no edits
//! (`docs/wp/WP-248.md`, `spec/migrate.md` §11.1–§11.3, design
//! `docs/design/notes/195k-requalify-propose-then-judge.md` §2.2–§2.5).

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
use slip_reduce::fold::{BlobStore, FileSource, FoldOptions, Wraps, fold};
use slip_refactor::relocate::blocks::{MigrateClaimBuilder, plan_blocks};
use slip_refactor::relocate::requalify::{
    BodySite, ContestTally, Proposal, RefusedRoot, RowClass, Side, World, census_unit, survey_unit,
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
    /// Whether the row has a claim site (§11.3: class D and N rows only).
    site: bool,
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
    /// The owned macro-body sites whose P0 is `Spell` (WP-253).
    body_sites: Vec<BodySite>,
    /// The unit's round label: whether its plan refuses something, and the root
    /// openings it refuses (WP-253 item 6).
    refused: bool,
    refused_roots: Vec<RefusedRoot>,
    refused_nested: Vec<RefusedRoot>,
    /// The survey's error, when it failed (every other field is then empty).
    survey_error: Option<String>,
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
    /// at the first `sub` inside the first `needle` (FR2 R1). A needle written
    /// `KEEP:<needle>` plants a `keep` there instead (FR3, M20).
    plants: &'a [(&'a str, &'a str)],
    /// The fold's wraps mode (WP-252). Every K1 case folds `Wired` with no wrap writer:
    /// a mixed root is renamed whole, the plan these tests were written against (design
    /// 195-Ka §11 names `rq_world_mixed_run_unwired_is_m` and `rq_world_h_violation_fails_map`).
    /// Production folds `Unwired` until K6a, where a mixed root refuses `stay_not_honoured`.
    wraps: Wraps,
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

/// What a test sees of a unit whose survey fails (`Seen::survey_error`).
fn failed_survey(e: String) -> Seen {
    Seen {
        rows: Vec::new(),
        decls: Vec::new(),
        h_violations: Vec::new(),
        counters: BTreeMap::new(),
        census: Err(e.clone()),
        sites: Vec::new(),
        body_sites: Vec::new(),
        refused: false,
        refused_roots: Vec::new(),
        refused_nested: Vec::new(),
        survey_error: Some(e),
        insertion_build: Ok(()),
        macro_roots: Vec::new(),
        planted: Vec::new(),
    }
}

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
    let survey = match survey_unit(unit, r, own, &basis.0, &basis.1, &fref, &sp) {
        Ok(survey) => survey,
        Err(e) => return failed_survey(e),
    };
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
            let (keep, needle) = match needle.strip_prefix("KEEP:") {
                Some(n) => (true, n),
                None => (false, needle.as_str()),
            };
            let at = text.find(needle).expect("the needle is in the main file");
            let lo = (at + needle.find(sub.as_str()).expect("sub is in the needle")) as u64;
            let hi = lo + sub.len() as u64;
            let mut b = plan(unit, own, basis, r, &fref, &sp, true);
            if keep {
                b.push_keep(main, lo, hi, tiers::T0, None, &fref).unwrap();
            } else {
                b.push_replace(main, lo, hi, Vec::new(), Vec::new(), tiers::T0, None, &fref)
                    .unwrap();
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

    // Every row of Kiln's table, once each, in `WrittenRefId` order (§11.1, RQ-2).
    let ids: Vec<WrittenRefId> = survey.rows.iter().map(|row| row.id).collect();
    let table: Vec<WrittenRefId> = unit.ast().written_refs.iter().map(|(id, _)| id).collect();
    assert_eq!(ids, table, "rows are the table's, in WrittenRefId order");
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
                    Proposal::Keep | Proposal::Reroot | Proposal::Unseen
                    | Proposal::Split
                    | Proposal::ViewSplit
                    | Proposal::None
                    | Proposal::Prefix
                    | Proposal::Tail => String::new(),
                },
                facts: facts(unit, row.id),
                site: row.site.is_some(),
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
        body_sites: survey.body_sites.clone(),
        refused: survey.refused,
        refused_roots: survey.refused_roots.clone(),
        refused_nested: survey.refused_nested.clone(),
        survey_error: None,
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
    let mut opts = FoldOptions::new(rule_from(&from), ownership.clone(), c.wraps);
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
        wraps: Wraps::Wired,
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
        wraps: Wraps::Wired,
    })
}

/// The contest tally over observers.
fn tally(seen: &[Seen]) -> ContestTally {
    let mut t = ContestTally::default();
    for s in seen {
        t.add(&s.sites);
        t.add_body(&s.body_sites);
        t.add_round(s.refused, &s.refused_roots, &s.refused_nested);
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
// The world (§11.2)

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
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

#[allow(dead_code)]
fn rq_row_class_c_linkage_found_decl_side() {
    // `195k-cxx/c1_pre`: an extern "C" function declared in the old root by a
    // read-only dependency, called unqualified from moved code. The found
    // declaration is the dependency's (S), the holder moves (M): P0 spells it toward
    // the S view. Since WP-234 the call holds `g` (σ S); the block also holds a
    // mover `m`, so on `main` (no wrap) it is renamed whole and `g` is placed `M`
    // all the same (an H break the census counts), which is the shape P0 judges.
    let c1 = one(
        "rq-c1",
        &[
            (
                "dep/dep.h",
                "namespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } int m() { return 1; } }\nint main() { return legacy::g() + legacy::m(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1);
    assert_eq!(c1.side("legacy::g()", 3), Side::M, "{d}");
    assert_eq!(c1.h_violations, ["legacy::g()"], "{d}");
    let r = c1.row(3, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_s legacy", "{d}");
    // `c1b`: the same C entity is also declared by an owned block that moves, and
    // lookup finds that declaration (M): kept (`g`'s block holds a mover too, as
    // in `c1`). The entity (the dependency's first
    // declaration, S) would spell it (RQ-4).
    let c1b = one(
        "rq-c1b",
        &[
            ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nnamespace legacy { extern \"C\" { inline int cf(int) { return 0; } } }\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } int m() { return 1; } }\nint main() { return legacy::g() + legacy::m(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1b);
    assert_eq!(c1b.side("legacy::g()", 4), Side::M, "{d}");
    // The same broken basis as `c1`: `g` is held (σ S) and renamed with its
    // block (π M). `rq_row_class_c_linkage_held_caller` pins both shapes without
    // the mover, in a basis the census accepts.
    assert_eq!(c1b.h_violations, ["legacy::g()"], "{d}");
    assert!(c1b.census.is_err(), "{d}");
    let r = c1b.row(4, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal, Proposal::Keep, "{d}");
}

#[allow(dead_code)]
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

#[allow(dead_code)]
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
        from: "legacy",
        rebuilt: None,
        plants: &[],
        wraps: Wraps::Wired,
    })
    .pop()
    .unwrap();
    assert_eq!(s.counters.get("m4.rq.unplanned_waived"), Some(&1), "{:?}", s.counters);
    assert_eq!(s.side("legacy::f()", 2), Side::S, "an unclaimed block is not applied");
    // H is not checked at an unclaimed opening (§11.2: only where the plan holds a
    // `replace` or a `keep`), though σ moves `f` and `g` and π keeps them (FR4).
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
    assert_eq!(s.counters["m4.rq.h_violation"], 0);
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

#[allow(dead_code)]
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
        from: "legacy",
        rebuilt: None,
        plants: &[],
        wraps: Wraps::Wired,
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
#[allow(dead_code)]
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
#[allow(dead_code)]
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
#[allow(dead_code)]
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

/// RQ-14 (§11.3; design 195-Ka §3.2, proof `ns1`; flips WP-248's F4 pin): a row
/// naming a namespace proposes nothing (`Prefix`); P0 is read at the name's
/// anchor, whose π is its segment's. With `legacy` opened by a read-only
/// dependency (`D`, π `Out`) and by an owned mover (`g`), the shared header's
/// names are `keep` (`legacy::D`) and `spell_m legacy` (`legacy::g`) in both
/// include orders: no contest. Before RQ-14 the `legacy` qualifier took π of the
/// unit's first opening, so it was `keep` in one observer and `spell_m` in the
/// other. Control: with the dependency's opening owned, `D` moves too, still no
/// contest.
#[allow(dead_code)]
fn rq_name_anchor_include_order() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { struct D {}; }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { legacy::D d; (void)d; return legacy::g(); }\n"),
        (
            "a.cpp",
            "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"s.h\"\nint a() { return u(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"dep/d.h\"\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen_of = |name: &str, readonly: Option<&str>| {
        run(&Case {
            name,
            files: &files,
            readonly,
            policy: "",
            mains: &["a.cpp", "b.cpp"],
            patch_a: None,
            from: "legacy",
            rebuilt: None,
            plants: &[],
            wraps: Wraps::Wired,
        })
    };
    for (name, readonly, d_wants) in
        [("rq-nsorder", Some("dep"), "keep"), ("rq-nsorder-owned", None, "spell_m legacy")]
    {
        let seen = seen_of(name, readonly);
        let d = dumps(&seen);
        for s in &seen {
            for r in s.rows.iter().filter(|r| r.file == "s.h" && r.text == "legacy") {
                assert_eq!(r.proposal, Proposal::Prefix, "{name}: {d}");
                assert!(!r.site, "{name}: {d}");
            }
            assert_eq!(s.row(2, "legacy::D").proposal_text, d_wants, "{name}: {d}");
            assert_eq!(s.row(2, "legacy::g").proposal_text, "spell_m legacy", "{name}: {d}");
        }
        let t = tally(&seen);
        assert_eq!(t.shared(), 2, "{name}: {t:?}\n{d}");
        assert_eq!(t.contested(), 0, "{name}: {t:?}\n{d}");
    }
}

/// F6: the LLVM `SmallString` shape. A stayer defined in a kept opening and
/// forward-declared in a renamed one breaks H at the forward declaration; which
/// redeclaration lookup finds at a use in a shared header depends on include order,
/// so observers' P0 differ there. The contest is counted as `contested_h`. Variant:
/// a plain class.
#[allow(dead_code)]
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
            from: "legacy",
            rebuilt: None,
            plants: &[],
            wraps: Wraps::Wired,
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
#[allow(dead_code)]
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
        assert!(e.contains("renames no root opening"), "{name}: {e}");
    }
}

// ---------------------------------------------------------------------------
// Fix round 2: guards and rules over every site and input they claim

/// FR2 R1: every `replace` in the plan must rename a root opening at its tier-0
/// name token; `World::build` fails closed on any other, whatever the anchor. The
/// review's case: a `replace` at the macro invocation of a macro-spelled opening
/// name (`namespace NSNAME {`), where `plan_blocks` anchors its `macro_body`
/// refusal (the body token is F8's case). Variants: a written qualifier, a nested
/// opening's own name, part of the root's name token, a function's name. Control:
/// a second `replace` at the root's own name token is placed.
#[allow(dead_code)]
fn rq_world_unplaced_replace_fails_closed() {
    let s = run(&Case {
        name: "rq-unplaced-inv",
        files: &[(
            "a.cpp",
            "#define NSNAME legacy\nnamespace NSNAME {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
        )],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[("namespace NSNAME {", "NSNAME")],
        wraps: Wraps::Wired,
    })
    .pop()
    .unwrap();
    assert_eq!(s.side("legacy::f()", 3), Side::S, "{}", dump(&s));
    let e = s.planted[0].as_ref().expect_err("a replace at the invocation fails the world");
    assert!(e.contains("renames no root opening"), "{e}");

    let s = run(&Case {
        name: "rq-unplaced-variants",
        files: &[(
            "a.cpp",
            "namespace legacy {\nnamespace inner { inline int f() { return 1; } }\n}\nint u() { return legacy::inner::f(); }\n",
        )],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[
            ("return legacy::inner", "legacy"),
            ("namespace inner", "inner"),
            ("namespace legacy {", "legac"),
            ("int u()", "u"),
            ("namespace legacy {", "legacy"),
        ],
        wraps: Wraps::Wired,
    })
    .pop()
    .unwrap();
    assert_eq!(s.side("legacy::inner::f()", 2), Side::M, "{}", dump(&s));
    for (i, what) in ["a qualifier", "a nested opening", "part of the token", "a function"]
        .into_iter()
        .enumerate()
    {
        let e = s.planted[i].as_ref().expect_err(what);
        assert!(e.contains("renames no root opening"), "{what}: {e}");
    }
    assert!(s.planted[4].is_ok(), "the root's own token: {:?}", s.planted[4]);
}

/// FR2 R1 controls (review Q2): the `namespace` keyword from a macro with the name
/// a file token, and a nested opening whose inner name is macro-spelled, both
/// rename the root at a tier-0 name token: π is `M` and the world builds.
#[allow(dead_code)]
fn rq_world_tier0_root_name_with_macros_nearby() {
    for (name, text, f, line) in [
        (
            "rq-kw-macro",
            "#define NAMESPACE namespace\nNAMESPACE legacy {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
            "legacy::f()",
            3,
        ),
        (
            "rq-inner-macro",
            "#define IN inner\nnamespace legacy::IN {\ninline int f() { return 1; }\n}\nint u() { return legacy::inner::f(); }\n",
            "legacy::inner::f()",
            3,
        ),
    ] {
        let s = one(name, &[("a.cpp", text)], None, "");
        assert!(s.census.is_ok(), "{name}: {:?}", s.census);
        assert_eq!(s.side(f, line), Side::M, "{name}: {}", dump(&s));
        assert!(s.macro_roots.is_empty(), "{name}: {:?}", s.macro_roots);
    }
}

/// FR2 R2, then RQ-14 (§11.3; design 195-Ka §3.2): a kept owned opening (its
/// units all stay) and a renamed one in two include orders. Before RQ-14 the
/// shared header's `legacy` qualifier was `keep` in one observer and `spell_m` in
/// the other; now it is a `Prefix` with no site, the name's anchor `g` proposes
/// `spell_m legacy` in both, and nothing is contested.
#[allow(dead_code)]
fn rq_row_names_namespace_owned_kept_and_renamed() {
    let files = [
        ("kept.h", "#pragma once\nnamespace legacy { inline int k() { return 0; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int g() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { return legacy::g(); }\n"),
        (
            "a.cpp",
            "#include \"kept.h\"\n#include \"own.h\"\n#include \"s.h\"\nint a() { return u(); }\n",
        ),
        (
            "b.cpp",
            "#include \"own.h\"\n#include \"kept.h\"\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen = many("rq-ns-owned-kept", &files, None, "stay legacy::k()\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert_eq!(s.side("legacy::k()", 2), Side::S, "{d}");
        assert_eq!(s.side("legacy::g()", 2), Side::M, "{d}");
        assert!(s.h_violations.is_empty(), "{d}");
    }
    for s in &seen {
        assert_eq!(s.row(2, "legacy").proposal, Proposal::Prefix, "{d}");
        assert_eq!(s.row(2, "legacy::g").proposal_text, "spell_m legacy", "{d}");
    }
    let t = tally(&seen);
    assert_eq!(t.shared(), 1, "{d}");
    assert_eq!(t.contested(), 0, "{d}");
}

/// FR2 R3: `contested_h` counts a contested site where some observer's found
/// declaration breaks H; it does not establish that the contest comes from the
/// break. `f(1)` in a shared header: b sees only the owned `f(long)` (keep), c the
/// dependency's `f(int)` (`spell_s`): contested, no H break. a also finds `f(int)`,
/// through its redeclaration in a renamed opening (π M, σ S), and says keep like
/// b: the b/c contest is now counted `contested_h` too.
#[allow(dead_code)]
fn rq_contested_h_is_any_observer() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        ("fwd.h", "#pragma once\nnamespace legacy { int f(int); inline int mm() { return 1; } }\n"),
        ("own.h", "#pragma once\nnamespace legacy { inline int f(long) { return 1; } }\n"),
        ("use.h", "#pragma once\nnamespace legacy { inline int t() { return f(1); } }\n"),
        (
            "a.cpp",
            "#include \"dep/d.h\"\n#include \"fwd.h\"\n#include \"own.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n",
        ),
        ("b.cpp", "#include \"own.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n"),
        (
            "c.cpp",
            "#include \"dep/d.h\"\n#include \"own.h\"\n#include \"use.h\"\nint c() { return legacy::t(); }\n",
        ),
    ];
    let seen = many("rq-ch-bc", &files, Some("dep"), "", &["b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    let t = tally(&seen);
    assert_eq!((t.contested(), t.contested_h()), (1, 0), "{d}");
    let seen = many("rq-ch-abc", &files, Some("dep"), "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    assert!(!seen[0].h_violations.is_empty(), "a breaks H: {d}");
    let t = tally(&seen);
    assert_eq!((t.contested(), t.contested_h()), (1, 1), "{d}");
    // FR3: the tally does not depend on the order observers are fed in (§11.3).
    for order in [[2, 1, 0], [1, 0, 2], [2, 0, 1]] {
        let mut t = ContestTally::default();
        for i in order {
            t.add(&seen[i].sites);
        }
        assert_eq!((t.shared(), t.contested(), t.contested_h()), t_ref(&seen), "{order:?}: {d}");
    }
}

/// The tally's three counts in the observers' own order.
fn t_ref(seen: &[Seen]) -> (u64, u64, u64) {
    let t = tally(seen);
    (t.shared(), t.contested(), t.contested_h())
}

/// FR2 R4 (M17): `::f` starts at the global namespace, so `side_text` is `S`
/// whatever the chain's leader is; a global using-directive makes `::f` find
/// `legacy::f` (M) from inside a moving opening: `spell_m`. Variant: `::legacy::f`.
#[allow(dead_code)]
fn rq_side_text_global_qualifier() {
    let s = one(
        "rq-global-qual",
        &[(
            "a.cpp",
            "namespace legacy { inline int f() { return 1; } }\nusing namespace legacy;\nnamespace legacy { inline int g() { return ::f() + ::legacy::f(); } }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(3, "::f").proposal_text, "spell_m legacy", "{d}");
    assert_eq!(s.row(3, "::legacy::f").proposal_text, "spell_m legacy", "{d}");
}

/// FR2 R4 (M18): class L reads the found declaration before the entity: a
/// block-scope using-declaration's shadow is what `f` finds, bound in a block
/// scope, so the row is L though its entity is a namespace member.
#[allow(dead_code)]
fn rq_row_class_l_found_before_entity() {
    let s = one(
        "rq-l-found",
        &[(
            "a.cpp",
            "namespace legacy { inline int f() { return 1; } }\nint g() { using legacy::f; return f(); }\n",
        )],
        None,
        "",
    );
    assert_eq!(s.row(2, "f").class, RowClass::L, "{}", dump(&s));
}

/// FR2 R4 (M19): P0 keeps when the found side is `Out`, before `side_text` is
/// asked: a global function called from a moving opening, unqualified or `::`.
#[allow(dead_code)]
fn rq_p0_out_found_keeps() {
    let s = one(
        "rq-out-keeps",
        &[("a.cpp", "int gf();\nnamespace legacy { inline int h() { return gf() + ::gf(); } }\n")],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(s.row(2, "gf").proposal_text, "keep", "{d}");
    assert_eq!(s.row(2, "::gf").proposal_text, "keep", "{d}");
}

/// FR2 R4 (M27): `found_breaks_h` is per found declaration (its π differs from
/// its σ), not per unit. In the F6 shape the observer whose lookup finds the
/// definition (π S = σ) is not flagged; the one that finds the forward
/// declaration in the renamed opening (π M) is. Variant: a found using-shadow in a
/// moving opening is no member H checks and is not flagged.
#[allow(dead_code)]
fn rq_found_breaks_h_per_observer() {
    let files = [
        ("s.h", "#pragma once\nnamespace legacy { struct S { char b[4]; }; }\n"),
        ("fwd.h", "#pragma once\nnamespace legacy { struct S; inline int m() { return 1; } }\n"),
        (
            "use.h",
            "#pragma once\nnamespace legacy { inline int t() { S x; return sizeof x + m(); } }\n",
        ),
        (
            "a.cpp",
            "#include \"s.h\"\n#include \"fwd.h\"\n#include \"use.h\"\nint a() { return legacy::t(); }\n",
        ),
        (
            "b.cpp",
            "#include \"fwd.h\"\n#include \"s.h\"\n#include \"use.h\"\nint b() { return legacy::t(); }\n",
        ),
    ];
    let seen = many("rq-breaks-h-obs", &files, None, "stay legacy::S\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    // The `S` of `S x;` in use.h.
    let flags: Vec<bool> = seen
        .iter()
        .flat_map(|s| s.sites.iter())
        .filter(|x| String::from_utf8_lossy(&x.path).ends_with("use.h") && x.lo == 49)
        .map(|x| x.found_breaks_h)
        .collect();
    assert_eq!(flags.len(), 2, "{d}");
    assert_eq!(flags.iter().filter(|&&f| f).count(), 1, "{flags:?}\n{d}");

    let s = one(
        "rq-breaks-h-shadow",
        &[
            ("s.h", "#pragma once\nnamespace legacy { struct S { char b[4]; }; }\n"),
            (
                "fwd.h",
                "#pragma once\nnamespace legacy { struct S; inline int m() { return 1; } }\n",
            ),
            (
                "sh.h",
                "#pragma once\nnamespace legacy { namespace inner { using legacy::S; } inline int m2() { return 2; } }\n",
            ),
            (
                "a.cpp",
                "#include \"s.h\"\n#include \"fwd.h\"\n#include \"sh.h\"\nint a() { legacy::inner::S y; return sizeof y; }\n",
            ),
        ],
        None,
        "stay legacy::S\n",
    );
    let d = format!("{}{}", dump(&s), site_dump(&s));
    let r = s.row(4, "legacy::inner::S");
    assert_eq!(r.class, RowClass::N, "{d}");
    let site = s
        .sites
        .iter()
        .find(|x| {
            x.proposal == r.proposal_text && String::from_utf8_lossy(&x.path).ends_with("a.cpp")
        })
        .expect("the row's site");
    assert!(!site.found_breaks_h, "{d}");
}

/// FR2 R4 (M28): `side_text` is `S` when the written name's leader is the root or a
/// namespace above it, as with the two-component rule `outer::legacy ⇒
/// outer::acme` (§2.5): `outer::legacy::f`, `legacy::f` and `::outer::legacy::f`
/// from a moving opening all spell `M`.
#[allow(dead_code)]
fn rq_side_text_two_component_rule() {
    let s = run(&Case {
        name: "rq-two-comp",
        files: &[(
            "a.cpp",
            "namespace outer::legacy {\ninline int f() { return 1; }\n}\nnamespace outer::legacy {\ninline int g() { return outer::legacy::f() + legacy::f() + ::outer::legacy::f(); }\n}\nint u() { return outer::legacy::g(); }\n",
        )],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "outer::legacy",
        rebuilt: None,
        plants: &[],
        wraps: Wraps::Wired,
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    assert_eq!(s.side("outer::legacy::f()", 2), Side::M, "{d}");
    for text in ["outer::legacy::f", "legacy::f", "::outer::legacy::f"] {
        assert_eq!(s.row(5, text).proposal_text, "spell_m outer::legacy", "{text}: {d}");
    }
}

/// FR2 R4 (M25): a rebuilt file is not owned: its rows are class X (§11.3), like a
/// read-only file's.
#[allow(dead_code)]
fn rq_row_class_rebuilt_file() {
    let s = run(&Case {
        name: "rq-rebuilt",
        files: &[
            ("gen/g.h", "#pragma once\ninline int q() { return legacy::f(); }\n"),
            (
                "a.cpp",
                "namespace legacy {\ninline int f() { return 1; }\n}\n#include \"gen/g.h\"\nint u() { return q(); }\n",
            ),
        ],
        readonly: None,
        policy: "",
        mains: &["a.cpp"],
        patch_a: None,
        from: "legacy",
        rebuilt: Some("gen"),
        plants: &[],
        wraps: Wraps::Wired,
    })
    .pop()
    .unwrap();
    let d = dump(&s);
    let r = s.row(2, "legacy::f");
    assert_eq!(r.file, "g.h", "{d}");
    assert_eq!(r.class, RowClass::X, "{d}");
}

/// A case on `a.cpp` alone (or the last file as the main one), rule `from`, with
/// planted claims.
fn case(name: &str, files: &[(&str, &str)], from: &str, plants: &[(&str, &str)]) -> Seen {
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
        wraps: Wraps::Wired,
    })
    .pop()
    .unwrap()
}

/// FR3 F2: a spell's view is defined only when one namespace holds every found
/// declaration (§11.3); no order of the found set picks one. A parenthesized
/// dependent call (a closed set, no ADL: class N) whose set holds `legacy::a::f(int)`
/// and `legacy::b::f(long)` is `ViewSplit`, whichever namespace is declared
/// first: clang 19 binds `w<int>` to `legacy::a::f(int)`, and a spell toward
/// `legacy::b` would bind `f(long)` (review-248 c, `cxx/view.cpp`).
#[allow(dead_code)]
fn rq_spell_view_split_across_namespaces() {
    for (name, first, second) in [
        (
            "rq-view-split-ab",
            "a { inline int f(int) { return 1; } }",
            "b { inline int f(long) { return 2; } }",
        ),
        (
            "rq-view-split-ba",
            "b { inline int f(long) { return 2; } }",
            "a { inline int f(int) { return 1; } }",
        ),
    ] {
        let text = format!(
            "namespace legacy::{first}\nnamespace legacy::{second}\nusing namespace legacy::a;\nusing namespace legacy::b;\ntemplate <class T> int w(T x) {{ return (f)(x); }}\nint u() {{ return w(1); }}\n"
        );
        let s = case(name, &[("a.cpp", &text)], "legacy", &[]);
        let d = dump(&s);
        let r = s.row(5, "f");
        assert_eq!(r.class, RowClass::N, "{name}: {d}");
        assert!(
            r.facts.contains("legacy::a::f(int)") && r.facts.contains("legacy::b::f(long)"),
            "{name}: {d}"
        );
        assert_eq!(r.proposal, Proposal::ViewSplit, "{name}: {d}");
        assert_eq!(r.proposal_text, "view_split", "{name}: {d}");
        assert_eq!(s.counters["m4.rq.view_split"], 1, "{name}: {d}");
    }
}

/// FR3 F2, the control: one namespace holds every found declaration, also when
/// they sit in two openings of it, so the view is that namespace (Kiln's
/// `enclosing_namespace`, a reopened namespace's first declaration).
#[allow(dead_code)]
fn rq_spell_view_one_namespace() {
    for (name, text) in [
        (
            "rq-view-one",
            "namespace legacy::a { inline int f(int) { return 1; } inline int f(long) { return 2; } }\nnamespace legacy::b { inline int g() { return 3; } }\nusing namespace legacy::a;\nusing namespace legacy::b;\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n",
        ),
        (
            "rq-view-one-reopened",
            "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::a { inline int f(long) { return 2; } }\nusing namespace legacy::a;\nnamespace legacy::b { inline int g() { return 3; } }\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n",
        ),
    ] {
        let s = case(name, &[("a.cpp", text)], "legacy", &[]);
        let d = dump(&s);
        let r = s.row(5, "f");
        assert_eq!(r.class, RowClass::N, "{name}: {d}");
        assert!(
            r.facts.contains("legacy::a::f(int)") && r.facts.contains("legacy::a::f(long)"),
            "{name}: {d}"
        );
        assert_eq!(r.proposal_text, "spell_m legacy::a", "{name}: {d}");
        assert_eq!(r.view, "legacy::a", "{name}: {d}");
        assert_eq!(s.counters["m4.rq.view_split"], 0, "{name}: {d}");
    }
}

/// FR3 F1 (N5): `Split` when the found declarations are on two sides. The
/// definition set of `legacy::f(t)` holds a read-only `legacy::f(int)` (S) and an
/// owned, renamed `legacy::f(long)` (M).
#[allow(dead_code)]
fn rq_p0_split_two_sides() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy { inline int f(int) { return 0; } }\n"),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { inline int f(long) { return 1; } }\ntemplate <class T> int h(T t) { return legacy::f(t); }\nint x = h(1);\n",
        ),
    ];
    let s = one("rq-split", &files, Some("dep"), "");
    let d = dump(&s);
    assert_eq!(s.side("legacy::f(long)", 2), Side::M, "{d}");
    let r = s.row(3, "legacy::f");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert!(r.facts.contains("legacy::f(int)") && r.facts.contains("legacy::f(long)"), "{d}");
    assert_eq!(r.proposal, Proposal::Split, "{d}");
    assert_eq!(r.proposal_text, "split", "{d}");
}

/// FR3 F1 (N1): class X reads the whole written name. A qualifier spelled by a
/// macro (`LG::f()`) makes the name's row X although `f` is file text, and the
/// qualifier's row X too.
#[allow(dead_code)]
fn rq_row_class_x_macro_qualifier() {
    let s = case(
        "rq-x-macro-qualifier",
        &[(
            "a.cpp",
            "#define LG legacy\nnamespace legacy { inline int f() { return 1; } }\nint u() { return LG::f(); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let on3: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3 && r.role != "redecl").collect();
    assert!(on3.iter().any(|r| r.role == "expr"), "{d}");
    assert!(on3.iter().any(|r| r.role == "nns"), "{d}");
    assert!(
        on3.iter().filter(|r| r.role == "expr" || r.role == "nns").all(|r| r.class == RowClass::X),
        "{d}"
    );
    assert!(s.sites.is_empty(), "{d}\n{}", site_dump(&s));
}

/// FR3 F1 (N2): a member row that found nothing (a dependent `t.foo`) is local.
#[allow(dead_code)]
fn rq_row_class_l_unresolved_member() {
    let s = case(
        "rq-l-unresolved-member",
        &[("a.cpp", "namespace legacy { template <class T> int f(T t) { return t.foo; } }\n")],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let r = s.row(1, "foo");
    assert_eq!(r.role, "member", "{d}");
    assert!(r.facts.contains("found=- entity=-"), "{d}");
    assert_eq!(r.class, RowClass::L, "{d}");
}

/// FR3 F1 (N3): class A from the definition's found set alone. In a template no
/// specialization of which is instantiated, `f(u)` has no `SpecRef` row; its set
/// allows ADL.
#[allow(dead_code)]
fn rq_row_class_a_definition_set_only() {
    let s = case(
        "rq-a-definition-set",
        &[(
            "a.cpp",
            "namespace legacy { struct T {}; void f(T); }\ntemplate <class U> void h(U u) { f(u); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let r = s.row(2, "f");
    assert!(r.facts.starts_with("dep=true"), "{d}");
    assert_eq!(r.class, RowClass::A, "{d}");
}

/// FR3 F1 (M20): §11.2 rule 1 — a root opening is `M` if the plan holds a
/// `replace` at its name token, whatever else is there. A `keep` planted beside the
/// plan's `replace` leaves the opening renamed, so the world builds (read `keep`
/// first, the `replace` would be unplaced and fail it).
#[allow(dead_code)]
fn rq_world_keep_beside_replace_is_m() {
    let s = case(
        "rq-keep-beside-replace",
        &[(
            "a.cpp",
            "namespace legacy {\ninline int f() { return 1; }\n}\nint u() { return legacy::f(); }\n",
        )],
        "legacy",
        &[("KEEP:namespace legacy {", "legacy")],
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy::f()", 2), Side::M, "{d}");
    assert_eq!(s.planted.len(), 1);
    assert!(s.planted[0].is_ok(), "{:?}", s.planted[0]);
}

/// FR3 F3: the `c1`/`c1b` shapes without a mover, as `main` plans them since
/// WP-234. `c1`: the call to the dependency's `extern "C"` `cf` holds `g` (σ S),
/// so its opening is kept, `g` is `S` and the row keeps; the census holds. `c1b`:
/// lookup finds the owned `cf`, whose opening moves (M), from the held `g` (S):
/// spelled toward the M view; the census holds.
#[allow(dead_code)]
fn rq_row_class_c_linkage_held_caller() {
    let c1 = one(
        "rq-c1-held",
        &[
            ("dep/dep.h", "namespace legacy { extern \"C\" int cf(int); }\n"),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } }\nint main() { return legacy::g(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&c1);
    assert_eq!(c1.side("legacy::g()", 3), Side::S, "{d}");
    assert!(c1.h_violations.is_empty(), "{d}");
    assert!(c1.census.is_ok(), "{:?}\n{d}", c1.census);
    let r = c1.row(3, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "keep", "{d}");

    let c1b = one(
        "rq-c1b-held",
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
    assert_eq!(c1b.side("legacy::g()", 4), Side::S, "{d}");
    assert!(c1b.h_violations.is_empty(), "{d}");
    assert!(c1b.census.is_ok(), "{:?}\n{d}", c1b.census);
    let r = c1b.row(4, "cf");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_m legacy", "{d}");
}

/// FR3 F2, a variant: a using-shadow counts as itself (§11.1), so its view is the
/// namespace of the using-declaration, not of what it names. `legacy::a::f(x)`
/// finds `legacy::a::f(int)` and, through `using legacy::b::f;` in `legacy::a`,
/// the shadow of `legacy::b::f(long)`: one namespace, `legacy::a`.
#[allow(dead_code)]
fn rq_spell_view_using_shadow_is_its_own() {
    let s = case(
        "rq-view-shadow",
        &[(
            "a.cpp",
            "namespace legacy::a { inline int f(int) { return 1; } }\nnamespace legacy::b { inline int f(long) { return 2; } }\nnamespace legacy::a { using legacy::b::f; }\ntemplate <class T> int w(T x) { return legacy::a::f(x); }\nint u() { return w(1); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let r = s.row(4, "legacy::a::f");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal_text, "spell_m legacy::a", "{d}");
}

// ---------------------------------------------------------------------------
// WP-248 FR4: rules whose answer depends on an order or a source no test pinned.

/// FR4 F1: class L reads the found declarations (§11.3, the sources P0 reads)
/// when the row has no record of its own. A dependent `legacy::C::sm(t)` has no
/// `found` or `entity`; its definition set is `C::sm(int)`, `C::sm(long)`, class
/// members, so it is L as the non-dependent `legacy::C::sm(1)` is (review-248 d:
/// as class N it got the view `legacy`, and clang 19 rejects `::legacy::sm(t)`,
/// `cxx/member_dep.cpp`). Variants: an unqualified dependent call in a member
/// function template finding the class's overloads is L; a dependent call whose
/// set holds namespace members only stays N.
#[allow(dead_code)]
fn rq_row_class_l_dependent_class_member_set() {
    let s = case(
        "rq-l-dep-member-set",
        &[(
            "a.cpp",
            "namespace legacy { struct C { static int sm(int) { return 1; } static int sm(long) { return 2; } template <class T> int w(T t) { return sm(t); } }; inline int f(int) { return 3; } inline int f(long) { return 4; } }\nint nd() { return legacy::C::sm(1); }\ntemplate <class T> int w(T t) { return legacy::C::sm(t); }\nint u() { return w(1) + legacy::C{}.w(1); }\ntemplate <class T> int v(T t) { return legacy::f(t); }\nint x = v(1);\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let nd = s.row(2, "legacy::C::sm");
    assert!(nd.facts.starts_with("dep=false"), "{d}");
    assert_eq!(nd.class, RowClass::L, "{d}");
    let dep = s.row(3, "legacy::C::sm");
    assert!(dep.facts.starts_with("dep=true") && dep.facts.contains("found=- entity=-"), "{d}");
    assert!(dep.facts.contains("C::sm(int)") && dep.facts.contains("C::sm(long)"), "{d}");
    assert_eq!(dep.class, RowClass::L, "{d}");
    let inner = s.row(1, "sm");
    assert!(inner.facts.starts_with("dep=true"), "{d}");
    assert_eq!(inner.class, RowClass::L, "{d}");
    let ns = s.row(5, "legacy::f");
    assert!(ns.facts.starts_with("dep=true") && ns.facts.contains("found=- entity=-"), "{d}");
    assert_eq!(ns.class, RowClass::N, "{d}");
}

/// FR4 F3, then RQ-14 (§11.3; design 195-Ka §3.1): a row whose found declaration
/// is a namespace proposes nothing (`Prefix`, no view), whether it qualifies a
/// name (`legacy::a::C`) or is a directive's target (a name with no anchor); the
/// anchor `C` has the class's holding namespace as its view, and the member after
/// it (`sm`) is a `Tail`.
#[allow(dead_code)]
fn rq_spell_view_namespace_row() {
    let s = case(
        "rq-view-ns-row",
        &[(
            "a.cpp",
            "namespace legacy::a { struct C { static int sm(int) { return 1; } }; }\nusing namespace legacy::a;\nint u() { return legacy::a::C::sm(1); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    for (line, text) in [(2, "legacy"), (2, "legacy::a"), (3, "legacy"), (3, "legacy::a")] {
        let r = s.row(line, text);
        assert_eq!(r.proposal, Proposal::Prefix, "line {line} `{text}`: {d}");
        assert_eq!(r.view, "", "line {line} `{text}`: {d}");
        assert!(!r.site, "line {line} `{text}`: {d}");
    }
    let c = s.row(3, "legacy::a::C");
    assert_eq!(c.proposal_text, "spell_m legacy::a", "{d}");
    assert_eq!(c.view, "legacy::a", "{d}");
    assert!(c.site, "{d}");
    assert_eq!(s.row(3, "legacy::a::C::sm").proposal, Proposal::Tail, "{d}");
    // The rows naming a namespace are counted: `legacy` and `legacy::a` of the
    // directive and of the call.
    assert_eq!(s.counters["m4.rq.names_namespace"], 4, "{d}");
}

/// FR4 sweep: class L's context walk passes through Kiln's transparent contexts
/// (`Ast::is_transparent`: linkage specifications, unscoped enumerations), so an
/// unscoped enumerator or an `extern "C++"` function of a namespace is not local;
/// an unscoped enumerator of a class is. A structured binding is local by its
/// context, not its kind: one in a block is L, one at namespace scope is a
/// member of the namespace ([dcl.struct.bind]: the names are introduced in the
/// declaration's scope), so `legacy::pa` is N (it was L by kind before FR4).
#[allow(dead_code)]
fn rq_row_class_l_transparent_contexts() {
    let s = case(
        "rq-l-transparent",
        &[(
            "a.cpp",
            "namespace legacy { enum U { u }; extern \"C++\" { inline int lf() { return 1; } } struct C { enum { cu }; }; struct P { int a, b; }; auto [pa, pb] = P{}; }\nint g() { auto [x, y] = legacy::P{}; return legacy::u + legacy::lf() + legacy::C::cu + x + y + legacy::pa; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.row(2, "legacy::u").class, RowClass::N, "{d}");
    assert_eq!(s.row(2, "legacy::lf").class, RowClass::N, "{d}");
    assert_eq!(s.row(2, "legacy::C::cu").class, RowClass::L, "{d}");
    assert_eq!(s.row(2, "x").class, RowClass::L, "{d}");
    let pa = s.row(2, "legacy::pa");
    assert_eq!(pa.class, RowClass::N, "{d}");
    assert_eq!(pa.proposal_text, "spell_m legacy", "{d}");
}

/// FR4 sweep: class X reads Kiln's `REF_INEXACT` (§11.3; Kiln §18.2.1): an
/// operator-function-id with a directive between its tokens is not one run of
/// text, so its range is its first token only, and the row is X although that
/// token is plain owned text.
#[allow(dead_code)]
fn rq_row_class_x_inexact() {
    let s = case(
        "rq-x-inexact",
        &[(
            "a.cpp",
            "namespace legacy { struct V {}; inline bool operator==(V, V) { return true; } }\nbool b = legacy::operator\n#define Q 1\n==(legacy::V{}, legacy::V{});\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let r: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 2 && r.role == "expr").collect();
    assert_eq!(r.len(), 1, "{d}");
    assert_eq!(r[0].class, RowClass::X, "{d}");
    assert!(!r[0].site, "{d}");
}

/// FR4 sweep: `side_text`'s leader rules (§11.3). From inside a moving opening
/// (holder `M`), with the found declaration `M`:
/// - a leader after `decltype(…)::` (a specifier link) is the row itself, so the
///   holder decides: `keep`;
/// - a leader naming a namespace below the root (`a::f`, path `legacy::a`, not a
///   prefix of `--from`) is not the root's text: the holder decides, `keep`;
/// - a leader naming a namespace alias of the root (`L::f`) is not a namespace
///   row: the alias is the name's anchor (RQ-14), the holder decides, `keep`,
///   and `f` after it is a `Tail`;
/// - control: `legacy::f` starts at the root's name, `S`: `spell_m legacy`.
#[allow(dead_code)]
fn rq_side_text_leader_rules() {
    let s = case(
        "rq-leader-rules",
        &[(
            "a.cpp",
            "namespace legacy { enum E { A }; namespace a { inline int f() { return 1; } } inline int f() { return 2; } }\nnamespace L = legacy;\nnamespace legacy { inline int g() { return decltype(E())::A + a::f() + L::f() + legacy::f(); } }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy::g()", 3), Side::M, "{d}");
    for text in ["decltype(E())::A", "a::f", "L"] {
        let r = s.row(3, text);
        assert_eq!(r.class, RowClass::N, "`{text}`: {d}");
        assert_eq!(r.proposal_text, "keep", "`{text}`: {d}");
    }
    assert_eq!(s.row(3, "L::f").proposal, Proposal::Tail, "{d}");
    assert_eq!(s.row(3, "legacy::f").proposal_text, "spell_m legacy", "{d}");
}

/// FR4 sweep: an `elaborated` row's T/D split reads Kiln's holder (§11.3, Kiln
/// §18.3): a friend class template declarator (`template <class T> friend struct
/// F;`) is D, as `friend struct F;` is; a redeclaring `struct S;` is T.
#[allow(dead_code)]
fn rq_row_class_friend_template_tag() {
    let s = case(
        "rq-friend-template-tag",
        &[(
            "a.cpp",
            "namespace legacy { template <class T> struct F; struct G; struct H { template <class T> friend struct F; friend struct G; }; struct G; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let at = |text: &str| -> Vec<RowClass> {
        s.rows
            .iter()
            .filter(|r| r.line == 1 && r.text == text && r.role == "elaborated")
            .map(|r| r.class)
            .collect()
    };
    let f = at("F");
    assert!(!f.is_empty() && f.iter().all(|&c| c == RowClass::D), "{d}");
    let g = at("G");
    assert!(g.contains(&RowClass::D) && g.contains(&RowClass::T), "{d}");
}

/// FR4 sweep, then RQ-14: only the anchor of a class D or N written name has a
/// claim site (§11.3, `m4.rq.sites`); L, O, A and T names in plain owned text
/// have none, nor has a `Prefix` row (`legacy` in `legacy::V`).
#[allow(dead_code)]
fn rq_sites_only_d_and_n() {
    let s = case(
        "rq-sites-dn",
        &[(
            "a.cpp",
            "namespace legacy { struct V {}; inline V operator+(V, V) { return {}; } inline int h(V) { return 0; } struct S {}; struct S; }\nint g(int p) { legacy::V v = legacy::V{} + legacy::V{}; return h(v) + p; }\nnamespace other { using legacy::S; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    let mut seen = std::collections::BTreeSet::new();
    let mut prefixes = 0;
    for r in &s.rows {
        if matches!(r.proposal, Proposal::Prefix | Proposal::Tail) {
            prefixes += 1;
            assert!(!r.site, "{r:?}\n{d}");
            continue;
        }
        if r.class != RowClass::X {
            seen.insert(r.class);
        }
        let want = matches!(r.class, RowClass::D | RowClass::N);
        assert_eq!(r.site, want, "{r:?}\n{d}");
    }
    assert_eq!(prefixes, 4, "{d}");
    for c in [RowClass::L, RowClass::O, RowClass::A, RowClass::T, RowClass::D, RowClass::N] {
        assert!(seen.contains(&c), "no {c:?} row\n{d}");
    }
    let sites = s.rows.iter().filter(|r| r.site).count() as u64;
    assert_eq!(s.counters["m4.rq.sites"], sites, "{d}");
    assert_eq!(s.sites.len() as u64, sites, "{d}");
}

/// FR4 sweep: a root opening is a namespace whose path, unnamed components
/// included, is `--from` (§11.1): `legacy` inside an unnamed namespace is not
/// one, so its members are `Out`.
#[allow(dead_code)]
fn rq_world_root_path_with_unnamed() {
    let s = case(
        "rq-root-anon",
        &[(
            "a.cpp",
            "namespace { namespace legacy { inline int f() { return 1; } } }\nnamespace legacy { inline int f() { return 2; } }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.side("(anonymous namespace)::legacy::f()", 1), Side::Out, "{d}");
    assert_eq!(s.side("legacy::f()", 2), Side::M, "{d}");
}

/// FR4 sweep: Kiln's token-less selections are counted, not rows (§11.1): a
/// range-for over a class with member `begin`/`end` selects them with no written
/// name.
#[allow(dead_code)]
fn rq_token_less_counted() {
    let s = case(
        "rq-token-less",
        &[(
            "a.cpp",
            "namespace legacy { struct R { int* begin() { return nullptr; } int* end() { return nullptr; } }; }\nint g() { int n = 0; for (int i : legacy::R{}) n += i; return n; }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert!(s.counters["m4.rq.token_less"] >= 2, "{:?}\n{d}", s.counters);
    assert!(!s.rows.iter().any(|r| r.text == "begin" || r.text == "end"), "{d}");
}

/// FR4 sweep: class L by kind (§11.3) covers every template parameter, whose
/// semantic context is the template's own (a namespace), so the context walk
/// alone would not make it local: a non-type and a template template parameter
/// are L, as a type parameter is (`rq_row_class_local`).
#[allow(dead_code)]
fn rq_row_class_l_template_parameter_kinds() {
    let s = case(
        "rq-l-template-parms",
        &[(
            "a.cpp",
            "namespace legacy { template <class T> struct B {}; template <int N, template <class> class TT> inline int k() { return N + int(sizeof(TT<int>)); } inline int u() { return k<1, B>(); } }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    assert_eq!(s.row(1, "N").class, RowClass::L, "{d}");
    let tt: Vec<&RowView> = s.rows.iter().filter(|r| r.text == "TT").collect();
    assert!(!tt.is_empty() && tt.iter().all(|r| r.class == RowClass::L), "{d}");
}

/// FR4 sweep: H checks the units of a root opening (§11.2, §9 M1), not its
/// using-directives, `static_assert`s or empty declarations, which have no unit
/// of their own. A kept opening (its caller held by a read-only dependency's
/// declaration, as `c1`) holding them breaks no H, and the census accepts it. (A
/// using-declaration is a unit of its own, so beside a held caller it makes the
/// opening mixed and renamed whole on `main`; its shadow is skipped.)
#[allow(dead_code)]
fn rq_world_h_skips_non_units() {
    let s = one(
        "rq-h-non-units",
        &[
            (
                "dep/dep.h",
                "namespace legacy { extern \"C\" int cf(int); }\nnamespace other { inline int x() { return 1; } }\n",
            ),
            (
                "a.cpp",
                "#include \"dep/dep.h\"\nint cf(long) { return 2; }\nnamespace legacy { int g() { return cf(1); } using namespace other; static_assert(true); ; }\nint main() { return legacy::g(); }\n",
            ),
        ],
        Some("dep"),
        "",
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy::g()", 3), Side::S, "{d}");
    assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
    assert!(s.census.is_ok(), "{:?}\n{d}", s.census);
}

// ---------------------------------------------------------------------------
// WP-253 (195-Ka A2): P0 once per written name, at its anchor (RQ-14, §11.3).

/// The rows of a name, by text, on one line: `(proposal name, class, site)`.
fn name_rows(s: &Seen, line: u32, texts: &[&str]) -> Vec<(&'static str, RowClass, bool)> {
    texts
        .iter()
        .map(|t| {
            let r = s.row(line, t);
            (r.proposal.name(), r.class, r.site)
        })
        .collect()
}

/// RQ-14: a name anchored at a stayer keeps and one anchored at a mover spells,
/// although both are qualified by the same namespace, opened on both sides (a
/// kept opening and a renamed one); the `legacy` rows propose nothing. Inside the
/// moving opening an unqualified call of the stayer spells toward `S`, and a
/// rooted one keeps.
#[allow(dead_code)]
fn rq_name_anchor_stayer_keeps() {
    let s = one(
        "rq-name-stayer",
        &[(
            "a.cpp",
            "namespace legacy { inline int k() { return 0; } }\nnamespace legacy { inline int g() { return 1; } }\nint u() { return legacy::k() + legacy::g() + ::legacy::k(); }\nnamespace legacy { int w() { return k() + g() + legacy::k(); } }\n",
        )],
        None,
        "stay legacy::k()\n",
    );
    let d = dump(&s);
    assert!(s.h_violations.is_empty(), "{d}");
    assert_eq!(s.row(3, "legacy::k").proposal_text, "keep", "{d}");
    assert_eq!(s.row(3, "legacy::g").proposal_text, "spell_m legacy", "{d}");
    assert_eq!(s.row(3, "::legacy::k").proposal_text, "keep", "{d}");
    for r in s.rows.iter().filter(|r| r.text == "legacy" || r.text == "::legacy") {
        assert_eq!((r.proposal, r.site), (Proposal::Prefix, false), "{d}");
    }
    assert_eq!(s.row(4, "k").proposal_text, "spell_s legacy", "{d}");
    assert_eq!(s.row(4, "g").proposal_text, "keep", "{d}");
    assert_eq!(s.row(4, "legacy::k").proposal_text, "keep", "{d}");
}

/// RQ-14: the rows before the anchor are `Prefix` with no site, counted in
/// `m4.rq.p0.<c>.prefix`; one written name is one site and one `m4.rq.names`.
#[allow(dead_code)]
fn rq_name_prefix_rows_have_no_site() {
    let s = one(
        "rq-name-prefix",
        &[(
            "a.cpp",
            "namespace legacy { namespace a { namespace b { inline int f() { return 1; } } } }\nint u() { return legacy::a::b::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(
        name_rows(&s, 2, &["legacy", "legacy::a", "legacy::a::b", "legacy::a::b::f"]),
        [
            ("prefix", RowClass::N, false),
            ("prefix", RowClass::N, false),
            ("prefix", RowClass::N, false),
            ("spell_m", RowClass::N, true),
        ],
        "{d}"
    );
    assert_eq!(s.row(2, "legacy::a::b::f").proposal_text, "spell_m legacy::a::b", "{d}");
    for (k, v) in [
        ("m4.rq.rows", 4),
        ("m4.rq.names", 1),
        ("m4.rq.sites", 1),
        ("m4.rq.p0.n.prefix", 3),
        ("m4.rq.p0.n.spell_m", 1),
        ("m4.rq.names_namespace", 3),
    ] {
        assert_eq!(s.counters[k], v, "{k}: {d}");
    }
    assert_eq!(s.sites.len(), 1, "{d}");
}

/// RQ-14 (design 195-Ka §3.1, proof `ns2`): a namespace alias is a declaration
/// with a placement, so it is an anchor. `legacy::L::y()` with `namespace L = x;`
/// inside `legacy`, all moving: the anchor is `L` (π `M`), spelled
/// `spell_m legacy` (clang accepts `acme::L::y()`), and `y` after it is a `Tail`.
/// The alias declaration's target `x` is a name with no anchor (`Prefix`, class
/// D). `m4.rq.names_namespace` counts the rows that find a namespace, not an
/// alias (WP-248 re-check e, E7).
#[allow(dead_code)]
fn rq_name_anchor_alias() {
    let s = one(
        "rq-name-alias",
        &[(
            "a.cpp",
            "namespace legacy { namespace x { inline int y() { return 1; } } namespace L = x; }\nint main() { return legacy::L::y() == 1 ? 0 : 1; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(
        name_rows(&s, 2, &["legacy", "legacy::L", "legacy::L::y"]),
        [
            ("prefix", RowClass::N, false),
            ("spell_m", RowClass::N, true),
            ("tail", RowClass::N, false)
        ],
        "{d}"
    );
    assert_eq!(s.row(2, "legacy::L").proposal_text, "spell_m legacy", "{d}");
    assert_eq!(s.row(1, "x").proposal, Proposal::Prefix, "{d}");
    assert_eq!(s.row(1, "x").class, RowClass::D, "{d}");
    // `x` (the alias target) and the call's `legacy`.
    assert_eq!(s.counters["m4.rq.names_namespace"], 2, "{d}");
}

/// RQ-14 under nested namespaces opened on both sides: `legacy::a` has a kept
/// opening (`ka` stays) and a renamed one (`ga` moves); every namespace row is a
/// `Prefix`, and each name takes its anchor's side and holding namespace (an
/// inline namespace's member is spelled through it). A nested namespace
/// definition (`namespace legacy::c::d {`) writes no rows.
#[allow(dead_code)]
fn rq_name_anchor_nested_namespaces() {
    let s = one(
        "rq-name-nested",
        &[(
            "a.cpp",
            "namespace legacy::a { inline int ka() { return 0; } }\nnamespace legacy::a { inline int ga() { return 1; } }\nnamespace legacy { inline namespace v1 { inline int iv() { return 3; } } }\nnamespace legacy::c::d { inline int f() { return 4; } }\nint u() { return legacy::a::ka() + legacy::a::ga() + legacy::iv() + legacy::v1::iv() + legacy::c::d::f(); }\nnamespace legacy { int w() { return a::ka() + a::ga(); } }\n",
        )],
        None,
        "stay legacy::a::ka()\n",
    );
    let d = dump(&s);
    assert!(s.h_violations.is_empty(), "{d}");
    assert!(s.rows.iter().all(|r| r.line == 5 || r.line == 6), "{d}");
    for r in &s.rows {
        let ns = matches!(
            r.text.as_str(),
            "legacy" | "legacy::a" | "legacy::v1" | "legacy::c" | "legacy::c::d" | "a"
        );
        assert_eq!(r.proposal == Proposal::Prefix, ns, "{r:?}\n{d}");
        assert_eq!(r.site, !ns, "{r:?}\n{d}");
    }
    for (line, text, want) in [
        (5, "legacy::a::ka", "keep"),
        (5, "legacy::a::ga", "spell_m legacy::a"),
        (5, "legacy::iv", "spell_m legacy::v1"),
        (5, "legacy::v1::iv", "spell_m legacy::v1"),
        (5, "legacy::c::d::f", "spell_m legacy::c::d"),
        (6, "a::ka", "spell_s legacy::a"),
        (6, "a::ga", "keep"),
    ] {
        assert_eq!(s.row(line, text).proposal_text, want, "{text}: {d}");
    }
}

/// RQ-14: in `legacy::C::type` the anchor is `C`; the rows after it (members of
/// the class, class L, or an unscoped enumerator, class N) are `Tail`s and do not
/// decide the name's class, which is the anchor's (N, with a site).
#[allow(dead_code)]
fn rq_name_anchor_class_then_member() {
    let s = one(
        "rq-name-member",
        &[(
            "a.cpp",
            "namespace legacy { enum E { A }; enum class F { B }; struct C { using type = int; static int sf() { return 1; } }; }\nint u() { legacy::C::type t = 0; return legacy::E::A + int(legacy::F::B) + legacy::C::sf() + t; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let anchor = ("spell_m", RowClass::N, true);
    let prefix = ("prefix", RowClass::N, false);
    for (texts, tail) in [
        (["legacy", "legacy::C", "legacy::C::type"], ("tail", RowClass::L, false)),
        (["legacy", "legacy::C", "legacy::C::sf"], ("tail", RowClass::L, false)),
        (["legacy", "legacy::E", "legacy::E::A"], ("tail", RowClass::N, false)),
        (["legacy", "legacy::F", "legacy::F::B"], ("tail", RowClass::L, false)),
    ] {
        let got: Vec<_> = texts
            .iter()
            .map(|t| {
                let rs: Vec<&RowView> =
                    s.rows.iter().filter(|r| r.line == 2 && r.text == *t).collect();
                let r = rs[0];
                assert!(rs.iter().all(|x| (x.proposal, x.class) == (r.proposal, r.class)), "{d}");
                (r.proposal.name(), r.class, r.site)
            })
            .collect();
        assert_eq!(got, [prefix, anchor, tail], "{texts:?}: {d}");
    }
}

/// RQ-14 (§3.1): a name whose terminal is a declarator-id is class D, its site at
/// the anchor: `int legacy::C::f() {}` (anchor `C`, `f` a `Tail`) and
/// `int legacy::v = 1;` (anchor `v`).
#[allow(dead_code)]
fn rq_name_anchor_declarator_is_d() {
    let s = one(
        "rq-name-declarator",
        &[(
            "a.cpp",
            "namespace legacy { struct C { int f(); }; extern int v; }\nint legacy::C::f() { return 1; }\nint legacy::v = 1;\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    assert_eq!(
        name_rows(&s, 2, &["legacy", "legacy::C", "legacy::C::f"]),
        [
            ("prefix", RowClass::N, false),
            ("spell_m", RowClass::D, true),
            ("tail", RowClass::L, false)
        ],
        "{d}"
    );
    assert_eq!(
        name_rows(&s, 3, &["legacy", "legacy::v"]),
        [("prefix", RowClass::N, false), ("spell_m", RowClass::D, true)],
        "{d}"
    );
}

/// RQ-14: a template argument is a written name of its own, with its own anchor
/// and site: `legacy::Box<legacy::V>::f()` is two names, and so is the
/// out-of-line member definition's `legacy::Box<T>::f`.
#[allow(dead_code)]
fn rq_name_template_argument_is_its_own_name() {
    let s = one(
        "rq-name-targ",
        &[(
            "a.cpp",
            "namespace legacy { struct V {}; template <class T> struct Box { static int f(); }; }\ntemplate <class T> int legacy::Box<T>::f() { return 1; }\nint u() { return legacy::Box<legacy::V>::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let on3: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3).collect();
    let anchors: Vec<&&RowView> = on3.iter().filter(|r| r.site).collect();
    assert_eq!(anchors.len(), 2, "{d}");
    assert!(anchors.iter().all(|r| r.proposal_text == "spell_m legacy"), "{d}");
    assert_eq!(on3.iter().filter(|r| r.proposal == Proposal::Prefix).count(), 2, "{d}");
    assert_eq!(on3.iter().filter(|r| r.proposal == Proposal::Tail).count(), 1, "{d}");
    let mut spans: Vec<(u32, u32)> = s.sites.iter().map(|x| (x.lo, x.hi)).collect();
    spans.sort_unstable();
    assert!(spans.windows(2).all(|w| w[0].1 <= w[1].0), "sites overlap: {spans:?}\n{d}");
    let decl: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 2 && r.site).collect();
    assert_eq!(decl.len(), 1, "{d}");
    assert_eq!(decl[0].class, RowClass::D, "{d}");
}

/// RQ-14: a name that ends in a namespace (a using-directive's or an alias's
/// target) has no anchor: every row is a `Prefix`, the terminal is class D
/// (decided by the fold), and there is no site.
#[allow(dead_code)]
fn rq_name_terminal_namespace_is_d() {
    let s = one(
        "rq-name-terminal-ns",
        &[(
            "a.cpp",
            "namespace legacy { namespace a { inline int f() { return 1; } } }\nusing namespace legacy::a;\nnamespace Q = legacy::a;\nnamespace legacy { using namespace a; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    for (line, texts, role) in [
        (2, &["legacy", "legacy::a"][..], "using-directive"),
        (3, &["legacy", "legacy::a"][..], "ns-alias"),
        (4, &["a"][..], "using-directive"),
    ] {
        let rows = name_rows(&s, line, texts);
        assert!(rows.iter().all(|&(p, _, site)| p == "prefix" && !site), "{d}");
        let t = s.row(line, texts[texts.len() - 1]);
        assert_eq!((t.role, t.class), (role, RowClass::D), "{d}");
    }
    assert!(s.sites.is_empty(), "{d}");
    assert_eq!(s.counters["m4.rq.names"], 3, "{d}");
}

/// RQ-14: an anchor with nothing found gives `None` for its name; nothing is
/// guessed from a namespace. `decltype(t)::v` in a template (the leader follows
/// a specifier, so the anchor is the row itself, dependent) is `None` with a
/// site; in `legacy::C<T>::g` the anchor `C` resolved and the dependent `g` after
/// it is a `Tail`.
#[allow(dead_code)]
fn rq_name_anchor_none() {
    let s = one(
        "rq-name-none",
        &[(
            "a.cpp",
            "namespace legacy { template <class T> struct C { static int g() { return 1; } }; }\ntemplate <class T> int h(T t) { return decltype(t)::v + legacy::C<T>::g(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let v = s.row(2, "decltype(t)::v");
    assert!(v.facts.contains("found=- entity=-"), "{d}");
    assert_eq!((v.proposal, v.class, v.site), (Proposal::None, RowClass::N, true), "{d}");
    assert_eq!(s.row(2, "legacy::C").proposal_text, "spell_m legacy", "{d}");
    assert_eq!(s.row(2, "legacy::C<T>::g").proposal, Proposal::Tail, "{d}");
}

/// RQ-14: an anchor whose found declarations are on two sides is `Split` for the
/// whole name: a dependent qualified call whose definition set holds a stayer
/// (`f(int)`, kept opening) and a mover (`f(long)`).
#[allow(dead_code)]
fn rq_name_anchor_split() {
    let s = one(
        "rq-name-split",
        &[(
            "a.cpp",
            "namespace legacy { inline int f(int) { return 0; } }\nnamespace legacy { inline int f(long) { return 1; } }\ntemplate <class T> int h(T t) { return legacy::f(t); }\nint u() { return h(1); }\n",
        )],
        None,
        "stay legacy::f(int)\n",
    );
    let d = dump(&s);
    assert!(s.h_violations.is_empty(), "{d}");
    assert_eq!(
        name_rows(&s, 3, &["legacy", "legacy::f"]),
        [("prefix", RowClass::N, false), ("split", RowClass::N, true)],
        "{d}"
    );
}

/// RQ-14: contests compare (outcome, side, namespace path), never a `DeclId`. In
/// two include orders the namespace `legacy::a` holding the anchors is a
/// different declaration of each unit (its first opening differs), and the
/// proposals agree: nothing is contested.
#[allow(dead_code)]
fn rq_contest_compares_path_and_side() {
    let files = [
        ("x.h", "#pragma once\nnamespace legacy::a { inline int x() { return 0; } }\n"),
        ("y.h", "#pragma once\nnamespace legacy::a { inline int y() { return 1; } }\n"),
        ("s.h", "#pragma once\ninline int u() { return legacy::a::x() + legacy::a::y(); }\n"),
        (
            "a.cpp",
            "#include \"x.h\"\n#include \"y.h\"\n#include \"s.h\"\nint a() { return u(); }\n",
        ),
        (
            "b.cpp",
            "#include \"y.h\"\n#include \"x.h\"\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen = many("rq-contest-path", &files, None, "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert_eq!(s.row(2, "legacy::a::x").proposal_text, "spell_m legacy::a", "{d}");
        assert_eq!(s.row(2, "legacy::a::y").proposal_text, "spell_m legacy::a", "{d}");
    }
    let t = tally(&seen);
    assert_eq!((t.shared(), t.contested()), (2, 0), "{t:?}\n{d}");
}

/// `m4.rq.contested_side` (design 195-Ka §3.3): one C-linkage entity declared on
/// two sides (`::cf`, `Out`; `legacy::cf` in a read-only dependency, `S`); a
/// shared header's unqualified `cf(1)` finds the first in one observer (keep) and
/// the second, through a using-directive, in the other (`spell_s legacy`). The
/// contest is the same entity on two sides, not two overload sets.
#[allow(dead_code)]
fn rq_contest_c_linkage_is_contested_side() {
    let files = [
        ("c.h", "#pragma once\nextern \"C\" int cf(int);\n"),
        ("dep/d.h", "#pragma once\nnamespace legacy { extern \"C\" int cf(int); }\n"),
        ("s.h", "#pragma once\ninline int u() { return cf(1); }\n"),
        ("a.cpp", "#include \"c.h\"\n#include \"s.h\"\nint a() { return u(); }\n"),
        (
            "b.cpp",
            "#include \"dep/d.h\"\nusing namespace legacy;\n#include \"s.h\"\nint b() { return u(); }\n",
        ),
    ];
    let seen = many("rq-contest-side", &files, Some("dep"), "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    let t = tally(&seen);
    assert_eq!(seen[0].row(2, "cf").proposal_text, "keep", "{d}");
    assert_eq!(seen[1].row(2, "cf").proposal_text, "spell_s legacy", "{d}");
    assert_eq!(
        (t.contested(), t.contested_h(), t.contested_side(), t.contested_split()),
        (1, 0, 1, 0),
        "{t:?}\n{d}"
    );
}

/// `m4.rq.x.body_sites` and `m4.rq.x.body_pins` (design 195-Ka §4): an owned
/// macro whose replacement list spells a whole name with P0 `Spell` is one body
/// site however many observers expand it. Its pins are the movers among the
/// found declarations' units, and the holder's unit only when the name is not
/// rooted: `::legacy::f()` in the mover `h` pins `f` only, not `h`; `a::g()` (not
/// rooted: `legacy::a` is below the root) in the stayer `k` pins `g`, and not
/// `k`, which is no mover. A body whose name keeps (`f()` in the mover `h`) is no
/// site, nor is a name spelled in a macro argument (`ID(::legacy::f())`: X,
/// `Spell`, tier 1). (An unqualified body name between a stayer and a mover is
/// held by the plan, WP-234, so it keeps.)
#[allow(dead_code)]
fn rq_x_body_site_counters() {
    let files = [
        (
            "own.h",
            "#pragma once\nnamespace legacy { inline int f() { return 1; } namespace a { inline int g() { return 2; } } }\n#define CALLF() ::legacy::f()\n#define CALLG() a::g()\n#define CALLFR() f()\n#define ID(x) x\n",
        ),
        (
            "a.cpp",
            "#include \"own.h\"\nnamespace legacy { inline int k() { return CALLG(); } }\nnamespace legacy { int h() { return CALLF() + CALLFR(); } }\nint z() { return ID(::legacy::f()); }\n",
        ),
        ("b.cpp", "#include \"own.h\"\nint hb() { return CALLF(); }\n"),
    ];
    let seen = many("rq-x-body", &files, None, "stay legacy::k()\n", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
        for r in s.rows.iter().filter(|r| r.text == "<macro>") {
            assert_eq!(r.class, RowClass::X, "{d}");
            assert!(!r.site, "{d}");
        }
    }
    assert_eq!(seen[0].body_sites.len(), 2, "{:?}\n{d}", seen[0].body_sites);
    assert_eq!(seen[1].body_sites.len(), 1, "{:?}\n{d}", seen[1].body_sites);
    let t = tally(&seen);
    assert_eq!((t.body_sites(), t.body_pins()), (2, 2), "{t:?}\n{d}");
    let pins: Vec<usize> = seen[0].body_sites.iter().map(|b| b.pins.len()).collect();
    assert_eq!(pins, [1, 1], "{:?}\n{d}", seen[0].body_sites);
    assert_ne!(seen[0].body_sites[0].pins, seen[0].body_sites[1].pins, "{d}");
}

/// RQ-2, RQ-14: a written name is one chain; a row qualifying two rows is a fork,
/// and the survey stops on it rather than pick one. Kiln records the dependent
/// pseudo-destructor `p->legacy::V::~V()` so (`V` and `~V` each qualified by
/// `legacy`; the non-dependent form is one chain); WP-253 handback, Kiln request.
#[allow(dead_code)]
fn rq_name_fork_is_unclassified() {
    let s = one(
        "rq-name-fork",
        &[(
            "a.cpp",
            "namespace legacy { struct V { ~V() {} }; }\nvoid k(legacy::V* p) { p->legacy::V::~V(); }\ntemplate <class T> void m(T* p) { p->legacy::V::~V(); }\n",
        )],
        None,
        "",
    );
    let e = s.survey_error.as_deref().unwrap_or("");
    assert!(e.contains("unclassified row (RQ-2): the qualifier chain forks"), "{e}");
}

/// WP-248 re-check e N1: the "L by role" rule for `designator` (§11.3 L): a
/// designator in a template over a dependent type has no record (`found=-
/// entity=-`) and is L by its role, not `Unclassified`; a non-dependent one is L
/// by its field's context, and so is a label.
#[allow(dead_code)]
fn rq_row_class_l_dependent_designator() {
    let s = one(
        "rq-l-designator",
        &[(
            "a.cpp",
            "namespace legacy { struct A { int a; int b; }; }\ntemplate <class T> T mk() { return T{.a = 1, .b = 2}; }\nlegacy::A x = mk<legacy::A>();\nint g() { legacy::A y{.a = 3}; lbl: if (y.a) goto lbl; return y.a; }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let dep: Vec<&RowView> = s
        .rows
        .iter()
        .filter(|r| r.role == "designator" && r.facts.starts_with("dep=true"))
        .collect();
    assert_eq!(dep.len(), 2, "{d}");
    for r in s.rows.iter().filter(|r| r.role == "designator" || r.role == "label") {
        assert_eq!(r.class, RowClass::L, "{r:?}\n{d}");
    }
    assert!(s.rows.iter().any(|r| r.role == "label"), "{d}");
}

/// WP-248 re-check e N3 (§11.3 X, RQ-14): a macro invocation in the middle of a
/// qualifier (`#define NS a`, `legacy::NS::f()`): both ends of the written name
/// are file text, but the component `NS` is spelled by a macro, so the name is
/// X with no site (an edit over the name would overwrite the invocation).
/// Variant: `legacy::C::MEM()` with `#define MEM sf` is not at one tier (R12):
/// X, although its anchor `C` is plain text. Control: `legacy::a::f()` is N
/// with a site.
#[allow(dead_code)]
fn rq_row_class_x_macro_mid_qualifier() {
    let s = one(
        "rq-x-mid-macro",
        &[(
            "a.cpp",
            "#define NS a\n#define MEM sf\nnamespace legacy { namespace a { inline int f() { return 1; } } struct C { static int sf() { return 2; } }; }\nint u() { return legacy::NS::f() + legacy::C::MEM(); }\nint w() { return legacy::a::f(); }\n",
        )],
        None,
        "",
    );
    let d = dump(&s);
    let f = s.row(4, "legacy::NS::f");
    assert_eq!((f.class, f.site), (RowClass::X, false), "{d}");
    let c = s.row(4, "legacy::C");
    assert_eq!((c.class, c.site), (RowClass::X, false), "{d}");
    assert!(s.rows.iter().filter(|r| r.line == 4).all(|r| !r.site), "{d}");
    let c = s.row(5, "legacy::a::f");
    assert_eq!((c.class, c.site), (RowClass::N, true), "{d}");
    assert_eq!(s.sites.len(), 1, "{d}");
}

/// WP-248 re-check e N2 (E12): H skips implicit and invalid members
/// (`is_synthetic_or_invalid`, §11.2). A class template argument deduction in a
/// root renamed whole (π `M`) whose `Box` stays (σ `S`): one violation, `Box`'s.
/// A namespace-scope anonymous union puts implicit members in the namespace:
/// its variable and an `IndirectField` per member, whose unit is the union's
/// (`namespace_scope_unit`). With the union staying (`stay legacy::au`) in a
/// root renamed whole, each of them would break H again for the same unit: one
/// violation, not four (the mutant E12 gives four).
#[allow(dead_code)]
fn rq_world_h_skips_implicit_members() {
    let u = one(
        "rq-h-implicit-union",
        &[(
            "a.cpp",
            "namespace legacy { static union { int au; float bu; }; inline int m() { return 1; } }\nint u() { return legacy::au + legacy::m(); }\n",
        )],
        None,
        "stay legacy::au\n",
    );
    assert_eq!(u.h_violations, ["legacy::(anonymous union)"], "{}", dump(&u));
    assert_eq!(u.counters["m4.rq.h_violation"], 1);
    let s = one(
        "rq-h-implicit",
        &[(
            "a.cpp",
            "namespace legacy {\ntemplate <class T> struct Box { Box(T) {} T v{}; };\nint m() { return 2; }\n}\nint u() { legacy::Box b{1}; return b.v; }\n",
        )],
        None,
        "stay legacy::Box\n",
    );
    assert_eq!(s.h_violations, ["legacy::Box"], "{}", dump(&s));
    assert_eq!(s.counters["m4.rq.h_violation"], 1);
}

/// The inv-A1 reproductions (WP-253 item 6) fold `Unwired`, as production does
/// until K6a: a `Mixed` root refuses `stay_not_honoured`, so the round has
/// refusals. Every other K1 case folds `Wired` (`Case.wraps`).
fn unwired(name: &str, files: &[(&str, &str)], mains: &[&str]) -> Vec<Seen> {
    run(&Case {
        name,
        files,
        readonly: None,
        policy: "",
        mains,
        patch_a: None,
        from: "legacy",
        rebuilt: None,
        plants: &[],
        wraps: Wraps::Unwired,
    })
}

/// WP-253 ruling 3 (§11.3 `found_refused`): a found declaration under a refused
/// NESTED opening is `found_refused`, as one under a refused root is. `inner.h`
/// (`namespace sub`) is read inside `r.h`'s root in `a.cpp` and `b.cpp` and at
/// file scope in `c.cpp`: one text nested two ways, so the plan refuses the
/// nested opening (`include_split`) while `r.h`'s root is renamed. `W` is
/// forward-declared there and defined in `m.h`'s renamed root; `u.h`'s
/// `legacy::sub::W` finds the forward declaration in `a.cpp` (r.h first) and the
/// definition in `b.cpp`. π is the root's (§11.2), `M` on both sides, so both
/// observers spell and the site is not contested: a refused nested opening inside
/// a renamed root cannot make a contest whose other side is `M`, and one whose
/// other side is `S` needs a stayer in the nested opening, which refuses the root
/// (`rq_refused_nested_stayer_refuses_root`). The label and the flag are the
/// observable: `refused_nested` 1, `refused_roots` 0, `found_refused` in `a.cpp`
/// only.
#[allow(dead_code)]
fn rq_found_refused_nested_opening() {
    let files = [
        ("inner.h", "namespace sub {\nclass W;\nclass K {};\n}\n"),
        ("r.h", "#pragma once\nnamespace legacy {\nclass R {};\n#include \"inner.h\"\n}\n"),
        ("m.h", "#pragma once\nnamespace legacy {\nnamespace sub {\nclass W {};\n}\n}\n"),
        ("u.h", "#pragma once\nvoid use(legacy::sub::W &w);\n"),
        (
            "a.cpp",
            "#include \"r.h\"\n#include \"m.h\"\n#include \"u.h\"\nvoid use(legacy::sub::W &) {}\n",
        ),
        ("b.cpp", "#include \"m.h\"\n#include \"r.h\"\n#include \"u.h\"\nlegacy::R rr;\n"),
        ("c.cpp", "#include \"inner.h\"\nsub::K kk;\n"),
    ];
    let seen = many("rq-refused-nested", &files, None, "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    let at = |s: &Seen| -> (String, bool) {
        let v: Vec<_> = s.sites.iter().filter(|x| x.path.ends_with(b"/u.h")).collect();
        assert_eq!(v.len(), 1, "{d}");
        (v[0].proposal.clone(), v[0].found_refused)
    };
    assert_eq!(at(&seen[0]), ("spell_m legacy::sub".to_owned(), true), "{d}");
    assert_eq!(at(&seen[1]), ("spell_m legacy::sub".to_owned(), false), "{d}");
    for s in &seen[..2] {
        assert!(s.refused, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_nested"], 1, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_roots"], 0, "{d}");
        assert_eq!(s.refused_nested.len(), 1, "{d}");
        assert!(s.refused_nested[0].path.ends_with(b"/inner.h"), "{d}");
    }
    assert!(!seen[2].refused, "{d}");
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    for (k, v) in [
        ("m4.rq.contested", 0),
        ("m4.rq.contested_refused", 0),
        ("m4.rq.contested_side", 0),
        ("m4.rq.round.refused_tus", 2),
        ("m4.rq.round.refused_nested", 1),
        ("m4.rq.round.refused_roots", 0),
    ] {
        assert_eq!(c[k], v, "{k}: {c:?}\n{d}");
    }
}

/// WP-253 ruling 3, the other side: an entity that stays (`only`, declared only)
/// declared in the nested opening of the shape above and in a kept root. The
/// stayer in the refused nested opening is not covered, so rule H-F refuses
/// `r.h`'s root `stay_not_honoured`; the plan then plans no nested refusal
/// inside it (SF-B2). The round's refusal is the root's, not the nested
/// opening's: `refused_roots` 1, `refused_nested` 0, and the shared site keeps in
/// both observers (no contest).
#[allow(dead_code)]
fn rq_refused_nested_stayer_refuses_root() {
    let files = [
        ("inner.h", "namespace sub {\nvoid only();\nclass K {};\n}\n"),
        ("r.h", "#pragma once\nnamespace legacy {\nclass R {};\n#include \"inner.h\"\n}\n"),
        ("k.h", "#pragma once\nnamespace legacy {\nnamespace sub {\nvoid only();\n}\n}\n"),
        ("u.h", "#pragma once\ninline void g() { legacy::sub::only(); }\n"),
        ("a.cpp", "#include \"r.h\"\n#include \"k.h\"\n#include \"u.h\"\n"),
        ("b.cpp", "#include \"k.h\"\n#include \"r.h\"\n#include \"u.h\"\nlegacy::R rr;\n"),
        ("c.cpp", "#include \"inner.h\"\nsub::K kk;\n"),
    ];
    let seen = many("rq-refused-nested-stayer", &files, None, "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    for s in &seen[..2] {
        assert!(s.refused, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_roots"], 1, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_nested"], 0, "{d}");
        assert!(s.refused_roots[0].path.ends_with(b"/r.h"), "{d}");
        let v: Vec<_> = s.sites.iter().filter(|x| x.path.ends_with(b"/u.h")).collect();
        assert_eq!(v.len(), 1, "{d}");
        assert_eq!(v[0].proposal, "keep", "{d}");
    }
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    for (k, v) in [
        ("m4.rq.contested", 0),
        ("m4.rq.round.refused_nested", 0),
        ("m4.rq.round.refused_roots", 1),
    ] {
        assert_eq!(c[k], v, "{k}: {c:?}\n{d}");
    }
}

/// WP-253 item 6, inv-A1 `repro/r` (§11.3 `contested_refused`; design 195-Ka
/// §3.3): `s.h`'s root is `Mixed` (`only` is declared only, so it stays) and
/// refused; `w.h`'s is renamed. `W` in `use(W &w)` finds the forward declaration
/// in the refused root in one observer (π `S`: keep) and the definition in the
/// renamed one in the other (π `M`: `spell_m`). One entity on two sides, but the
/// contest is the refused round's: `contested_refused`, not `contested_side`
/// (clang rejects the round-1 image read as a plan). The round is labelled: both
/// observers refuse, one root.
#[allow(dead_code)]
fn rq_contested_refused_round_redeclaration() {
    let files = [
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nclass W;\nvoid only();\nvoid use(W &w);\n} // namespace legacy\n",
        ),
        (
            "w.h",
            "#pragma once\nnamespace legacy {\nclass W {\npublic:\n  int x = 0;\n};\n} // namespace legacy\n",
        ),
        (
            "a.cpp",
            "#include \"w.h\"\n#include \"s.h\"\nnamespace legacy { void use(W &w) { w.x = 1; } }\n",
        ),
        (
            "b.cpp",
            "#include \"s.h\"\n#include \"w.h\"\nint g() { legacy::W w; legacy::use(w); return w.x; }\n",
        ),
    ];
    let seen = unwired("rq-contested-refused", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    let at = |s: &Seen| -> String {
        let r: Vec<&RowView> =
            s.rows.iter().filter(|r| r.file == "s.h" && r.line == 5 && r.text == "W").collect();
        assert_eq!(r.len(), 1, "{d}");
        r[0].proposal_text.clone()
    };
    assert_eq!(at(&seen[0]), "spell_m legacy", "{d}");
    assert_eq!(at(&seen[1]), "keep", "{d}");
    for s in &seen {
        assert!(s.refused, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_tus"], 1, "{d}");
        assert_eq!(s.counters["m4.rq.round.refused_roots"], 1, "{d}");
        // H is not checked at a refused root.
        assert!(s.h_violations.is_empty(), "{d}");
    }
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    for (k, v) in [
        ("m4.rq.contested", 1),
        ("m4.rq.contested_refused", 1),
        ("m4.rq.contested_h", 0),
        ("m4.rq.contested_side", 0),
        ("m4.rq.contested_split", 0),
        ("m4.rq.round.refused_tus", 2),
        ("m4.rq.round.refused_roots", 1),
    ] {
        assert_eq!(c[k], v, "{k}: {c:?}\n{d}");
    }
}

/// WP-253 item 6, inv-A1 `repro/n` (RQ-14; design 195-Ka §3.2): `s.h`'s root is
/// `Mixed` (refused), `m.h`'s is renamed, and the two observers include them in
/// opposite orders. Before RQ-14 the leader `legacy` of `legacy::W *pw();` took
/// π of the first opening and was contested on this round and on the
/// refusal-free one after it; now it is a `Prefix`, and the anchor `W` (renamed
/// root, π `M`) proposes `spell_m legacy` in both (clang accepts `acme::W` only).
#[allow(dead_code)]
fn rq_row_names_namespace_mixed_and_all_movers() {
    let files = [
        ("m.h", "#pragma once\nnamespace legacy {\nclass W {};\n} // namespace legacy\n"),
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nvoid only();\nclass K {};\n} // namespace legacy\n",
        ),
        ("u.h", "#pragma once\nlegacy::W *pw();\n"),
        (
            "a.cpp",
            "#include \"s.h\"\n#include \"m.h\"\n#include \"u.h\"\nlegacy::W *pw() { return nullptr; }\n",
        ),
        ("b.cpp", "#include \"m.h\"\n#include \"s.h\"\n#include \"u.h\"\nlegacy::K k;\n"),
    ];
    let seen = unwired("rq-ns-mixed-movers", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    for s in &seen {
        assert!(s.refused, "{d}");
        let rows: Vec<&RowView> = s.rows.iter().filter(|r| r.file == "u.h").collect();
        assert_eq!(rows.len(), 2, "{d}");
        assert_eq!((rows[0].text.as_str(), rows[0].proposal), ("legacy", Proposal::Prefix), "{d}");
        assert_eq!(rows[1].proposal_text, "spell_m legacy", "{d}");
    }
    let t = tally(&seen);
    assert_eq!((t.shared(), t.contested()), (1, 0), "{t:?}\n{d}");
}

// ===========================================================================
// WP-253 review probes (zz_, not landed).

fn case_ro(name: &str, files: &[(&str, &str)], ro: Option<&str>, policy: &str, mains: &[&str], wraps: Wraps) -> Vec<Seen> {
    run(&Case { name, files, readonly: ro, policy, mains, patch_a: None, from: "legacy", rebuilt: None, plants: &[], wraps })
}

fn tc(t: &ContestTally) -> BTreeMap<String, u64> {
    t.counters().into_iter().map(|c| (c.name, c.value)).collect()
}

/// Q1 using-directive: `legacy::f(1)` finds `x::f(int)` through the owned
/// opening's `using namespace x;` (moves with it); the read-only dependency's
/// `legacy` opening nominates `y` (`y::f(long)`). After the move, `legacy::f(1)`
/// calls `y::f(long)` (clang 19: 1 -> 2). K1 must not propose `keep`.
#[test]
fn zz_udir_dep_silent_rebind() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace y { inline int f(long) { return 2; } }\nnamespace legacy { using namespace y; }\n"),
        ("own.h", "#pragma once\nnamespace x { inline int f(int) { return 1; } }\nnamespace legacy { using namespace x; inline int keepme() { return 0; } }\n"),
        ("a.cpp", "#include \"dep/d.h\"\n#include \"own.h\"\nint u() { return legacy::f(1); }\n"),
    ];
    let seen = case_ro("zz-udir-dep", &files, Some("dep"), "", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    let s = &seen[0];
    assert!(s.survey_error.is_none(), "{d}");
    assert_ne!(s.row(3, "legacy::f").proposal_text, "keep", "{d}");
}

/// Q1 using-directive without a dependency: `legacy::a::f()` finds `x::a::f`
/// through `namespace legacy { using namespace x; }` (moves). After the move
/// `legacy` names nothing: clang 19 rejects `legacy::a::f()`.
#[test]
fn zz_udir_no_dep_dangles() {
    let files = [(
        "a.cpp",
        "namespace x { namespace a { inline int f() { return 1; } } }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\nint u() { return legacy::a::f(); }\n",
    )];
    let seen = case_ro("zz-udir-nodep", &files, None, "", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    let s = &seen[0];
    assert!(s.survey_error.is_none(), "{d}");
    let site_rows: Vec<&RowView> = s.rows.iter().filter(|r| r.line == 3 && r.site).collect();
    assert!(site_rows.iter().any(|r| r.proposal_text != "keep"), "every site of `legacy::a::f` keeps: {d}");
}

/// Q1 decltype leader: `decltype(legacy::d)::g()`. The anchor is `g`, found in
/// the class of `d`; the only respelling needed is the inner `legacy::d`
/// (clang 19: `decltype(acme::d)::g()` compiles; `acme::g()` does not).
#[test]
fn zz_decltype_leader() {
    let files = [(
        "a.cpp",
        "namespace legacy { struct S { static int g() { return 1; } }; inline S d; }\nint u() { return decltype(legacy::d)::g(); }\n",
    )];
    let seen = case_ro("zz-decltype", &files, None, "", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    let s = &seen[0];
    let mut spans: Vec<(u32, u32, String)> = s.sites.iter().map(|x| (x.lo, x.hi, x.proposal.clone())).collect();
    spans.sort();
    eprintln!("sites {spans:?}");
    assert!(spans.windows(2).all(|w| w[0].1 <= w[1].0), "sites overlap: {spans:?}\n{d}");
    let g = s.row(2, "decltype(legacy::d)::g");
    assert!(!g.site, "{d}");
}

/// Q4 / ruling 3: a found declaration in a nested opening that sits in an
/// `extern "C++"` block inside a REFUSED root. `in_refused` must see the root
/// (spec: "any opening on the lexical chain ... up to its root").
#[test]
fn zz_refused_root_through_linkage_block() {
    let files = [
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nextern \"C++\" { namespace sub { class W; } }\nvoid only();\nvoid use(sub::W &w);\n} // namespace legacy\n",
        ),
        (
            "w.h",
            "#pragma once\nnamespace legacy {\nnamespace sub {\nclass W {\npublic:\n  int x = 0;\n};\n}\n} // namespace legacy\n",
        ),
        ("a.cpp", "#include \"w.h\"\n#include \"s.h\"\nnamespace legacy { void use(sub::W &w) { w.x = 1; } }\n"),
        ("b.cpp", "#include \"s.h\"\n#include \"w.h\"\nint g() { legacy::sub::W w; legacy::use(w); return w.x; }\n"),
    ];
    let seen = unwired("zz-refused-linkage", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    eprintln!("{d}");
    for s in &seen {
        eprintln!("refused={} roots={:?} nested={:?} err={:?}", s.refused, s.refused_roots, s.refused_nested, s.survey_error);
        for x in &s.sites { eprintln!("  site {}..{} {} refused={} found={:?}", x.lo, x.hi, x.proposal, x.found_refused, x.found); }
    }
    let c = tc(&tally(&seen));
    eprintln!("{c:?}");
    assert_eq!(c["m4.rq.contested"], c["m4.rq.contested_refused"], "{c:?}\n{d}");
    assert_eq!(c["m4.rq.contested_side"], 0, "{c:?}\n{d}");
}

/// Same shape without the linkage block (control: the author's repro/r with a
/// nested `sub`).
#[test]
fn zz_refused_root_nested_control() {
    let files = [
        (
            "s.h",
            "#pragma once\nnamespace legacy {\nnamespace sub { class W; }\nvoid only();\nvoid use(sub::W &w);\n} // namespace legacy\n",
        ),
        (
            "w.h",
            "#pragma once\nnamespace legacy {\nnamespace sub {\nclass W {\npublic:\n  int x = 0;\n};\n}\n} // namespace legacy\n",
        ),
        ("a.cpp", "#include \"w.h\"\n#include \"s.h\"\nnamespace legacy { void use(sub::W &w) { w.x = 1; } }\n"),
        ("b.cpp", "#include \"s.h\"\n#include \"w.h\"\nint g() { legacy::sub::W w; legacy::use(w); return w.x; }\n"),
    ];
    let seen = unwired("zz-refused-nested-ctl", &files, &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    eprintln!("{d}");
    let c = tc(&tally(&seen));
    eprintln!("{c:?}");
    assert_eq!(c["m4.rq.contested"], c["m4.rq.contested_refused"], "{c:?}\n{d}");
}

/// Q1 alias whose target namespace is opened on both sides: no one alias target
/// serves `NA::ka()` and `NA::ga()` after the move (clang 19).
#[test]
fn zz_alias_split_target() {
    let files = [(
        "a.cpp",
        "namespace legacy::a { inline int ka() { return 0; } }\nnamespace legacy::a { inline int ga() { return 1; } }\nnamespace NA = legacy::a;\nint u() { return NA::ka() + NA::ga(); }\n",
    )];
    let seen = case_ro("zz-alias-split", &files, None, "stay legacy::a::ka()\n", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
}

/// Q1 alias at the leader, in the middle and as the terminal.
#[test]
fn zz_alias_positions() {
    let files = [(
        "a.cpp",
        "namespace legacy { namespace x { inline int y() { return 1; } } namespace L = x; inline int f() { return 2; } }\nnamespace NA = legacy;\nnamespace Q = legacy::L;\nint u() { return NA::f() + legacy::L::y() + Q::y() + NA::L::y(); }\n",
    )];
    let seen = case_ro("zz-alias-pos", &files, None, "", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    assert!(seen[0].survey_error.is_none(), "{d}");
}

/// Q1 class named like a namespace in another scope; inline namespace; `::`.
#[test]
fn zz_class_like_ns_inline_global() {
    let files = [(
        "a.cpp",
        "namespace a { inline int f() { return 9; } }\nnamespace legacy { struct a { static int f() { return 1; } }; inline namespace v1 { inline int iv() { return 3; } } }\nnamespace legacy { int s() { return a::f() + ::a::f(); } }\nint u() { return legacy::a::f() + ::legacy::a::f() + legacy::v1::iv() + legacy::iv() + ::a::f(); }\n",
    )];
    let seen = case_ro("zz-class-like-ns", &files, None, "stay legacy::s()\n", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    let s = &seen[0];
    assert!(s.survey_error.is_none(), "{d}");
    // In the kept opening, `a::f` finds the moving class legacy::a: spell toward M.
    assert_eq!(s.row(3, "a").proposal_text, "spell_m legacy", "{d}");
    assert_eq!(s.row(3, "::a").proposal, Proposal::Prefix, "{d}");
}

/// Q1/Q2 dependent chains, token pasting, enums, and fork hunting.
#[test]
fn zz_chain_shapes() {
    let files = [(
        "a.cpp",
        "#define CAT(p, q) p##q\nnamespace legacy {\nstruct B { B(int) {} static int sb() { return 1; } };\nstruct C { struct Inner { static int g() { return 1; } }; int m; template <class U> struct X { using type = U; static int h() { return 2; } }; C() {} };\ntypedef C T;\nenum E { EA }; enum class F { FB };\ntemplate <class V> struct Box { Box(V) {} static int f() { return 1; } };\ntemplate <class V> Box(V) -> Box<V>;\ninline int f() { return 0; }\n}\nstruct D : legacy::B { using legacy::B::B; };\ntemplate <class Tp> int dep() { return Tp::template X<legacy::C>::h() + legacy::C::template X<Tp>::h(); }\ntemplate <class Tp> typename Tp::template X<int>::type dep2() { return 0; }\nint u() {\n  int legacy::C::*pm = &legacy::C::m; (void)pm;\n  legacy::C c = legacy::C();\n  legacy::Box b{1}; (void)b;\n  return legacy::C::Inner::g() + legacy::T::Inner::g() + legacy::EA + int(legacy::F::FB) + int(legacy::E::EA) + CAT(leg, acy)::f() + dep<legacy::C>() + dep2<legacy::C>() + D(1).sb();\n}\n",
    )];
    let seen = case_ro("zz-chains", &files, None, "", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    eprintln!("err={:?}", seen[0].survey_error);
    assert!(seen[0].survey_error.is_none(), "{d}");
}

/// Q4: a member-level `include_split` the census waives. Is the round labelled?
#[test]
fn zz_waived_refusal_label() {
    let files = [
        ("frag.h", "inline int fr() { return 1; }\n"),
        ("r.h", "#pragma once\nnamespace legacy {\n#include \"frag.h\"\ninline int r() { return 2; }\n}\n"),
        ("a.cpp", "#include \"r.h\"\nint ua() { return legacy::r(); }\n"),
        ("b.cpp", "#include \"frag.h\"\nint ub() { return fr(); }\n"),
    ];
    let seen = case_ro("zz-waived", &files, None, "", &["a.cpp", "b.cpp"], Wraps::Unwired);
    let d = dumps(&seen);
    eprintln!("{d}");
    for s in &seen {
        eprintln!("refused={} roots={:?} nested={:?} err={:?} counters={:?}", s.refused, s.refused_roots, s.refused_nested, s.survey_error, s.counters);
    }
}

/// Q4: a refused nested opening two deep (`sub::deep`), read inside the root
/// in two units and at file scope in a third.
#[test]
fn zz_refused_nested_two_deep() {
    let files = [
        ("inner.h", "namespace sub {\nnamespace deep {\nclass W;\nclass K {};\n}\n}\n"),
        ("r.h", "#pragma once\nnamespace legacy {\nclass R {};\n#include \"inner.h\"\n}\n"),
        ("m.h", "#pragma once\nnamespace legacy {\nnamespace sub {\nnamespace deep {\nclass W {};\n}\n}\n}\n"),
        ("u.h", "#pragma once\nvoid use(legacy::sub::deep::W &w);\n"),
        ("a.cpp", "#include \"r.h\"\n#include \"m.h\"\n#include \"u.h\"\nvoid use(legacy::sub::deep::W &) {}\n"),
        ("b.cpp", "#include \"m.h\"\n#include \"r.h\"\n#include \"u.h\"\nlegacy::R rr;\n"),
        ("c.cpp", "#include \"inner.h\"\nsub::deep::K kk;\n"),
    ];
    let seen = many("zz-refused-deep", &files, None, "", &["a.cpp", "b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    eprintln!("{d}");
    for s in &seen {
        eprintln!("refused={} roots={:?} nested={:?} err={:?}", s.refused, s.refused_roots, s.refused_nested, s.survey_error);
        for x in &s.sites { eprintln!("  site {}..{} {} refused={}", x.lo, x.hi, x.proposal, x.found_refused); }
    }
    let c = tc(&tally(&seen));
    eprintln!("{c:?}");
}

/// Q4: one owned macro body expanded in two owned headers of one unit and in a
/// second unit: one body site; its pins.
#[test]
fn zz_body_two_owned_files() {
    let files = [
        ("own.h", "#pragma once\nnamespace legacy { inline int f() { return 1; } inline int g() { return 2; } }\n#define CALLF() ::legacy::f()\n"),
        ("u1.h", "#pragma once\n#include \"own.h\"\ninline int u1() { return CALLF(); }\n"),
        ("u2.h", "#pragma once\n#include \"own.h\"\ninline int u2() { return CALLF(); }\n"),
        ("a.cpp", "#include \"u1.h\"\n#include \"u2.h\"\nint a() { return u1() + u2(); }\n"),
        ("b.cpp", "#include \"u2.h\"\nint b() { return u2(); }\n"),
    ];
    let seen = many("zz-body-two", &files, None, "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    eprintln!("{d}");
    for s in &seen { eprintln!("body {:?}", s.body_sites); }
    let t = tally(&seen);
    eprintln!("{:?}", tc(&t));
    assert_eq!(t.body_sites(), 1, "{d}");
    assert_eq!(t.body_pins(), 1, "{d}");
}

/// Q4 / ruling 4: a waived unplanned refusal leaves its root unclaimed (π S,
/// H unchecked), as a refused root is, but the round is labelled
/// refusal-free (`refused_tus` 0) and its contest is `contested_side`.
#[test]
fn zz_waived_root_contest_is_side() {
    fn member_macro_body(part: &mut FileBasisPart) {
        let b = &mut part.blocks[0];
        let lo = b.body_lo + 1;
        b.refusals = vec![BlockRefusal { lo, hi: lo + 1, kind: BlockRefusalKind::MacroBody, pins: Vec::new() }];
    }
    let files = [
        ("w.h", "#pragma once\nnamespace legacy {\nclass W {\npublic:\n  int x = 0;\n};\n}\n"),
        ("u.h", "#pragma once\nvoid use(legacy::W &w);\n"),
        ("a.cpp", "namespace legacy {\nclass W;\ninline int only() { return 1; }\n}\n#include \"w.h\"\n#include \"u.h\"\nvoid use(legacy::W &) {}\n"),
        ("b.cpp", "#include \"w.h\"\n#include \"u.h\"\nint g() { legacy::W w; use(w); return w.x; }\n"),
    ];
    let seen = run(&Case { name: "zz-waived-contest", files: &files, readonly: None, policy: "", mains: &["a.cpp", "b.cpp"], patch_a: Some(member_macro_body), from: "legacy", rebuilt: None, plants: &[], wraps: Wraps::Wired });
    let d = dumps(&seen);
    eprintln!("{d}");
    for s in &seen {
        eprintln!("refused={} waived={:?} err={:?}", s.refused, s.counters.get("m4.rq.unplanned_waived"), s.survey_error);
        for x in &s.sites { eprintln!("  site {}..{} {} refused={} found={:?}", x.lo, x.hi, x.proposal, x.found_refused, x.found); }
    }
    let c = tc(&tally(&seen));
    eprintln!("{c:?}");
}

/// Invariant: one side, two views (inline namespaces chosen per unit, the
/// libc++ ABI-namespace shape): a contest of no kind.
#[test]
fn zz_inline_ns_per_unit_contest() {
    let files = [
        ("lib.h", "#pragma once\nnamespace legacy {\n#ifdef USE_V2\ninline namespace v2 { inline int f() { return 2; } }\n#else\ninline namespace v1 { inline int f() { return 1; } }\n#endif\n}\n"),
        ("u.h", "#pragma once\ninline int u() { return legacy::f(); }\n"),
        ("a.cpp", "#include \"lib.h\"\n#include \"u.h\"\nint a() { return u(); }\n"),
        ("b.cpp", "#define USE_V2\n#include \"lib.h\"\n#include \"u.h\"\nint b() { return u(); }\n"),
    ];
    let seen = many("zz-inline-per-unit", &files, None, "", &["a.cpp", "b.cpp"]);
    let d = dumps(&seen);
    eprintln!("{d}");
    let c = tc(&tally(&seen));
    eprintln!("{c:?}");
    let resid = c["m4.rq.contested"] - c["m4.rq.contested_h"] - c["m4.rq.contested_split"] - c["m4.rq.contested_refused"];
    assert_eq!(resid, 0, "{c:?}\n{d}");
}

/// Q2: more fork hunting.
#[test]
fn zz_fork_hunt() {
    let files = [(
        "a.cpp",
        "namespace legacy {\nstruct C { struct Inner { static int g() { return 1; } }; template <class U> struct X { using type = U; template <class W> static int h2() { return 3; } }; operator int() const { return 4; } ~C() {} };\ntemplate <class V> struct Box { ~Box() {} };\nenum class F { FB };\ntemplate <class T> concept Con = true;\ntemplate <class T> struct Dep : T {};\n}\nstruct Fr { friend struct legacy::C::Inner; };\ntemplate <class Tp> requires legacy::Con<Tp> int k(Tp t) { return t.Tp::template X<int>::template h2<int>(); }\ntemplate <class Tp> int dd(legacy::Dep<Tp>* p) { return legacy::Dep<Tp>::Inner::g(); }\nvoid ds(legacy::Box<int>* p, legacy::C* c) { p->legacy::Box<int>::~Box(); c->legacy::C::~C(); }\ntemplate <class Tp> void dt(legacy::Box<Tp>* p) { p->legacy::template Box<Tp>::~Box(); }\nint u(legacy::C c) { using enum legacy::F; (void)FB; typename legacy::C::template X<int>::type z = 0; return z + c.legacy::C::operator int() + legacy::C::X<int>::h2<long>() + dd<legacy::C>(nullptr); }\n",
    )];
    let seen = case_ro("zz-fork-hunt", &files, None, "", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    eprintln!("err={:?}", seen[0].survey_error);
    assert!(seen[0].survey_error.is_none(), "{:?}\n{d}", seen[0].survey_error);
}

/// Mutant O1 (owned check on body sites removed) survives: a read-only macro
/// whose body spells `::legacy::f()` must not be a body site.
#[test]
fn zz_body_readonly_macro_is_no_site() {
    let files = [
        ("own.h", "#pragma once\nnamespace legacy { inline int f() { return 1; } }\n"),
        ("dep/m.h", "#pragma once\n#define CALLF() ::legacy::f()\n"),
        ("a.cpp", "#include \"own.h\"\n#include \"dep/m.h\"\nint a() { return CALLF(); }\n"),
    ];
    let seen = case_ro("zz-body-ro", &files, Some("dep"), "", &["a.cpp"], Wraps::Wired);
    let d = dumps(&seen);
    eprintln!("{d}");
    assert!(seen[0].survey_error.is_none(), "{d}");
    assert_eq!(seen[0].body_sites.len(), 0, "{:?}\n{d}", seen[0].body_sites);
}
