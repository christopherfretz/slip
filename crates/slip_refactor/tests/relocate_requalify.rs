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
use slip_reduce::fold::{BlobStore, Derived, FileSource, FoldOptions, Wraps, fold};
use slip_refactor::relocate::blocks::{
    MigrateClaimBuilder, RootSegment, RootSegments, plan_blocks, plan_blocks_and_wraps,
};
use slip_refactor::relocate::requalify::{
    ContestTally, Proposal, RowClass, Side, World, census_unit, survey, survey_unit,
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
    /// The fold's wraps mode (`Wraps::Wired` on K6a).
    wraps: Wraps,
    /// When `true`, plan with standalone `plan_blocks` (no wraps) to intentionally
    /// produce an H-breaking plan on a mixed block (for H-violation / `contested_h` tests).
    unwrapped: bool,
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

#[allow(clippy::too_many_lines)]
fn observe(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    plants: &[(String, String)],
    unwrapped: bool,
) -> Seen {
    let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
    let sites = Sites::new(unit, own);
    let fref = |f: FileId| sites.file_ref(f);
    let (survey_out, census) = if unwrapped {
        let input = slip_digest::Input {
            ast: unit.ast(),
            sm: unit.sm(),
            subject_path: &sp,
            inclusions: unit.inclusions(),
        };
        let mut keys = Keys::new(&input);
        let mut lookup = BasisLookup::new(&basis.0, &basis.1);
        let mut b = MigrateClaimBuilder::new();
        b.waive_unplanned();
        plan_blocks(unit, r, own, &mut keys, &mut lookup, &fref, &sp, &mut b).unwrap();
        let s = survey(unit, r, own, &mut keys, &mut lookup, &b, &sp).unwrap();
        let c = if s.h_violations.is_empty() {
            Ok(())
        } else {
            let names: Vec<String> = s
                .h_violations
                .iter()
                .map(|v| format!("{} (π {}, σ {})", v.unit, v.pi.name(), v.sigma.name()))
                .collect();
            Err(format!("h_violation: broken basis (RQ-1): {}", names.join(", ")))
        };
        (s, c)
    } else {
        let s = survey_unit(unit, r, own, &basis.0, &basis.1, &fref, &sp).unwrap();
        let c = census_unit(unit, r, own, &basis.0, &basis.1, &fref, &sp).map(|_| ());
        (s, c)
    };
    let survey = survey_out;

    // π of every declaration with an extent, through the public world.
    let builder = plan(unit, own, basis, r, &fref, &sp, true, unwrapped);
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
            let mut b = plan(unit, own, basis, r, &fref, &sp, true, unwrapped);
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
                    Proposal::Keep | Proposal::Split | Proposal::ViewSplit | Proposal::None => {
                        String::new()
                    }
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
        insertion_build,
        macro_roots,
        planted,
    }
}

type FileRefs<'a> = dyn Fn(FileId) -> Option<slip_model::FileRef> + 'a;

/// `plan_blocks_and_wraps` (or standalone `plan_blocks` when `unwrapped`) into a
/// fresh builder (waived when `waive`).
#[allow(clippy::too_many_arguments)]
fn plan(
    unit: &Unit<'_>,
    own: &Ownership,
    basis: &Basis,
    r: &MigrateRule,
    fref: &FileRefs<'_>,
    sp: &dyn Fn(FileId) -> Vec<u8>,
    waive: bool,
    unwrapped: bool,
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
    if unwrapped {
        plan_blocks(unit, r, own, &mut keys, &mut lookup, fref, sp, &mut builder).unwrap();
    } else {
        plan_blocks_and_wraps(unit, r, own, &mut keys, &mut lookup, fref, sp, &mut builder)
            .unwrap();
    }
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
        let mut planted = plan(unit, own, basis, r, fref, sp, true, false);
        planted.push_replace(pf, plo, phi, Vec::new(), Vec::new(), tier, None, fref).unwrap();
        let planted = World::build(unit, r, own, &planted).map(|_| ());
        // The plan as written (these fixtures hold one root opening).
        let (edits, _, _) =
            plan(unit, own, basis, r, fref, sp, false, false).finish(content_digest(b"rq"));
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
    let unwrapped = c.unwrapped;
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
                    observe(unit, &own_c, &basis_c, &rule_from(&from_c), &plants_c, unwrapped)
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
        unwrapped: false,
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
        unwrapped: false,
    })
}

