#![allow(dead_code, unused_imports, unused_variables, clippy::all)]
//! zz: WP-253 r3 re-check probes (review round 4). Harness copied from relocate_requalify.rs.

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
use slip_reduce::fold::{BlobStore, Derived, FileSource, FoldOptions, Wraps, fold};
use slip_refactor::relocate::blocks::{MigrateClaimBuilder, plan_blocks};
use slip_refactor::relocate::requalify::{
    BodySite, Cause, ContestTally, Proposal, RefusedRoot, RowClass, Side, World, census_unit,
    survey_unit,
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
    /// The cause of an `unseen` outcome (253r2 §2.6), by its counter name.
    unseen: Option<&'static str>,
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
                    Proposal::Keep
                    | Proposal::Reroot
                    | Proposal::Unseen
                    | Proposal::Split
                    | Proposal::ViewSplit
                    | Proposal::None
                    | Proposal::Prefix
                    | Proposal::Tail => String::new(),
                },
                facts: facts(unit, row.id),
                site: row.site.is_some(),
                unseen: row.unseen.map(Cause::name),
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
    // Each route's found declaration with where it is declared (Kiln's raw
    // visible declaration, §18.16.4: one of several redeclarations).
    let at = |d: slip_kiln::kiln::ast::ids::DeclId| {
        ast.decl_extents.get(d).map_or_else(String::new, |ext| {
            let (file, line) = line_of(unit, ext.name.lo);
            format!("@{file}:{line}")
        })
    };
    let routes: Vec<String> = wr
        .routes(id)
        .iter()
        .map(|rt| format!("{}{}", name(Some(rt.found)), at(rt.found)))
        .collect();
    let def: Vec<String> = wr
        .found_at_definition(id)
        .map(|set| set.decls.iter().map(|f| name(Some(f.found))).collect())
        .unwrap_or_default();
    let sel: String =
        wr.routes(id).iter().map(|rt| if wr.route_selected(id, rt) { '*' } else { '.' }).collect();
    format!(
        "dep={} routes={:?}{routes:?} sel={sel} def={def:?} found={} entity={} udir={}",
        r.flags & REF_DEPENDENT != 0,
        wr.route_state(id),
        name(r.found),
        name(r.entity),
        name(wr.using_directive(id).and_then(|d| ast.using_target(d)))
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
    let mut opts = FoldOptions::new(rule_from(&from), ownership.clone(), c.wraps, Derived::Unwired);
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

/// The extraction refusal of a one-observer case (its last file the main), or
/// `None` when the facts extract.
fn extract_error(name: &str, files: &[(&str, &str)], readonly: Option<&str>) -> Option<String> {
    let file_pairs: Vec<(&str, &[u8])> = files.iter().map(|&(k, v)| (k, v.as_bytes())).collect();
    let tree = Tree::new(&common::work_root(), name, &file_pairs).unwrap();
    let root = tree.root().to_string_lossy().into_owned();
    let own = Ownership {
        owned: vec![root.as_bytes().to_vec()],
        readonly: readonly.map(|d| vec![format!("{root}/{d}").into_bytes()]).unwrap_or_default(),
        rebuilt: Vec::new(),
    };
    let inc = format!("-I{root}");
    let obs = tree.observer(files[files.len() - 1].0, "c++20", &[&inc]);
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                extract_facts(unit, &rule_from("legacy"), &own, &sp).err()
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap()
        .1
        .flatten()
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
        t.add_waived(s.counters.get("m4.rq.unplanned_waived").copied().unwrap_or(0));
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
            "  {}:{} `{}` role={} class={:?} p0={}{} view={} {}",
            r.file,
            r.line,
            r.text,
            r.role,
            r.class,
            r.proposal_text,
            r.unseen.map_or_else(String::new, |c| format!(" ({c})")),
            r.view,
            r.facts
        );
    }
    out
}
// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// zz probes (review-253r2)

type Want = (u32, &'static str, &'static str);

