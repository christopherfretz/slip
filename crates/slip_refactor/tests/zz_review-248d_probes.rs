//! zz: review-248d probes (WP-248 FR3 re-check d). Harness copied from relocate_requalify.rs.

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
    /// at the first `sub` inside the first `needle` (FR2 R1). A needle written
    /// `KEEP:<needle>` plants a `keep` there instead (FR3, M20).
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
// The world (§11.2)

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
    })
    .pop()
    .unwrap()
}


// ---------------------------------------------------------------------------
// review-248d probes

/// Q3: `legacy::a::f(int)` and inline `legacy::a::v1::f(long)`, a closed set from
/// global code: two holding namespaces, `ViewSplit` (over-cautious: clang 19's
/// `legacy::a::f(x)` finds both, cxx/inline_parent.cpp).
#[test]
fn zz_view_inline_child_is_view_split() {
    let s = case(
        "zz-248d-inline-child",
        &[(
            "a.cpp",
            "namespace legacy::a { inline int f(int) { return 1; } inline namespace v1 { inline int f(long) { return 2; } } }\nusing namespace legacy::a;\nint pad;\ntemplate <class T> int w(T x) { return (f)(x); }\nint u() { return w(1); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("{d}");
    let r = s.row(4, "f");
    assert_eq!(r.class, RowClass::N, "{d}");
    assert_eq!(r.proposal, Proposal::ViewSplit, "{d}");
}

/// Q3: from inside inline `legacy::a::v1` (owned, moves), unqualified `f(1)` finds
/// only the read-only `legacy::a::v1::f(long)` (innermost scope), while the
/// read-only `legacy::a::f(int)` exists. One namespace: the view is `legacy::a::v1`
/// (correct). A spelling that drops the inline component (`::legacy::a::f(1)`,
/// design §2.5 R4 "inline ones written only where the row wrote them") binds
/// `f(int)` in clang 19 (cxx/inline_only.cpp).
#[test]
fn zz_view_inline_only_from_inside() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace legacy::a { inline int f(int) { return 1; } inline namespace v1 { inline int f(long) { return 2; } } }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy::a { inline namespace v1 { int m() { return f(1); } } }\nint main() { return legacy::a::m(); }\n",
        ),
    ];
    let s = one("zz-248d-inline-only", &files, Some("dep"), "");
    let d = dump(&s);
    eprintln!("{d}\n{}", site_dump(&s));
    eprintln!("census {:?} h {:?}", s.census, s.h_violations);
    let r = s.row(2, "f");
    eprintln!("ROW {r:?}");
}

/// Q3: from inside `legacy`'s unnamed namespace (owned opening, moves), `f(1)` finds
/// only the read-only `legacy::(anon)::f(int)`; `legacy::f(long)` exists. The view
/// is the unnamed namespace. Leaving the unnamed component out
/// (`::legacy::f(1)`, design §2.5) binds `legacy::f(long)` in clang 19
/// (cxx/anon.cpp).
#[test]
fn zz_view_anon_from_inside() {
    let files = [
        (
            "dep/d.h",
            "#pragma once\nnamespace legacy { inline int f(long) { return 2; } namespace { inline int f(int) { return 1; } } }\n",
        ),
        (
            "a.cpp",
            "#include \"dep/d.h\"\nnamespace legacy { namespace { int m() { return f(1); } } }\nint main() { return legacy::m(); }\n",
        ),
    ];
    let s = one("zz-248d-anon", &files, Some("dep"), "");
    let d = dump(&s);
    eprintln!("{d}\n{}", site_dump(&s));
    let r = s.row(2, "f");
    eprintln!("ROW {r:?}");
}

/// Q5: class L reads the row's `found`/`entity` only. A non-dependent
/// `legacy::C::sm(1)` finds a static member: L. The dependent form
/// `legacy::C::sm(t)` with two overloads has no `found`/`entity`; its definition
/// set is the class's members, and the row is classed by role.
#[test]
fn zz_l_dependent_class_member_set() {
    let s = case(
        "zz-248d-dep-member",
        &[(
            "a.cpp",
            "namespace legacy { struct C { static int sm(int) { return 1; } static int sm(long) { return 2; } }; }\nint nd() { return legacy::C::sm(1); }\ntemplate <class T> int w(T t) { return legacy::C::sm(t); }\nint u() { return w(1); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("{d}\n{}", site_dump(&s));
    let nd = s.row(2, "legacy::C::sm");
    let dep = s.row(3, "legacy::C::sm");
    eprintln!("ND {nd:?}\nDEP {dep:?}");
    assert_eq!(nd.class, dep.class, "{d}");
}

/// Q5: a few shapes where a found declaration might sit in no namespace while its
/// side is M or S (the `None` arm of the view).
#[test]
fn zz_view_none_arm_shapes() {
    for (name, text) in [
        (
            "zz-248d-none-c-global-redecl",
            "namespace legacy { extern \"C\" int cf(int); }\nextern \"C\" int cf(int);\nusing namespace legacy;\ntemplate <class T> int w(T x) { return (cf)(x); }\nint u() { return w(1); }\n",
        ),
        (
            "zz-248d-none-friend",
            "int gf(int);\nnamespace legacy { struct X { friend int ::gf(int); }; inline int gf(long) { return 2; } }\nusing namespace legacy;\ntemplate <class T> int w(T x) { return (gf)(x); }\nint u() { return w(1); }\n",
        ),
    ] {
        let s = case(name, &[("a.cpp", text)], "legacy", &[]);
        eprintln!("{name}\n{}{}", dump(&s), site_dump(&s));
    }
}

/// Q5 (mutant O2 survives the permanent suite): the view of a row whose found
/// declaration is a namespace is that namespace itself (`enclosing_namespace`
/// includes `d`), while a class row's view is its holder. Pins today's outcome, so
/// O2 (a namespace row's view is its parent) is killed here and nowhere else.
#[test]
fn zz_ns_row_view_is_itself() {
    let s = case(
        "zz-248d-ns-row-view",
        &[(
            "a.cpp",
            "namespace legacy::a { struct C { static int sm(int) { return 1; } }; }\nusing namespace legacy::a;\nint u() { return legacy::a::C::sm(1); }\n",
        )],
        "legacy",
        &[],
    );
    let d = dump(&s);
    eprintln!("{d}");
    let dir = s.row(2, "legacy::a");
    assert_eq!(dir.proposal_text, "spell_m legacy::a", "{d}");
    let c = s.row(3, "legacy::a::C");
    assert_eq!(c.proposal_text, "spell_m legacy::a", "{d}");
    let a = s.row(3, "legacy::a");
    assert_eq!(a.proposal_text, "spell_m legacy::a", "{d}");
}
