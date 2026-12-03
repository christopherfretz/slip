//! zz: review of WP-253 FR1 (design 253r): probes, not for landing.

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
        "dep={} routes={:?}{routes:?} def={def:?} found={} entity={} udir={}",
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
            "  {}:{} `{}` role={} class={:?} p0={} view={} {}",
            r.file, r.line, r.text, r.role, r.class, r.proposal_text, r.view, r.facts
        );
    }
    out
}

// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// zz probes (review-253r1)

type Want = (u32, &'static str, &'static str);

/// Runs each case (one main file, `a.cpp` last), compares the wanted outcome
/// text (`!x` means "anything but x"), prints every dump.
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
        println!("== {name} counters: hold_gap={:?} h={:?} err={:?}\n{d}{}", s.counters.get("m4.rq.hold_gap_udir"), s.h_violations, s.survey_error, site_dump(&s));
        for &(line, t, want) in wants {
            let found: Vec<&RowView> = s.rows.iter().filter(|r| r.line == line && r.text == t).collect();
            let got = found.first().map_or_else(|| "<no row>".to_owned(), |r| r.proposal_text.clone());
            let ok = match want.strip_prefix('!') {
                Some(w) => got != w && got != "<no row>",
                None => got == want,
            };
            if !ok {
                bad.push(format!("{name}: line {line} `{t}` => {got} (want {want})"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// G1: unqualified `f(1)` in a moving opening of `legacy`; found `x::f(int)`
/// through `legacy`'s read-only (staying) `using namespace A2;` and then
/// `A2`'s `using namespace x;` (outside the root: Kiln's innermost link, `Out`).
/// clang 19: before binds f(int) (1); keep in `acme` binds ::f(long) (2);
/// `x::f(1)` binds f(int).
#[test]
fn zz_r1_g1_outer_udir_staying_holder_moves() {
    let dep = "#pragma once\nnamespace x { inline int f(int) { return 1; } }\nnamespace A2 { using namespace x; }\ninline int f(long) { return 2; }\nnamespace legacy { using namespace A2; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g(); }\n";
    probe(&[("zz-g1", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "", &[(2, "f", "!keep")])]);
}

/// G2: the mirror: holder in an owned staying opening; `legacy`'s
/// `using namespace A2;` in an owned moving opening; `A2`'s directive to `x`
/// is Kiln's link (`Out`).
#[test]
fn zz_r1_g2_outer_udir_moving_holder_stays() {
    let a = "namespace x { inline int f(int) { return 1; } }\nnamespace A2 { using namespace x; }\ninline int f(long) { return 2; }\nnamespace legacy { using namespace A2; inline int mv() { return 0; } }\nnamespace legacy { inline int g() { return f(1); } }\nint main() { return legacy::g() + legacy::mv(); }\n";
    probe(&[("zz-g2", &[("a.cpp", a)], None, "stay legacy::g\n", &[(5, "f", "!keep")])]);
}

/// F1 variants (qualified and unqualified) through directives.
#[test]
fn zz_r1_f1_variants() {
    let x = "namespace x { inline int f(int) { return 1; } }\n";
    let block = format!("{x}namespace legacy {{ using namespace x; inline int k() {{ return 0; }} }}\nint u() {{ using namespace legacy; return f(1); }}\n");
    let inl = format!("{x}namespace legacy {{ inline namespace v1 {{ using namespace x; inline int k() {{ return 0; }} }} }}\nint u() {{ return legacy::f(1); }}\n");
    let chain = format!("{x}namespace m {{ using namespace x; }}\nnamespace legacy {{ using namespace m; inline int k() {{ return 0; }} }}\nint u() {{ return legacy::f(1); }}\n");
    let alias = format!("{x}namespace legacy {{ using namespace x; inline int k() {{ return 0; }} }}\nnamespace NA = legacy;\nint u() {{ return NA::f(1); }}\n");
    let adl = "namespace legacy { struct S {}; inline int f(S) { return 1; } }\nnamespace x { inline int f(long) { return 2; } }\nusing namespace x;\nint u() { legacy::S s; return f(s); }\n".to_owned();
    let _ = &block;
    let inner_chain = format!("{x}namespace legacy {{ namespace m {{ using namespace x; }} using namespace m; inline int k() {{ return 0; }} }}\nint u() {{ return legacy::f(1); }}\n");
    probe(&[
        ("zz-f1-block", &[("a.cpp", block.as_str())], None, "", &[(3, "f", "!keep")]),
        ("zz-f1-inline", &[("a.cpp", inl.as_str())], None, "", &[(3, "legacy::f", "unseen")]),
        ("zz-f1-chain", &[("a.cpp", chain.as_str())], None, "", &[(4, "legacy::f", "unseen")]),
        ("zz-f1-alias", &[("a.cpp", alias.as_str())], None, "", &[(4, "NA::f", "unseen")]),
        ("zz-f1-adl", &[("a.cpp", adl.as_str())], None, "", &[]),
        ("zz-f1-inner-chain", &[("a.cpp", inner_chain.as_str())], None, "", &[(3, "legacy::f", "unseen")]),
    ]);
}

/// W-hunt: friend, template argument, base, default argument through a directive
/// and plainly; `::` leader; alias of alias across sides; alias to an inline
/// namespace.
#[test]
fn zz_r1_walk_positions() {
    let base_udir = "namespace x { struct B {}; }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\nstruct D : legacy::B {};\n";
    let friend = "namespace legacy { inline int f(int) { return 1; } }\nclass C { friend int legacy::f(int); };\n";
    let targ = "namespace legacy { struct T {}; }\ntemplate <class> struct X {};\nX<legacy::T> xv;\n";
    let targ_udir = "namespace x { struct T {}; }\nnamespace legacy { using namespace x; inline int k() { return 0; } }\ntemplate <class> struct X {};\nX<legacy::T> xv;\n";
    let defarg = "namespace legacy { inline int k = 1; }\ninline int h(int a = legacy::k) { return a; }\n";
    let defarg_udir = "namespace x { inline int k = 1; }\nnamespace legacy { using namespace x; inline int q() { return 0; } }\ninline int h(int a = legacy::k) { return a; }\n";
    let glob = "namespace legacy { inline int f() { return 1; } }\ninline int g() { return 2; }\nusing namespace legacy;\nint u() { return ::g() + ::legacy::f(); }\n";
    let nv = "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nnamespace NV = legacy::v1;\nint u() { return NV::f(); }\n";
    let self_alias = "namespace legacy { inline int f() { return 1; } namespace inner { namespace R = legacy; } }\nint u() { return legacy::inner::R::f(); }\n";
    probe(&[
        ("zz-w-base-udir", &[("a.cpp", base_udir)], None, "", &[(3, "legacy::B", "unseen")]),
        ("zz-w-friend", &[("a.cpp", friend)], None, "", &[(2, "legacy::f", "reroot")]),
        ("zz-w-targ", &[("a.cpp", targ)], None, "", &[(3, "legacy::T", "reroot")]),
        ("zz-w-targ-udir", &[("a.cpp", targ_udir)], None, "", &[(4, "legacy::T", "unseen")]),
        ("zz-w-defarg", &[("a.cpp", defarg)], None, "", &[(2, "legacy::k", "reroot")]),
        ("zz-w-defarg-udir", &[("a.cpp", defarg_udir)], None, "", &[(3, "legacy::k", "unseen")]),
        ("zz-w-global", &[("a.cpp", glob)], None, "", &[(4, "::g", "keep"), (4, "::legacy::f", "reroot")]),
        ("zz-w-alias-inline", &[("a.cpp", nv)], None, "", &[(3, "NV::f", "!keep")]),
        ("zz-w-self-alias", &[("a.cpp", self_alias)], None, "", &[(2, "legacy::inner::R::f", "!keep")]),
    ]);
}

/// A1: alias of an alias across sides. `L = a` (relative) in a moving opening of
/// `legacy`; `a::ga` stays (its own staying opening); `a::gm` moves. At file
/// scope `namespace M2 = legacy::L;`. P0 proposes `reroot` for the target
/// `legacy::L` (so `M2 = acme::L`, which is `acme::a`), yet `denotes(M2)` is `S`
/// as written, so `M2::ga()` keeps: clang 19 rejects the image (`acme::a` has no
/// `ga`); `legacy::a::ga()` is right.
#[test]
fn zz_r1_a1_alias_of_moving_alias() {
    let a = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; }\nnamespace M2 = legacy::L;\nint u() { return M2::ga() + M2::gm(); }\n";
    probe(&[(
        "zz-a1",
        &[("a.cpp", a)],
        None,
        "stay legacy::a::ga\n",
        &[(3, "legacy::L", "reroot"), (4, "M2::ga", "!keep")],
    )]);
}

/// G3/G4: G1/G2 with a variable and a type (not call rows: kind 7's 2-hop
/// refusal is for calls).
#[test]
fn zz_r1_g3_outer_udir_noncall() {
    let dep = "#pragma once\nnamespace x { inline int v = 1; struct T { int k = 1; }; }\nnamespace A2 { using namespace x; }\nnamespace legacy { using namespace A2; }\n";
    let a = "#include \"dep/d.h\"\nnamespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }\nint main() { return legacy::g() + legacy::h(); }\n";
    let a2 = "namespace x { inline int v = 1; struct T { int k = 1; }; }\nnamespace A2 { using namespace x; }\nnamespace legacy { using namespace A2; inline int mv() { return 0; } }\nnamespace legacy { inline int g() { return v; } inline int h() { T t; return t.k; } }\nint main() { return legacy::g() + legacy::h() + legacy::mv(); }\n";
    probe(&[
        ("zz-g3", &[("dep/d.h", dep), ("a.cpp", a)], Some("dep"), "", &[(2, "v", "!keep"), (2, "T", "!keep")]),
        ("zz-g4", &[("a.cpp", a2)], None, "stay legacy::g\nstay legacy::h\n", &[(4, "v", "!keep"), (4, "T", "!keep")]),
    ]);
}

/// CK: a shared header's unqualified `f(1)` through file-scope directives to
/// `legacy::a` and `legacy::b`; unit 1 declares only `legacy::a::f`, unit 2
/// only `legacy::b::f`. Proposals `spell_m legacy::a` vs `spell_m legacy::b`,
/// both demanding {M}: contested, in no kind.
#[test]
fn zz_r1_ck_contest_of_no_kind() {
    let files = [
        ("u.h", "#pragma once\nnamespace legacy { namespace a {} namespace b {} }\nusing namespace legacy::a;\nusing namespace legacy::b;\ninline int u() { return f(1); }\n"),
        ("fa.h", "#pragma once\nnamespace legacy::a { inline int f(int) { return 1; } }\n"),
        ("fb.h", "#pragma once\nnamespace legacy::b { inline int f(long) { return 2; } }\n"),
        ("m1.cpp", "#include \"fa.h\"\n#include \"u.h\"\nint m1() { return u(); }\n"),
        ("m2.cpp", "#include \"fb.h\"\n#include \"u.h\"\nint m2() { return u(); }\n"),
    ];
    let seen = many("zz-ck", &files, None, "", &["m1.cpp", "m2.cpp"]);
    println!("{}", dumps(&seen));
    let t = tally(&seen);
    let c: BTreeMap<String, u64> = t.counters().into_iter().map(|c| (c.name, c.value)).collect();
    println!("{c:#?}");
    let kinds = c["m4.rq.contested_refused"] + c["m4.rq.contested_h"] + c["m4.rq.contested_unseen"] + c["m4.rq.contested_side"] + c["m4.rq.contested_split"];
    assert_eq!(c["m4.rq.contested"], kinds, "a contest of no kind");
}

/// More walk shapes: a using-shadow in a moving opening that names a stayer;
/// a block-scope alias of the root; an alias in the root whose rooted target
/// passes through a moving alias (A1's class inside the root).
#[test]
fn zz_r1_more_walk() {
    let shadow_dep = "#pragma once\nnamespace legacy::s { inline int g() { return 1; } }\n";
    let shadow = "#include \"dep/s.h\"\nnamespace legacy { using legacy::s::g; inline int mv() { return 0; } }\nnamespace legacy { inline int k() { return g(); } }\nint u() { return legacy::g() + legacy::k() + legacy::mv(); }\n";
    let block_alias = "namespace legacy { inline int f() { return 1; } }\nint u() { namespace L = legacy; return L::f(); }\n";
    let a1b = "namespace legacy { namespace a { inline int ga() { return 0; } } }\nnamespace legacy { namespace a { inline int gm() { return 1; } } namespace L = a; namespace L2 = ::legacy::L; }\nint u() { return legacy::L2::ga() + legacy::L2::gm(); }\n";
    probe(&[
        ("zz-shadow-mv", &[("dep/s.h", shadow_dep), ("a.cpp", shadow)], Some("dep"), "stay legacy::k\n", &[(2, "legacy::s::g", "keep"), (3, "g", "spell_m legacy"), (4, "legacy::g", "reroot")]),
        ("zz-block-alias", &[("a.cpp", block_alias)], None, "", &[(2, "L::f", "spell_m legacy")]),
        ("zz-a1b", &[("a.cpp", a1b)], None, "stay legacy::a::ga\n", &[(3, "legacy::L2::ga", "!reroot")]),
    ]);
}