/// Runs each case (one main file, the last), compares the wanted outcome text
/// (`!x`: anything but x; `unseen*`: unseen with any cause), prints every dump
/// and the π of each named declaration.
fn probe(cases: &[(&str, &[(&str, &str)], Option<&str>, &str, &[Want])]) {
    let mut bad = Vec::new();
    for &(name, files, ro, policy, wants) in cases {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(name, files, ro, policy)));
        let s = match r {
            Ok(s) => s,
            Err(e) => {
                let m = e.downcast_ref::<String>().cloned().unwrap_or_default();
                println!("== {name}: PANIC {m}");
                bad.push(format!("{name}: panic {m}"));
                continue;
            }
        };
        let d = dump(&s);
        let sides: Vec<String> = s
            .decls
            .iter()
            .filter(|d| d.line > 0)
            .map(|d| format!("{}@{}={:?}", d.name, d.line, d.side))
            .collect();
        println!(
            "== {name} hold_gap={:?} h={:?} err={:?} refused={}\n  sides: {}\n{d}{}",
            s.counters.get("m4.rq.hold_gap_udir"),
            s.h_violations,
            s.survey_error,
            s.refused,
            sides.join(" "),
            site_dump(&s)
        );
        for &(line, t, want) in wants {
            let found: Vec<&RowView> = s.rows.iter().filter(|r| r.line == line && r.text == t).collect();
            let got = found.first().map_or_else(
                || "<no row>".to_owned(),
                |r| match r.unseen {
                    Some(c) => format!("{} ({c})", r.proposal_text),
                    None => r.proposal_text.clone(),
                },
            );
            let ok = if let Some(w) = want.strip_prefix('!') {
                !got.starts_with(w) && got != "<no row>"
            } else if want == "unseen*" {
                got.starts_with("unseen")
            } else {
                got == want
            };
            println!("   [{}] {name}: line {line} `{t}` => {got} (want {want})", if ok { "ok" } else { "BAD" });
            if !ok {
                bad.push(format!("{name}: line {line} `{t}` => {got} (want {want})"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ---------------------------------------------------------------------------
// Q1: the re-check-1 reproductions (review-probes/253r1), rerun.

#[test]
fn zz_r3_rerun_r2_q1_r1_repros() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; struct T { int k = 1; }; }\nnamespace A2 { using namespace x; }\nnamespace legacy { using namespace A2; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }\nint main() { return legacy::g() + legacy::h(); }\n";
    let a2 = "namespace x { inline int v = 1; struct T { int k = 1; }; }\nnamespace A2 { using namespace x; }\nnamespace legacy { using namespace A2; inline int mv() { return 0; } }\nnamespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }\nint main() { return legacy::g() + legacy::h() + legacy::mv(); }\n";
    let a1 = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; }\nnamespace M2 = legacy::L;\nint u() { return M2::ga() + M2::gm(); }\n";
    let a1b = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; namespace L2 = ::legacy::L; }\nint u() { return legacy::L2::ga() + legacy::L2::gm(); }\n";
    probe(&[
        ("zz3r-g3", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "", &[(2, "v", "spell_out x"), (2, "T", "spell_out x")]),
        ("zz3r-g4", &[("a.cpp", a2)], None, "stay legacy::g\nstay legacy::h\n", &[(4, "v", "spell_out x"), (4, "T", "spell_out x")]),
        ("zz3r-a1", &[("a.cpp", a1)], None, "stay legacy::a::ga\n", &[(3, "legacy::L", "reroot"), (4, "M2::ga", "unseen (alias_dead)"), (4, "M2::gm", "unseen (alias_dead)")]),
        ("zz3r-a1b", &[("a.cpp", a1b)], None, "stay legacy::a::ga\n", &[(3, "legacy::L2::ga", "unseen (alias_dead)"), (3, "legacy::L2::gm", "unseen (alias_dead)")]),
    ]);
    // G1/G2 (calls): the extract refusal.
    let gdep = "#pragma once\nnamespace x { inline int f(int) { return 1; } }\nnamespace A2 { using namespace x; }\ninline int f(long) { return 2; }\nnamespace legacy { using namespace A2; }\n";
    let ga = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let ga2 = "namespace x { inline int f(int) { return 1; } }\nnamespace A2 { using namespace x; }\ninline int f(long) { return 2; }\nnamespace legacy { using namespace A2; inline int mv() { return 0; } }\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g() + legacy::mv(); }\n";
    println!("g1: {:?}", extract_error("zz3r-g1", &[("dep/d.h", gdep), ("a.cpp", ga)], Some("dep")));
    println!("g2: {:?}", extract_error("zz3r-g2", &[("a.cpp", ga2)], None));
}