fn one_unwrapped(name: &str, files: &[(&str, &str)], readonly: Option<&str>, policy: &str) -> Seen {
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
        unwrapped: true,
    })
    .pop()
    .unwrap()
}

fn many_unwrapped(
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
        unwrapped: true,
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
    // Under standalone `plan_blocks` (no wraps), a mixed block is renamed whole: π of
    // the stayer is M, read from the plan's segments, NEVER from the stay set (RQ-1);
    // the stay set says S, and that break of H is reported.
    let s = one_unwrapped(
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
    let s = one_unwrapped(
        "rq-h-fails",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(s.counters["m4.rq.h_violation"], 1);
    let err = s.census.unwrap_err();
    assert!(err.starts_with("h_violation: broken basis (RQ-1): legacy::s() (π m, σ s)"), "{err}");
    // With K6a wraps wired, the mixed block wraps `s()` into an `S` segment and passes H!
    let wired = one(
        "rq-h-wired-ok",
        &[("a.cpp", "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n")],
        None,
        "stay legacy::s()\n",
    );
    assert!(wired.h_violations.is_empty(), "{:?}", wired.h_violations);
    assert!(wired.census.is_ok(), "{:?}", wired.census);
    // H-M must also descend into nested openings (kills K6a mutant "H-M skips nested openings").
    let nested_broken = one_unwrapped(
        "rq-h-nested-fails",
        &[(
            "a.cpp",
            "namespace legacy {\nnamespace sub {\nint s() { return 1; }\nint m() { return 2; }\n}\n}\n",
        )],
        None,
        "stay legacy::sub::s()\n",
    );
    assert_eq!(nested_broken.counters["m4.rq.h_violation"], 1);
    assert_eq!(nested_broken.h_violations, vec!["legacy::sub::s()".to_owned()]);
    let nerr = nested_broken.census.unwrap_err();
    assert!(
        nerr.starts_with("h_violation: broken basis (RQ-1): legacy::sub::s() (π m, σ s)"),
        "{nerr}"
    );
    // An honest basis (every unit of the block moves) also passes.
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
    // K6a: `extern "C++" { int s() ... }` is wrapped as a stayer run -> Side::S, zero H violations!
    assert_eq!(s.side("legacy::s()", 6), Side::S);
    assert_eq!(s.side("legacy::m()", 8), Side::M);
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
    // And on an unwrapped plan, H still looks inside linkage blocks!
    let broken = one_unwrapped(
        "rq-linkage-unwrapped",
        &[(
            "a.cpp",
            "namespace legacy {\nextern \"C\" {\nint cf(int) { return 0; }\n}\nextern \"C++\" {\nint s() { return 1; }\n}\nint m() { return 2; }\n}\n",
        )],
        None,
        "stay legacy::s()\n",
    );
    assert_eq!(broken.h_violations, vec!["legacy::s()".to_owned()]);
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
    // it is written in. Under K6a wraps, `struct C` in line 1 is M4-first wrapped (`S`)
    // while `x()` moves (`M`), and the definitions' opening holds only `C`'s units (`S`).
    let s = one(
        "rq-ol1",
        &[(
            "a.cpp",
            "namespace legacy { struct C { int m() const; static int v; }; int x() { return 1; } }\nnamespace legacy { int C::m() const { return v; } int C::v = 4; }\nnamespace legacy { struct D { friend int hf(D) { return 0; } }; }\nnamespace legacy { struct E { friend int he(E) { return 0; } }; }\n",
        )],
        None,
        "stay legacy::C\nstay legacy::D\n",
    );
    assert_eq!(s.side("legacy::C", 1), Side::S);
    assert_eq!(s.side("legacy::C::m() const", 1), Side::S, "the in-class declaration");
    assert_eq!(s.side("legacy::x()", 1), Side::M);
    assert_eq!(s.side("legacy::C::m() const", 2), Side::S, "the definition takes its own opening");
    assert_eq!(s.side("legacy::C::v", 2), Side::S);
    // A hidden friend takes its carrier's opening (its semantic context is the
    // namespace, whose first opening is mixed).
    assert_eq!(s.side("legacy::hf(legacy::D)", 3), Side::S, "{:#?}", s.decls);
    assert_eq!(s.side("legacy::he(legacy::E)", 4), Side::M, "{:#?}", s.decls);
    assert!(s.h_violations.is_empty(), "{:?}", s.h_violations);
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
            "namespace legacy {\nstruct C {};\ntemplate <class T> struct Q {};\ntemplate <class T> concept K = true;\nint f() { return 1; }\nint g() { return f(); }\n}\nlegacy::C c;\nlegacy::Q<int> q;\ntemplate <legacy::K T> void h(T) {}\nint i = legacy::f();\n",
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
    // read-only dependency, called unqualified from moved code (unwrapped broken plan
    // puts `g` on `M` so P0 judges M -> S = `spell_s legacy`; with K6a wraps wired,
    // `g` is wrapped on `S`, so `c1` keeps and `c1b` spells toward `M` with 0 H breaks).
    let c1 = one_unwrapped(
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
    // lookup finds that declaration (M): kept on the unwrapped plan where `g` is M.
    let c1b = one_unwrapped(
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
    assert_eq!(c1b.h_violations, ["legacy::g()"], "{d}");
    assert!(c1b.census.is_err(), "{d}");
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
    // A refusal attached to an `AllStayers` block (`!needs_rename && !refusals.is_empty()`)
    // is an unplanned refusal: `survey_unit` waives it (`m4.rq.unplanned_waived == 1`),
    // leaves the block unclaimed (`π = S`), and goes on; `census_unit` fails closed.
    fn all_stayers_refusal(part: &mut FileBasisPart) {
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
        policy: "stay legacy::f()\nstay legacy::g()\n",
        mains: &["a.cpp"],
        patch_a: Some(all_stayers_refusal),
        from: "legacy",
        rebuilt: None,
        plants: &[],
        wraps: Wraps::Wired,
        unwrapped: false,
    })
    .pop()
    .unwrap();
    assert_eq!(s.counters.get("m4.rq.unplanned_waived"), Some(&1), "{:?}", s.counters);
    assert_eq!(s.side("legacy::f()", 2), Side::S, "an unclaimed block is not applied");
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
        from: "legacy",
        rebuilt: None,
        plants: &[],
        wraps: Wraps::Wired,
        unwrapped: false,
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
/// break. Control: with the dependency's opening owned, both openings are renamed,
/// so no opening is kept and there is no contest; owned code is not safe as such
/// (`rq_row_names_namespace_owned_kept_and_renamed`).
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
            from: "legacy",
            rebuilt: None,
            plants: &[],
            wraps: Wraps::Wired,
            unwrapped: false,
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
            from: "legacy",
            rebuilt: None,
            plants: &[],
            wraps: Wraps::Wired,
            unwrapped: true,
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
#[test]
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
        unwrapped: false,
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
        unwrapped: false,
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
#[test]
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

/// FR2 R2 (§11.3 OPEN, F4): the include-order contest of a row naming the
/// namespace needs a kept opening and a renamed one, not a read-only dependency:
/// an owned opening whose units all stay is kept, and with an owned mover's
/// opening the shared header's `legacy` qualifier is `keep` in one observer and
/// `spell_m` in the other. Not an H break.
#[test]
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
    let t = tally(&seen);
    assert_eq!(t.contested(), 1, "{d}");
    assert_eq!(t.contested_h(), 0, "{d}");
}

/// FR2 R3: `contested_h` counts a contested site where some observer's found
/// declaration breaks H; it does not establish that the contest comes from the
/// break. `f(1)` in a shared header: b sees only the owned `f(long)` (keep), c the
/// dependency's `f(int)` (`spell_s`): contested, no H break. a also finds `f(int)`,
/// through its redeclaration in a renamed opening (π M, σ S), and says keep like
/// b: the b/c contest is now counted `contested_h` too.
#[test]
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
    let seen = many_unwrapped("rq-ch-bc", &files, Some("dep"), "", &["b.cpp", "c.cpp"]);
    let d = dumps(&seen);
    let t = tally(&seen);
    assert_eq!((t.contested(), t.contested_h()), (1, 0), "{d}");
    let seen = many_unwrapped("rq-ch-abc", &files, Some("dep"), "", &["a.cpp", "b.cpp", "c.cpp"]);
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
    let seen =
        many_unwrapped("rq-breaks-h-obs", &files, None, "stay legacy::S\n", &["a.cpp", "b.cpp"]);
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

    let s = one_unwrapped(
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
#[test]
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
        unwrapped: false,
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
#[test]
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
        unwrapped: false,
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
        unwrapped: false,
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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

/// FR4 F3: a row whose found declaration is a namespace has that namespace as its
/// view (Kiln's `enclosing_namespace` of a namespace is itself), while a row
/// finding a class has the class's holding namespace. Today's answer, pinned until
/// 195-Ka §3.1 (WP-253) makes rows before the anchor `Prefix`, with no view.
#[test]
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
    for (line, text) in [(2, "legacy::a"), (3, "legacy::a"), (3, "legacy::a::C")] {
        let r = s.row(line, text);
        assert_eq!(r.proposal_text, "spell_m legacy::a", "line {line} `{text}`: {d}");
        assert_eq!(r.view, "legacy::a", "line {line} `{text}`: {d}");
    }
    // The rows naming a namespace are counted (§11.3 OPEN F4): `legacy` and
    // `legacy::a` of the directive and of the call.
    assert_eq!(s.counters["m4.rq.names_namespace"], 4, "{d}");
}

/// FR4 sweep: class L's context walk passes through Kiln's transparent contexts
/// (`Ast::is_transparent`: linkage specifications, unscoped enumerations), so an
/// unscoped enumerator or an `extern "C++"` function of a namespace is not local;
/// an unscoped enumerator of a class is. A structured binding is local by its
/// context, not its kind: one in a block is L, one at namespace scope is a
/// member of the namespace ([dcl.struct.bind]: the names are introduced in the
/// declaration's scope), so `legacy::pa` is N (it was L by kind before FR4).
#[test]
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
#[test]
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
///   row: the holder decides, `keep` (195-Ka §3.1 makes the alias an anchor);
/// - control: `legacy::f` starts at the root's name, `S`: `spell_m legacy`.
#[test]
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
    for text in ["decltype(E())::A", "a::f", "L::f"] {
        let r = s.row(3, text);
        assert_eq!(r.class, RowClass::N, "`{text}`: {d}");
        assert_eq!(r.proposal_text, "keep", "`{text}`: {d}");
    }
    assert_eq!(s.row(3, "legacy::f").proposal_text, "spell_m legacy", "{d}");
}

/// FR4 sweep: an `elaborated` row's T/D split reads Kiln's holder (§11.3, Kiln
/// §18.3): a friend class template declarator (`template <class T> friend struct
/// F;`) is D, as `friend struct F;` is; a redeclaring `struct S;` is T.
#[test]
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

/// FR4 sweep: only class D and N rows have a claim site (§11.3, `m4.rq.sites`);
/// L, O, A and T rows in plain owned text have none.
#[test]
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
    for r in &s.rows {
        if r.class != RowClass::X {
            seen.insert(r.class);
        }
        let want = matches!(r.class, RowClass::D | RowClass::N);
        assert_eq!(r.site, want, "{r:?}\n{d}");
    }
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
#[test]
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
#[test]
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
#[test]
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
#[test]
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

// ===========================================================================
// WP-194 FR6 = Design 195-Ka §11 K6a World segment tests
// ===========================================================================

/// Design 195-Ka §11 K6a: M3 wrap run inside a renamed root places the wrapped
/// stayer on `Side::S` and surrounding movers on `Side::M`, read from the ONE
/// writer (`MigrateClaimBuilder::segments`), with zero H violations.
#[test]
fn rq_world_segments_wrap_run_is_s() {
    let s = one(
        "rq-k6a-m3-wrap",
        &[(
            "a.cpp",
            "namespace legacy {\nint m1() { return 1; }\nint s() { return 2; }\nint m2() { return 3; }\n}\nint u() { return legacy::m1() + legacy::s() + legacy::m2(); }\n",
        )],
        None,
        "stay legacy::s()\n",
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy", 1), Side::M, "{d}");
    assert_eq!(s.side("legacy::m1()", 2), Side::M, "{d}");
    assert_eq!(s.side("legacy::s()", 3), Side::S, "{d}");
    assert_eq!(s.side("legacy::m2()", 4), Side::M, "{d}");
    assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
    assert!(s.census.is_ok(), "{:?}\n{d}", s.census);
    assert_eq!(s.row(6, "legacy::m1").proposal_text, "spell_m legacy", "{d}");
    assert_eq!(s.row(6, "legacy::s").proposal_text, "keep", "{d}");
    assert_eq!(s.row(6, "legacy::m2").proposal_text, "spell_m legacy", "{d}");
}

/// Design 195-Ka §11 K6a: M4-first half-wrap keeps the root header as `legacy`
/// (`Side::S`) and splits into `[S, M]`. Kills "Half-wrap read as renamed root".
#[test]
fn rq_world_segments_half_wrap_first() {
    let s = one(
        "rq-k6a-m4-first",
        &[(
            "a.cpp",
            "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\nint u() { return legacy::s() + legacy::m(); }\n",
        )],
        None,
        "stay legacy::s()\n",
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy", 1), Side::S, "M4-first root header stays in legacy\n{d}");
    assert_eq!(s.side("legacy::s()", 2), Side::S, "{d}");
    assert_eq!(s.side("legacy::m()", 3), Side::M, "{d}");
    assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
    assert!(s.census.is_ok(), "{:?}\n{d}", s.census);
    assert_eq!(s.row(5, "legacy::s").proposal_text, "keep", "{d}");
    assert_eq!(s.row(5, "legacy::m").proposal_text, "spell_m legacy", "{d}");
}

/// Design 195-Ka §11 K6a: M4-last half-wrap renames the root header to `acme`
/// (`Side::M`) and splits into `[M, S]`.
#[test]
fn rq_world_segments_half_wrap_last() {
    let s = one(
        "rq-k6a-m4-last",
        &[(
            "a.cpp",
            "namespace legacy {\nint m() { return 1; }\nint s() { return 2; }\n}\nint u() { return legacy::m() + legacy::s(); }\n",
        )],
        None,
        "stay legacy::s()\n",
    );
    let d = dump(&s);
    assert_eq!(s.side("legacy", 1), Side::M, "{d}");
    assert_eq!(s.side("legacy::m()", 2), Side::M, "{d}");
    assert_eq!(s.side("legacy::s()", 3), Side::S, "{d}");
    assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
    assert!(s.census.is_ok(), "{:?}\n{d}", s.census);
}

/// Design 195-Ka §11 K6a: nested chain wrap (`namespace legacy { ... namespace sub { ... s ... } ... }`)
/// places `s` on `S` and surrounding nested + outer movers on `M`, AND an unwrapped
/// nested stayer MUST fail H-M (kills "H-M skips nested openings").
#[test]
fn rq_world_segments_nested_chain() {
    let src = "namespace legacy {\n\
               int m1() { return 1; }\n\
               namespace sub {\n\
               int m2() { return 2; }\n\
               int s() { return 3; }\n\
               int m3() { return 4; }\n\
               }\n\
               int m4() { return 5; }\n\
               }\n\
               int u() { return legacy::m1() + legacy::sub::m2() + legacy::sub::s() + legacy::sub::m3() + legacy::m4(); }\n";
    let s = one("rq-k6a-nested", &[("a.cpp", src)], None, "stay legacy::sub::s()\n");
    let d = dump(&s);
    assert_eq!(s.side("legacy::m1()", 2), Side::M, "{d}");
    assert_eq!(s.side("legacy::sub::m2()", 4), Side::M, "{d}");
    assert_eq!(s.side("legacy::sub::s()", 5), Side::S, "{d}");
    assert_eq!(s.side("legacy::sub::m3()", 6), Side::M, "{d}");
    assert_eq!(s.side("legacy::m4()", 8), Side::M, "{d}");
    assert!(s.h_violations.is_empty(), "{:?}\n{d}", s.h_violations);
    assert!(s.census.is_ok(), "{:?}\n{d}", s.census);
    // Unwrapped nested stayer breaks H-M (kills "H-M skips nested openings").
    let broken = one_unwrapped(
        "rq-k6a-nested-unwrapped",
        &[("a.cpp", src)],
        None,
        "stay legacy::sub::s()\n",
    );
    assert_eq!(broken.h_violations, vec!["legacy::sub::s()".to_owned()]);
    assert!(broken.census.is_err());
}

/// Design 195-Ka §11 K6a: a member whose byte span straddles a segment boundary in
/// `RootSegments` MUST fail H-M regardless of whether σ is `S` or `M`.
#[test]
fn rq_world_segments_member_straddles_fails() {
    let src = "namespace legacy {\nint s() { return 1; }\nint m() { return 2; }\n}\n";
    let tree =
        Tree::new(&common::work_root(), "rq-k6a-straddle", &[("a.cpp", src.as_bytes())]).unwrap();
    let root_s = tree.root().to_string_lossy().into_owned();
    let own = Ownership {
        owned: vec![root_s.as_bytes().to_vec()],
        readonly: Vec::new(),
        rebuilt: Vec::new(),
    };
    let obs = tree.observer("a.cpp", "c++20", &[]);
    let r = rule_from("legacy");
    // Fold a real basis (stay `s`).
    let mut store = TestStore::default();
    let (mut shard, facts) = {
        let mut opts = ParseOptions::default();
        opts.pp_record = true;
        opts.written = true;
        let own_c = own.clone();
        let r_c = r.clone();
        slip_kiln::parse_observer_with(&obs, Phase::Map, 0, opts, |unit| {
            let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
            extract_facts(unit, &r_c, &own_c, &sp)
        })
        .unwrap()
    };
    shard.facts = Some(publish_facts(&facts.unwrap().unwrap(), &mut store).unwrap());
    let mut fopts = FoldOptions::new(r.clone(), own.clone(), Wraps::Wired, Derived::Unwired);
    fopts.policy = Policy::parse("stay legacy::s()\n").unwrap();
    let files_map: BTreeMap<Vec<u8>, Vec<u8>> =
        [(format!("{root_s}/a.cpp").into_bytes(), src.as_bytes().to_vec())].into_iter().collect();
    let fold_out =
        fold(&TestShards(vec![(obs.id, shard.to_bytes())]), &store, &files_map, &mut fopts)
            .unwrap();
    let mut parts = BTreeMap::new();
    for (id, bytes) in fold_out.parts_bytes {
        parts.insert(id, bytes);
    }
    let basis = (fold_out.basis, parts);

    let mut popts = ParseOptions::default();
    popts.pp_record = true;
    popts.written = true;
    let (_, res) = slip_kiln::parse_observer_with(&obs, Phase::Map, 1, popts, |unit| {
        let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
        let sites = Sites::new(unit, &own);
        let fref = |f: FileId| sites.file_ref(f);
        let ast = unit.ast();
        let main = unit.main_file().unwrap();
        let root_decl = ast
            .decls
            .ids()
            .find(|&d| {
                ast.decls.get(d).kind() == slip_kiln::kiln::ast::decl::DeclKind::Namespace
                    && slip_digest::display_name(ast, d) == "legacy"
            })
            .unwrap();
        let body_lo = (src.find('{').unwrap() + 1) as u64;
        let body_hi = src.rfind('}').unwrap() as u64;
        // Split right through the middle of `int s() { return 1; }`!
        let mid_s = (src.find("return 1").unwrap()) as u64;
        let mut builder = MigrateClaimBuilder::new();
        builder.set_root_segments(
            root_decl,
            RootSegments {
                file: main,
                body_lo,
                body_hi,
                segments: vec![
                    RootSegment { lo: body_lo, hi: mid_s, side: Side::S },
                    RootSegment { lo: mid_s, hi: body_hi, side: Side::M },
                ],
            },
        );
        let input = slip_digest::Input {
            ast,
            sm: unit.sm(),
            subject_path: &sp,
            inclusions: unit.inclusions(),
        };
        let mut keys = Keys::new(&input);
        let mut lookup = BasisLookup::new(&basis.0, &basis.1);
        let s = survey(unit, &r, &own, &mut keys, &mut lookup, &builder, &sp).unwrap();
        let _ = fref;
        s.h_violations
    })
    .unwrap();
    let violations = res.unwrap();
    assert_eq!(violations.len(), 1, "{violations:?}");
    assert_eq!(violations[0].unit, "legacy::s()");
    assert_eq!(violations[0].pi, Side::Out, "straddling member reports Side::Out");
    assert_eq!(violations[0].sigma, Side::S);
}

/// Design 195-Ka §11 K6a: an insertion claim in a builder whose root has NO
/// `RootSegments` MUST fail `World::build` closed.
#[test]
fn rq_world_insertion_without_segments_fails_build() {
    let s = one(
        "rq-k6a-ins-no-segs",
        &[("a.cpp", "namespace legacy {\nint m() { return 1; }\n}\n")],
        None,
        "",
    );
    let err = s
        .insertion_build
        .expect_err("insertion claim without root segments MUST fail World::build");
    assert!(err.contains("insertion claim") && err.contains("no root segments"), "{err}");
}