/// SF-1 (`ck`) and its view twin: the identity of the kinds.
#[test]
fn zz_r3_rerun_r2_q1_ck_identity() {
    let files = [
        ("u.h", "#pragma once\nnamespace legacy { namespace a {} namespace b {} }\nusing namespace legacy::a;\nusing namespace legacy::b;\ninline int u() { return f(1); }\n"),
        ("fa.h", "#pragma once\nnamespace legacy::a { inline int f(int) { return 1; } }\n"),
        ("fb.h", "#pragma once\nnamespace legacy::b { inline int f(long) { return 2; } }\n"),
        ("m1.cpp", "#include \"fa.h\"\n#include \"u.h\"\nint m1() { return u(); }\n"),
        ("m2.cpp", "#include \"fb.h\"\n#include \"u.h\"\nint m2() { return u(); }\n"),
    ];
    let seen = many("zz3r-ck", &files, None, "", &["m1.cpp", "m2.cpp"]);
    println!("{}", dumps(&seen));
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    println!("{c:#?}");
    let kinds = c["m4.rq.contested_refused"] + c["m4.rq.contested_h"] + c["m4.rq.contested_unseen"] + c["m4.rq.contested_side"] + c["m4.rq.contested_split"] + c["m4.rq.contested_view"];
    assert_eq!(c["m4.rq.contested"], kinds, "identity");
    assert_eq!(c["m4.rq.contested"], 1);
}

// ---------------------------------------------------------------------------
// Q1: WA-1 chain variants (mine).

#[test]
fn zz_r3_rerun_r2_chains() {
    // C1: 3 hops, all read-only, outer link staying, holder moving.
    let c1d = "#pragma once\nnamespace x { inline int v = 1; struct T { int k = 1; }; }\nnamespace A2 { using namespace x; }\nnamespace A3 { using namespace A2; }\nnamespace legacy { using namespace A3; }\n";
    let c1a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }\nint main() { return legacy::g() + legacy::h(); }\n";
    // C2: outer hop moving (owned), middle hop under the root staying (read-only).
    let c2d = "#pragma once\nnamespace x { inline int v = 2; }\nnamespace legacy { namespace m { using namespace ::x; } }\n";
    let c2a = "#include \"dep/d.h\"\nnamespace legacy { using namespace m; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    // C2b: outer hop staying (read-only), middle hop moving.
    let c2bd = "#pragma once\nnamespace x { inline int v = 2; }\nnamespace legacy { namespace m { } using namespace m; }\n";
    let c2ba = "#include \"dep/d.h\"\nnamespace legacy { namespace m { using namespace ::x; } inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    // C2c: every hop moves, holder stays.
    let c2c = "namespace x { inline int v = 2; }\nnamespace legacy { namespace m { using namespace ::x; } using namespace m; inline int mv() { return 0; } }\nnamespace legacy { inline int g() { return v; } }\nint main() { return legacy::g() + legacy::mv(); }\n";
    // C3: through an inline namespace's directive (read-only), holder moving.
    let c3d = "#pragma once\nnamespace x { inline int v = 3; }\nnamespace legacy { inline namespace v1 { using namespace ::x; } }\n";
    let c3a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    // C3b: inline namespace, 2 hops, read-only.
    let c3bd = "#pragma once\nnamespace x { inline int v = 3; }\nnamespace A2 { using namespace x; }\nnamespace legacy { inline namespace v1 { using namespace ::A2; } }\n";
    // C4: block scope, both hops outside the root: control (keep).
    let c4d = "#pragma once\nnamespace x { inline int v = 4; }\nnamespace A2 { using namespace x; }\n";
    let c4a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { using namespace ::A2; return v; } }\nint main() { return legacy::g(); }\n";
    // C4b: block scope, rooted target, second hop under the root staying.
    let c4bd = "#pragma once\nnamespace x { inline int v = 4; }\nnamespace legacy { namespace A2 { using namespace ::x; } }\n";
    let c4ba = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { using namespace ::legacy::A2; return v; } }\nint main() { return legacy::g(); }\n";
    // C4c: block scope, relative target.
    let c4ca = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { using namespace A2; return v; } }\nint main() { return legacy::g(); }\n";
    // C5: one hop is an alias-named directive (read-only), outer staying.
    let c5d = "#pragma once\nnamespace x { inline int v = 5; }\nnamespace A2 { using namespace x; }\nnamespace legacy { namespace AL = ::A2; using namespace AL; }\n";
    let c5a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    // C5b: alias-named directive in the moving opening, alias staying (read-only).
    let c5bd = "#pragma once\nnamespace x { inline int v = 5; }\nnamespace A2 { using namespace x; }\nnamespace legacy { namespace AL = ::A2; }\n";
    let c5ba = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    // C6: 2 hops all moving with the holder: control (keep).
    let c6 = "namespace x { inline int v = 6; }\nnamespace A2 { using namespace x; }\nnamespace legacy { using namespace ::A2; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    probe(&[
        ("zz3r-c1", &[("dep/d.h", c1d), ("a.cpp", c1a)], Some("dep"), "", &[(2, "v", "spell_out x"), (2, "T", "spell_out x")]),
        ("zz3r-c2", &[("dep/d.h", c2d), ("a.cpp", c2a)], Some("dep"), "", &[(2, "v", "!keep")]),
        ("zz3r-c2b", &[("dep/d.h", c2bd), ("a.cpp", c2ba)], Some("dep"), "", &[(2, "v", "!keep")]),
        ("zz3r-c2c", &[("a.cpp", c2c)], None, "stay legacy::g\n", &[(3, "v", "!keep")]),
        ("zz3r-c3", &[("dep/d.h", c3d), ("a.cpp", c3a)], Some("dep"), "", &[(2, "v", "!keep")]),
        ("zz3r-c3b", &[("dep/d.h", c3bd), ("a.cpp", c3a)], Some("dep"), "", &[(2, "v", "!keep")]),
        ("zz3r-c4", &[("dep/d.h", c4d), ("a.cpp", c4a)], Some("dep"), "", &[(2, "v", "keep")]),
        ("zz3r-c4b", &[("dep/d.h", c4bd), ("a.cpp", c4ba)], Some("dep"), "", &[(2, "v", "!keep")]),
        ("zz3r-c4c", &[("dep/d.h", c4bd), ("a.cpp", c4ca)], Some("dep"), "", &[(2, "v", "!keep")]),
        ("zz3r-c5", &[("dep/d.h", c5d), ("a.cpp", c5a)], Some("dep"), "", &[(2, "v", "!keep")]),
        ("zz3r-c5b", &[("dep/d.h", c5bd), ("a.cpp", c5ba)], Some("dep"), "", &[]),
        ("zz3r-c6", &[("a.cpp", c6)], None, "", &[(3, "v", "keep")]),
    ]);
}

// ---------------------------------------------------------------------------
// Q2: WA hunt.

#[test]
fn zz_r3_rerun_r2_hunt() {
    // H1: the step `a` retains a namespace and an alias of it in an inline
    // namespace of the same scope; the views part once `a`'s opening moves.
    let h1 = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } inline namespace v1 { namespace a = ::legacy::a; } inline int h() { return a::gm(); } }\nint u() { return legacy::a::gm(); }\nint main() { return legacy::h() + u() + legacy::a::ga(); }\n";
    // H1b: the alias relative (`a = a`-like is illegal; use `::legacy::a` written
    // in a staying opening of v1).
    let h1b = "namespace legacy { namespace a { inline int ga() { return 0; } } inline namespace v1 { namespace a = ::legacy::a; } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } inline int h() { return a::gm(); } }\nint u() { return legacy::a::gm(); }\nint main() { return legacy::h() + u() + legacy::a::ga(); }\n";
    // H2: block-scope directive at M with a rooted target (Shift).
    let h2d = "#pragma once\nnamespace legacy { namespace det { inline int f(long) { return 2; } } }\n";
    let h2a = "#include \"dep/d.h\"\nnamespace legacy {\ninline int f(int) { return 1; }\ninline int g() { using namespace ::legacy::det; return f(1L); }\n}\nint main() { return legacy::g(); }\n";
    // H3: positions through a staying directive from a moving holder.
    let h3d = "#pragma once\nnamespace x { struct B {}; inline int v = 1; struct T {}; inline int ff(int) { return 0; } }\nnamespace legacy { using namespace ::x; }\n";
    let h3a = "#include \"dep/d.h\"\ntemplate <class> struct X {};\nnamespace legacy { struct D : B {}; inline X<T> xv; inline int h(int a = v) { return a; } }\nint main() { return legacy::h(); }\n";
    // H4: unqualified friend declarators redeclaring a staying declaration.
    let h4d = "#pragma once\nnamespace legacy { int ff(int); class K; }\n";
    let h4a = "#include \"dep/d.h\"\nnamespace legacy { struct C { friend int ff(int); friend class K; }; }\nint main() { return 0; }\n";
    // H5: a staying unnamed namespace's variable from a moving holder.
    let h5d = "#pragma once\nnamespace legacy { namespace { inline int uv = 1; } }\n";
    let h5a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return uv; } }\nint main() { return legacy::g(); }\n";
    // H6 (P1): an out-of-line definition at file scope is the latest visible
    // redeclaration: π Out, held by `legacy`.
    let h6 = "namespace legacy { int f(); }\nint legacy::f() { return 1; }\nint u() { return legacy::f(); }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return u() + legacy::g(); }\n";
    // H6b: the same with a variable.
    let h6b = "namespace legacy { extern int ev; }\nint legacy::ev = 3;\nint u() { return legacy::ev; }\nnamespace legacy { inline int g() { return ev; } }\nint main() { return u() + legacy::g(); }\n";
    // H7: unselected candidate (overload) through a staying directive.
    let h7d = "#pragma once\nnamespace legacy { namespace det { inline int f(long) { return 2; } } using namespace det; }\n";
    let h7a = "#include \"dep/d.h\"\nnamespace legacy { inline int f(int) { return 1; } inline int g() { return f(1) + f(1L); } }\nint main() { return legacy::g(); }\n";
    // H8: qualified through a written directive in a moving opening (exposure (b)
    // with cur S at the step).
    let h8 = "namespace legacy { namespace det { namespace a { inline int ka() { return 1; } } } }\nnamespace legacy { namespace q { using namespace ::legacy::det; } inline int mv() { return 0; } }\nint u() { return legacy::q::a::ka(); }\nint main() { return u() + legacy::mv(); }\n";
    // zz2-h4 is refused at extract (unit_unknown, kind 3), not a P0 row:
    let _ = (h4d, h4a);
    probe(&[
        ("zz3r-h1", &[("a.cpp", h1)], None, "stay legacy::a::ga\n", &[(2, "a::gm", "unseen (step_disagree)"), (3, "legacy::a::gm", "unseen*")]),
        ("zz3r-h1b", &[("a.cpp", h1b)], None, "stay legacy::a::ga\nstay legacy::a\n", &[]),
        ("zz3r-h2", &[("dep/d.h", h2d), ("a.cpp", h2a)], Some("dep"), "", &[(4, "f", "!keep")]),
        ("zz3r-h3", &[("dep/d.h", h3d), ("a.cpp", h3a)], Some("dep"), "", &[(3, "B", "spell_out x"), (3, "T", "spell_out x"), (3, "v", "spell_out x")]),
        ("zz3r-h5", &[("dep/d.h", h5d), ("a.cpp", h5a)], Some("dep"), "", &[(2, "uv", "!keep")]),
        ("zz3r-h6", &[("a.cpp", h6)], None, "", &[(3, "legacy::f", "reroot"), (4, "f", "keep")]),
        ("zz3r-h6b", &[("a.cpp", h6b)], None, "", &[(3, "legacy::ev", "reroot"), (4, "ev", "keep")]),
        ("zz3r-h7", &[("dep/d.h", h7d), ("a.cpp", h7a)], Some("dep"), "", &[]),
        ("zz3r-h8", &[("a.cpp", h8)], None, "stay legacy::det::a::ka\n", &[]),
    ]);
}

/// E: a directive's or alias's target that resolves outside the root is read
/// as `Out` without walking its own written name (`enters`), so a target that
/// is dead as written (a staying alias found from `M`) is trusted.
#[test]
fn zz_r3_rerun_r2_enters_outside_target() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; inline int f(int) { return 1; } }\nnamespace y { inline int v = 2; inline int f(int) { return 2; } }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; }\n";
    let e1 = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let e2 = "#include \"dep/d.h\"\nnamespace legacy { namespace B = AL; inline int g() { return B::v; } }\nint main() { return legacy::g(); }\n";
    let e3 = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    // E4: owned, every declaration in one file; the staying alias by policy.
    let e4 = "namespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; inline int keepme() { return 0; } }\nnamespace legacy { using namespace AL; inline int g() { return v; } }\nint main() { return legacy::g() + legacy::keepme(); }\n";
    // E5: staying holder; the alias's target walks a moving namespace.
    let e5 = "namespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace w { namespace AL = ::y; }\nnamespace legacy { namespace w { namespace AL = ::x; } }\nnamespace legacy { using namespace w::AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    probe(&[
        ("zz3r-e1", &[("dep/d.h", dep), ("a.cpp", e1)], Some("dep"), "", &[(2, "v", "unseen*")]),
        ("zz3r-e2", &[("dep/d.h", dep), ("a.cpp", e2)], Some("dep"), "", &[(2, "B::v", "!keep")]),
        ("zz3r-e3", &[("dep/d.h", dep), ("a.cpp", e3)], Some("dep"), "", &[(2, "f", "keep")]),
        ("zz3r-e4", &[("a.cpp", e4)], None, "stay legacy::AL\nstay legacy::keepme\n", &[(5, "v", "!keep")]),
        ("zz3r-e5", &[("a.cpp", e5)], None, "stay legacy::g\n", &[(5, "v", "!keep")]),
    ]);
}

// ---------------------------------------------------------------------------
// Q1: WA-E class variants (mine), clang in zz_review-253r3_clang/w*.

const ED: &str = "#pragma once\nnamespace x { inline int v = 1; inline int f(int) { return 1; } struct T { int k = 1; }; }\nnamespace y { inline int v = 2; inline int f(int) { return 2; } struct T { int k = 2; }; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; }\n";

#[test]
fn zz_r3_wae_variants() {
    let w1d = format!("{ED}namespace AL2 = ::y;\nnamespace legacy {{ namespace AL2 = AL; }}\n");
    let w1 = "#include \"dep/d.h\"\nnamespace legacy { namespace B = AL2; inline int g() { return B::v; } }\nint main() { return legacy::g(); }\n";
    let w1b = "#include \"dep/d.h\"\nnamespace legacy { namespace B = AL; namespace C = B; inline int g() { return C::v; } }\nint main() { return legacy::g(); }\n";
    let w1c = "#include \"dep/d.h\"\nnamespace legacy { namespace B = ::x; namespace C = B; inline int g() { return C::v; } }\nint main() { return legacy::g(); }\n";
    let w2 = "namespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AM = ::y;\nnamespace legacy { namespace AM = ::x; }\nnamespace legacy { using namespace AM; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    let w3d = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL3 = ::y;\nnamespace legacy { inline namespace v1 { namespace AL3 = ::x; } }\n";
    let w3 = "#include \"dep/d.h\"\nnamespace legacy { inline namespace v1 { using namespace AL3; inline int g() { return v; } } }\nint main() { return legacy::g(); }\n";
    let w4 = "namespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace w { namespace AL = ::y; }\nnamespace legacy { namespace w { namespace AL = ::x; } }\nnamespace legacy { inline int g() { using namespace w::AL; return v; } }\nint main() { return legacy::g(); }\n";
    let w5 = "#include \"dep/d.h\"\nnamespace legacy { using AL::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let w5b = "namespace x { inline int f(int) { return 1; } }\nnamespace y { inline int f(int) { return 2; } }\nnamespace AM = ::y;\nnamespace legacy { namespace AM = ::x; }\nnamespace legacy { using AM::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let w6d = format!("{ED}template <class U> struct X {{ U u; }};\n");
    let w6 = "#include \"dep/d.h\"\nnamespace legacy { using namespace AL; inline X<T> xv; inline int h(int a = v) { return a; } }\nint main() { return legacy::h() * 10 + legacy::xv.u.k; }\n";
    let w6b = "#include \"dep/d.h\"\nnamespace legacy { inline X<AL::T> xa; template <class U = AL::T> struct Z { U u; }; inline int g() { Z<> z; return z.u.k * 10 + xa.u.k; } }\nint main() { return legacy::g(); }\n";
    let w7 = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { namespace B = AL; return B::v; } }\nint main() { return legacy::g(); }\n";
    let n7 = "#include \"dep/d.h\"\nnamespace legacy { using namespace ::legacy::AL; inline int g() { return v; } }\nint main() { return legacy::g(); }\n";
    probe(&[
        ("zz3-w1", &[("dep/d.h", w1d.as_str()), ("a.cpp", w1)], Some("dep"), "", &[(2, "B::v", "unseen*")]),
        ("zz3-w1b", &[("dep/d.h", ED), ("a.cpp", w1b)], Some("dep"), "", &[(2, "C::v", "unseen*")]),
        ("zz3-w1c", &[("dep/d.h", ED), ("a.cpp", w1c)], Some("dep"), "", &[(2, "C::v", "keep")]),
        ("zz3-w2", &[("a.cpp", w2)], None, "stay legacy::g\n", &[(5, "v", "unseen*")]),
        ("zz3-w3", &[("dep/d.h", w3d), ("a.cpp", w3)], Some("dep"), "", &[(2, "v", "unseen*")]),
        ("zz3-w4", &[("a.cpp", w4)], None, "stay legacy::g\n", &[(5, "v", "unseen*")]),
        ("zz3-w5", &[("dep/d.h", ED), ("a.cpp", w5)], Some("dep"), "", &[(2, "AL::f", "spell_out x"), (2, "f", "keep")]),
        ("zz3-w5b", &[("a.cpp", w5b)], None, "stay legacy::g\n", &[(5, "AM::f", "spell_out x"), (5, "f", "keep")]),
        ("zz3-w6", &[("dep/d.h", w6d.as_str()), ("a.cpp", w6)], Some("dep"), "", &[(2, "T", "unseen*"), (2, "v", "unseen*")]),
        ("zz3-w6b", &[("dep/d.h", w6d.as_str()), ("a.cpp", w6b)], Some("dep"), "", &[(2, "AL::T", "spell_out x")]),
        ("zz3-w7", &[("dep/d.h", ED), ("a.cpp", w7)], Some("dep"), "", &[(2, "B::v", "unseen*")]),
        ("zz3-n7", &[("dep/d.h", ED), ("a.cpp", n7)], Some("dep"), "", &[(2, "v", "keep")]),
    ]);
}

// ---------------------------------------------------------------------------
// Q2: hunts on carried, theta, step_disagree; Q3 rebuilt root.

#[test]
fn zz_r3_hunt() {
    let c1 = "namespace a { inline int f(int) { return 2; } }\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let c2d = "#pragma once\nnamespace a { inline int f(int) { return 2; } }\nnamespace legacy { namespace a { inline int f(int) { return 1; } } }\n";
    let c2 = "#include \"dep/d.h\"\nnamespace legacy { using a::f; inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    let c3d = "#pragma once\nnamespace z { inline int f(int) { return 1; } }\nnamespace legacy { namespace a { using ::z::f; } }\n";
    let c3 = "#include \"dep/d.h\"\nnamespace legacy { namespace a { inline int f(long) { return 2; } } using a::f; inline int g() { return f(1) * 10 + f(1L); } }\nint main() { return legacy::g(); }\n";
    let c6d = "#pragma once\nint ev = 9;\nnamespace legacy { extern int ev; }\nint legacy::ev = 1;\n";
    let c6 = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { extern int ev; return ev; } inline int h() { return ev; } }\nint main() { return legacy::g() * 10 + legacy::h(); }\n";
    let c6fd = "#pragma once\ninline int f() { return 9; }\nnamespace legacy { inline int f() { return 1; } }\n";
    let c6f = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { int f(); return f(); } inline int h() { return f(); } }\nint main() { return legacy::g() * 10 + legacy::h(); }\n";
    // c6 with h in its own opening, so g's hold need not hold h.
    let c6b = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { extern int ev; return ev; } }\nnamespace legacy { inline int h() { return ev; } }\nint main() { return legacy::g() * 10 + legacy::h(); }\n";
    // a read-only shadow whose declarator keeps; the call to the read-only z::f
    // holds g (WP-234), so everything is S and `f` keeps (clang: pre 1).
    let c7d = "#pragma once\nnamespace z { inline int f(int) { return 1; } }\nnamespace legacy { using ::z::f; }\n";
    let c7 = "#include \"dep/d.h\"\ninline int f(long) { return 2; }\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    // n8: a directive in a mover naming a split root-qualified namespace.
    let n8 = "int v = 9;\nnamespace legacy { namespace a { inline int v = 1; } }\nnamespace legacy { namespace a { inline int w = 2; } }\nnamespace legacy { using namespace legacy::a; inline int g() { return v * 10 + w; } }\nint main() { return legacy::g(); }\n";
    // claim 4: a friend redeclaration of a staying function, the later call by ADL.
    let p3adl = "inline int f(...) { return 9; }\nnamespace legacy { struct S {}; inline int f(S) { return 1; } }\nnamespace legacy { struct C { friend int f(S); }; inline int g() { return f(S{}) + ::legacy::f(S{}) * 10; } }\nint main() { return legacy::g(); }\n";
    // h4 / claim 6: a friend in an owned file redeclaring a read-only function.
    let h4d = "#pragma once\nnamespace legacy { int ff(int); class K; }\n";
    let h4a = "#include \"dep/d.h\"\nnamespace legacy { struct C { friend int ff(int); }; }\nint main() { return 0; }\n";
    println!("h4 extract: {:?}", extract_error("zz3-h4", &[("dep/d.h", h4d), ("a.cpp", h4a)], Some("dep")));
    probe(&[
        ("zz3-n8", &[("a.cpp", n8)], None, "stay legacy::a::v\n", &[(4, "v", "spell_s legacy::a"), (4, "w", "spell_m legacy::a")]),
        ("zz3-p3adl", &[("a.cpp", p3adl)], None, "stay legacy::f\nstay legacy::S\n", &[]),
        ("zz3-c1", &[("a.cpp", c1)], None, "stay legacy::g\n", &[(3, "a::f", "spell_m legacy::a"), (3, "f", "keep")]),
        ("zz3-c2", &[("dep/d.h", c2d), ("a.cpp", c2)], Some("dep"), "", &[(2, "a::f", "spell_s legacy::a"), (2, "f", "keep")]),
        ("zz3-c3", &[("dep/d.h", c3d), ("a.cpp", c3)], Some("dep"), "", &[(2, "a::f", "split")]),
        ("zz3-c6", &[("dep/d.h", c6d), ("a.cpp", c6)], Some("dep"), "", &[]),
        ("zz3-c6b", &[("dep/d.h", c6d), ("a.cpp", c6b)], Some("dep"), "", &[(3, "ev", "!keep")]),
        ("zz3-c6f", &[("dep/d.h", c6fd), ("a.cpp", c6f)], Some("dep"), "", &[]),
        ("zz3-c7", &[("dep/d.h", c7d), ("a.cpp", c7)], Some("dep"), "", &[(3, "f", "keep")]),
    ]);
}

#[test]
fn zz_r3_rebuilt_root() {
    let g = "#pragma once\nnamespace x { inline int v = 1; }\nnamespace y { inline int v = 2; }\nnamespace AL = ::y;\nnamespace legacy { namespace AL = ::x; inline int q() { return 5; } }\n";
    let a = "#include \"gen/g.h\"\nnamespace legacy { using namespace AL; inline int g() { return v + q(); } }\nint main() { return legacy::g(); }\n";
    let s = run(&Case {
        name: "zz3-rb",
        files: &[("gen/g.h", g), ("a.cpp", a)],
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
    let sides: Vec<String> = s.decls.iter().map(|d| format!("{}@{}={:?}", d.name, d.line, d.side)).collect();
    println!("err={:?} refused={}\n sides: {}\n{}", s.survey_error, s.refused, sides.join(" "), dump(&s));
    let v = s.rows.iter().find(|r| r.line == 2 && r.text == "v" && r.file == "a.cpp").map(|r| (r.proposal_text.clone(), r.unseen));
    let q = s.rows.iter().find(|r| r.line == 2 && r.text == "q" && r.file == "a.cpp").map(|r| (r.proposal_text.clone(), r.unseen));
    println!("v={v:?} q={q:?}");
    assert!(v.is_some_and(|(p, _)| p != "keep"), "v must not keep: legacy::AL is in a rebuilt root");
    // a name in the rebuilt root that finds an owned mover
    let g2 = "#pragma once\nnamespace legacy { inline int q2() { return mv(); } }\n";
    let a2 = "namespace legacy { inline int mv() { return 3; } }\n#include \"gen/g.h\"\nnamespace legacy { inline int g() { return q2() + mv(); } }\nint main() { return legacy::g(); }\n";
    let s = run(&Case {
        name: "zz3-rb2",
        files: &[("gen/g.h", g2), ("a.cpp", a2)],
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
    let sides: Vec<String> = s.decls.iter().map(|d| format!("{}@{}={:?}", d.name, d.line, d.side)).collect();
    println!("rb2 err={:?} refused={}\n sides: {}\n{}", s.survey_error, s.refused, sides.join(" "), dump(&s));
}
